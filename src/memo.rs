//! Voice messages: records one with the microphone, and plays one that came.

use crate::whisper::{Microphone, RATE};
use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, SendError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};

/// The longest voice message, in seconds.
pub const LONGEST: usize = 180;
const NAME: &str = "Voice message";

/// Files that Sali made to send. They must stay until the other person has them.
fn folder() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("Windows names no folder for this")?;
    let folder = PathBuf::from(base).join("Sali").join("outgoing");
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// A new file there. Those older than a week are deleted.
pub fn outgoing(name: &str, end: &str) -> Result<PathBuf> {
    let folder = folder()?;
    let week = Duration::from_secs(7 * 24 * 3600);
    for file in std::fs::read_dir(&folder)?.flatten() {
        let changed = file.metadata().and_then(|m| m.modified());
        let old = changed.is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|a| a > week));
        if old {
            let _ = std::fs::remove_file(file.path());
        }
    }
    let time = crate::clock::local_time().replace(':', ".");
    let first = folder.join(format!("{name} {time}.{end}"));
    let more = (2..).map(|n| folder.join(format!("{name} {time} ({n}).{end}")));
    let mut all = std::iter::once(first).chain(more);
    Ok(all.find(|f| !f.exists()).expect("the list has no end"))
}

fn to_wav(samples: &[i16]) -> Vec<u8> {
    let (rate, size) = (RATE as u32, samples.len() as u32 * 2);
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// Only the exact kind of file that Sali makes. Anything else from another PC isn't played.
fn from_wav(data: &[u8]) -> Option<Vec<i16>> {
    let like = to_wav(&[]);
    let right = data.len() >= 44 && data[8..40] == like[8..40] && data[..4] == like[..4];
    let sound = data.get(44..)?;
    (right && sound.len() <= LONGEST * RATE * 2).then(|| {
        let pairs = sound.chunks_exact(2);
        pairs.map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
    })
}

pub fn is_voice(name: &str) -> bool {
    name.starts_with(NAME) && name.ends_with(".wav")
}

/// "0:07"
pub fn length(seconds: usize) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// How long a voice message of this many bytes takes.
pub fn seconds(size: u64) -> usize {
    (size.saturating_sub(44) as usize / (RATE * 2)).max(1)
}

pub struct Recording {
    stop: Arc<AtomicBool>,
    samples: Arc<AtomicUsize>,
    pub file: Receiver<Result<PathBuf, String>>,
}

impl Recording {
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        let (tx, file) = channel();
        let (stop, samples) = (Arc::<AtomicBool>::default(), Arc::<AtomicUsize>::default());
        let (until, count) = (stop.clone(), samples.clone());
        std::thread::spawn(move || {
            let result = record(&until, &count).map_err(|e| e.to_string());
            // Nobody wants it any more: leave nothing behind.
            if let Err(SendError(Ok(file))) = tx.send(result) {
                let _ = std::fs::remove_file(file);
            }
            wake();
        });
        Self {
            stop,
            samples,
            file,
        }
    }

    /// The file then comes through `file`.
    pub fn finish(&self) {
        self.stop.store(true, SeqCst);
    }

    pub fn seconds(&self) -> usize {
        self.samples.load(SeqCst) / RATE
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

fn record(stop: &AtomicBool, count: &AtomicUsize) -> Result<PathBuf> {
    let found = crate::microphone::find().context("There is no microphone")?;
    let mut microphone = Microphone::open(found.number)?;
    let mut all = vec![];
    while !stop.load(SeqCst) && all.len() < LONGEST * RATE {
        std::thread::sleep(Duration::from_millis(30));
        all.extend(microphone.read()?);
        count.store(all.len(), SeqCst);
    }
    ensure!(all.len() > RATE / 2, "That was too short");
    all.truncate(LONGEST * RATE);
    let file = outgoing(NAME, "wav")?;
    std::fs::write(&file, to_wav(&all))?;
    Ok(file)
}

/// Plays one voice message at a time.
#[derive(Default)]
pub struct Player {
    now: Arc<Mutex<Option<PathBuf>>>,
}

impl Player {
    pub fn is_playing(&self, file: &Path) -> bool {
        self.now.lock().unwrap().as_deref() == Some(file)
    }

    pub fn stop(&self) {
        // SAFETY: no sound means: stop the one that plays.
        unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
    }

    pub fn play(&self, file: &Path, wake: impl Fn() + Send + 'static) -> Result<()> {
        let large = std::fs::metadata(file)?.len() > (LONGEST * RATE * 2 + 44) as u64;
        let samples = (!large).then(|| std::fs::read(file)).transpose()?;
        let samples = samples.as_deref().and_then(from_wav);
        let sound = to_wav(&samples.context("This isn't a voice message from Sali")?);
        self.stop();
        *self.now.lock().unwrap() = Some(file.into());
        let (now, file) = (self.now.clone(), file.to_path_buf());
        std::thread::spawn(move || {
            let how = SND_MEMORY | SND_SYNC | SND_NODEFAULT;
            // SAFETY: the sound is complete, and stays until the call returns.
            unsafe { PlaySoundW(sound.as_ptr().cast(), std::ptr::null_mut(), how) };
            let mut now = now.lock().unwrap();
            if now.as_deref() == Some(&file) {
                *now = None;
            }
            wake();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_sounds_are_played() {
        let wav = to_wav(&[1, -2, 300]);
        assert_eq!(from_wav(&wav), Some(vec![1, -2, 300]));
        let mut other = wav.clone();
        other[20] = 2;
        assert_eq!(from_wav(&other), None, "another format");
        assert_eq!(from_wav(b"RIFF"), None);
        assert_eq!(from_wav(b"not a sound at all, but long enough to have a header"), None);
        assert!(is_voice("Voice message 2027-01-02 10.00.wav") && !is_voice("Voice message.exe"));
        assert_eq!((length(67), seconds(44 + 32000 * 5)), ("1:07".into(), 5));
    }
}
