//! Better ears: Whisper, a free speech recogniser that runs on this PC. It is downloaded when you
//! ask for it. Sali records a sentence, waits for the pause, and gives it to Whisper. The sound
//! goes straight from memory to Whisper: it is never saved, and never leaves the PC.

use crate::update::fetch;
use crate::voice::Heard;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use windows::Win32::Media::Audio::*;

struct Part {
    link: &'static str,
    size: u64,
    sha256: &'static str,
}

const PROGRAM: Part = Part {
    link: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip",
    size: 9_168_428,
    sha256: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",
};
const MODEL: Part = Part {
    link: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
    size: 190_085_487,
    sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
};
pub const SIZE: u64 = PROGRAM.size + MODEL.size;

const RATE: usize = 16000;
/// 30 milliseconds of sound.
const FRAME: usize = 480;
/// Names that Whisper would otherwise mistake for other words. Only names: from noise, Whisper
/// likes to make up what it finds here.
const NAMES: &str = "Sali, Claude, Chrome, Edge, Firefox, Brave, Spotify, Windows.";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn folder() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("Windows didn't say where to save")?;
    Ok(PathBuf::from(base).join("Sali").join("whisper"))
}

/// The folder of Whisper, if all of it is there. The mark is written last.
pub fn ready() -> Option<PathBuf> {
    folder().ok().filter(|f| f.join("ready").is_file())
}

pub fn remove() -> Result<()> {
    std::fs::remove_dir_all(folder()?).context("Whisper is in use. Try again in a moment")
}

/// Downloads Whisper, makes sure it arrived unchanged, and tries it.
pub fn install(done: &AtomicU64) -> Result<()> {
    install_in(&folder()?, done)
}

fn install_in(folder: &Path, done: &AtomicU64) -> Result<()> {
    let _ = std::fs::remove_dir_all(folder);
    let result = (|| {
        let zip = folder.join("program.zip");
        let model = folder.join("model.bin");
        fetch(PROGRAM.link, PROGRAM.size, PROGRAM.sha256, &zip, &|n| {
            done.store(n, SeqCst)
        })?;
        unpack(&zip, folder)?;
        let _ = std::fs::remove_file(&zip);
        fetch(MODEL.link, MODEL.size, MODEL.sha256, &model, &|n| {
            done.store(PROGRAM.size + n, SeqCst)
        })?;
        recognise(folder, &vec![0; RATE]).context("Whisper doesn't run on this PC. It may need the Microsoft Visual C++ Redistributable (x64)")?;
        std::fs::write(folder.join("ready"), "b5907").context("Whisper can't be saved")
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(folder);
    }
    result
}

/// Takes only the files that are needed out of the archive.
fn unpack(zip: &Path, folder: &Path) -> Result<()> {
    let file = std::fs::File::open(zip).context("Whisper can't be unpacked")?;
    let mut archive = zip::ZipArchive::new(file).context("Whisper can't be unpacked")?;
    for i in 0..archive.len() {
        let mut inside = archive.by_index(i).context("Whisper can't be unpacked")?;
        let name = inside.name().rsplit('/').next().unwrap_or("").to_string();
        let library = name.starts_with("ggml") && name.ends_with(".dll");
        let plain = name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if plain && (library || name == "whisper.dll" || name == "whisper-cli.exe") {
            let mut out =
                std::fs::File::create(folder.join(name)).context("Whisper can't be saved")?;
            std::io::copy(&mut inside, &mut out).context("Whisper can't be unpacked")?;
        }
    }
    Ok(())
}

fn wav(samples: &[i16]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend((RATE as u32).to_le_bytes());
    out.extend((RATE as u32 * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

#[derive(Deserialize)]
struct Output {
    transcription: Vec<Piece>,
}

#[derive(Deserialize)]
struct Piece {
    text: String,
    tokens: Vec<Token>,
}

#[derive(Deserialize)]
struct Token {
    text: String,
    p: f32,
}

/// The words in the sound. Empty if there are none, or if Whisper is only guessing.
fn recognise(folder: &Path, samples: &[i16]) -> Result<String> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() / 2);
    // Whisper looks at 30 seconds, in 1500 steps. Fewer steps are faster.
    let steps = (samples.len() * 50 / RATE + 128).clamp(512, 1500);
    let mut run = Command::new(folder.join("whisper-cli.exe"))
        .current_dir(folder)
        .args(["-m", "model.bin", "-f", "-", "-l", "en"])
        .args(["-np", "-sns", "-oj", "-ojf", "-bs", "1", "-bo", "1"])
        .args(["-t", &threads.clamp(2, 8).to_string()])
        .args(["-ac", &steps.to_string(), "--prompt", NAMES])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("Whisper can't be started")?;
    let mut input = run.stdin.take().context("Whisper doesn't listen")?;
    let sound = wav(samples);
    let writer = std::thread::spawn(move || {
        let _ = input.write_all(&sound);
    });
    let mut out = vec![];
    if let Some(mut stdout) = run.stdout.take() {
        stdout.read_to_end(&mut out)?;
    }
    let _ = writer.join();
    ensure!(run.wait()?.success(), "Whisper stopped unexpectedly");
    understood(&String::from_utf8_lossy(&out))
}

fn understood(answer: &str) -> Result<String> {
    let start = answer.find('{').context("Whisper gave no answer")?;
    let output: Output = serde_json::from_str(&answer[start..]).context("Whisper was unclear")?;
    let tokens: Vec<f32> = output
        .transcription
        .iter()
        .flat_map(|piece| &piece.tokens)
        .filter(|t| !t.text.starts_with("[_"))
        .map(|t| t.p)
        .collect();
    let certain = tokens.iter().sum::<f32>() / tokens.len().max(1) as f32;
    if certain < 0.6 {
        return Ok(String::new());
    }
    let text: String = output
        .transcription
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    let text = text.trim();
    // Such as [BLANK_AUDIO] or (music).
    let sound_only = text.starts_with(['[', '(', '*']) && text.ends_with([']', ')', '*']);
    Ok(if sound_only {
        String::new()
    } else {
        text.into()
    })
}

/// Whether a piece of sound has the pitch of a human voice.
fn has_pitch(sound: &[i16]) -> bool {
    let s: Vec<f32> = sound.iter().map(|&v| v as f32).collect();
    let mean = s.iter().sum::<f32>() / s.len().max(1) as f32;
    let s: Vec<f32> = s.iter().map(|v| v - mean).collect();
    // From 400 down to 80 vibrations in a second.
    (RATE / 400..=RATE / 80).any(|lag| {
        let (a, b) = (&s[lag..], &s[..s.len() - lag]);
        let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let power = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>();
        dot > 0.65 * (power(a) * power(b)).sqrt().max(1.0)
    })
}

/// Cuts what the microphone hears into sentences, at the pauses.
#[derive(Default)]
struct Cutter {
    rest: Vec<i16>,
    /// The sentence, or the moment before one.
    sound: Vec<i16>,
    /// How loud the last seconds were. The quietest of them is the noise of the room.
    loudness: VecDeque<f32>,
    speaking: bool,
    loud: usize,
    quiet: usize,
    voiced: usize,
}

impl Cutter {
    /// How many frames of silence end a sentence: 0.75 seconds.
    const PAUSE: usize = 25;
    /// How many frames before the first loud one belong to the sentence.
    const BEFORE: usize = 12;
    /// How many frames need the pitch of a voice: 0.24 seconds.
    const VOICED: usize = 8;
    const LONGEST: usize = 25 * RATE;

    /// Gives the sentences that are complete.
    fn push(&mut self, more: &[i16]) -> Vec<Vec<i16>> {
        self.rest.extend_from_slice(more);
        let all = std::mem::take(&mut self.rest);
        let frames = all.chunks_exact(FRAME);
        self.rest = frames.remainder().to_vec();
        frames.filter_map(|f| self.frame(f)).collect()
    }

    fn frame(&mut self, frame: &[i16]) -> Option<Vec<i16>> {
        let power: f32 = frame.iter().map(|&v| (v as f32).powi(2)).sum();
        let loudness = (power / FRAME as f32).sqrt();
        self.loudness.push_back(loudness);
        if self.loudness.len() > 100 {
            self.loudness.pop_front();
        }
        let room = self.loudness.iter().copied().fold(f32::MAX, f32::min);
        let loud = loudness > (room * 2.2).max(120.0);
        self.sound.extend_from_slice(frame);
        if loud {
            self.loud += 1;
            self.quiet = 0;
            let from = self.sound.len().saturating_sub(FRAME * 2);
            self.voiced += has_pitch(&self.sound[from..]) as usize;
        } else {
            self.quiet += 1;
        }
        if !self.speaking {
            if self.quiet > 3 {
                (self.loud, self.voiced) = (0, 0);
            }
            self.speaking = self.loud >= 4;
            let keep = (Self::BEFORE + self.loud) * FRAME;
            let extra = self.sound.len().saturating_sub(keep);
            self.sound.drain(..extra);
            return None;
        }
        (self.quiet >= Self::PAUSE || self.sound.len() >= Self::LONGEST)
            .then(|| self.end())
            .flatten()
    }

    /// Somebody is speaking, not only making a noise.
    fn hears_voice(&self) -> bool {
        self.speaking && self.voiced >= Self::VOICED
    }

    /// The sentence so far, if it has a voice in it.
    fn end(&mut self) -> Option<Vec<i16>> {
        let voice = self.hears_voice();
        let sound = std::mem::take(&mut self.sound);
        (self.speaking, self.loud, self.quiet, self.voiced) = (false, 0, 0, 0);
        voice.then_some(sound)
    }
}

/// The microphone, as 16-bit sound with 16000 values in a second.
struct Microphone {
    device: HWAVEIN,
    // Boxed, because Windows keeps pointers to both while it records.
    blocks: Vec<(Box<WAVEHDR>, Box<[i16; RATE / 20]>)>,
    next: usize,
}

const HEADER: u32 = size_of::<WAVEHDR>() as u32;

impl Microphone {
    fn open(number: u32) -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 1,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let blocked = "Windows doesn't let me use the microphone. Allow it in Windows Settings, under Privacy & security, Microphone.";
        let mut device = HWAVEIN::default();
        // SAFETY: both places are valid. Windows converts the sound to this format.
        let error = unsafe {
            waveInOpen(
                Some(&mut device),
                number,
                &format,
                None,
                None,
                CALLBACK_NULL,
            )
        };
        ensure!(error == 0, blocked);
        let mut this = Self {
            device,
            blocks: vec![],
            next: 0,
        };
        for _ in 0..10 {
            let mut sound = Box::new([0i16; RATE / 20]);
            let header = Box::new(WAVEHDR {
                lpData: windows::core::PSTR(sound.as_mut_ptr().cast()),
                dwBufferLength: size_of_val(&*sound) as u32,
                ..Default::default()
            });
            this.blocks.push((header, sound));
            let header = &mut *this.blocks.last_mut().unwrap().0;
            // SAFETY: header and sound stay in place until `drop` has taken them back.
            let error = unsafe {
                waveInPrepareHeader(device, header, HEADER)
                    + waveInAddBuffer(device, header, HEADER)
            };
            ensure!(error == 0, blocked);
        }
        // SAFETY: the device is open.
        ensure!(unsafe { waveInStart(device) } == 0, blocked);
        Ok(this)
    }

    /// What was recorded since the last time.
    fn read(&mut self) -> Result<Vec<i16>> {
        let mut out = vec![];
        loop {
            let (header, sound) = &mut self.blocks[self.next];
            let header: *mut WAVEHDR = &mut **header;
            // SAFETY: Windows sets the flag when it is finished with a block, and doesn't touch
            // the block again until it is added again.
            unsafe {
                if (&raw const (*header).dwFlags).read_volatile() & WHDR_DONE == 0 {
                    return Ok(out);
                }
                let count = ((&raw const (*header).dwBytesRecorded).read_volatile() / 2) as usize;
                out.extend_from_slice(&sound[..count.min(sound.len())]);
                if waveInAddBuffer(self.device, header, HEADER) != 0 {
                    bail!("The microphone was disconnected.");
                }
            }
            self.next = (self.next + 1) % self.blocks.len();
        }
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        // SAFETY: the reset gives all blocks back before they are freed.
        unsafe {
            waveInReset(self.device);
            for (header, _) in &mut self.blocks {
                waveInUnprepareHeader(self.device, &mut **header, HEADER);
            }
            waveInClose(self.device);
        }
    }
}

/// Listens to the microphone until `stop`. After `finish`, only what was said so far counts.
pub fn listen(
    folder: &Path,
    number: u32,
    stop: &AtomicBool,
    finish: &AtomicBool,
    tell: impl Fn(Heard) + Sync,
) -> Result<()> {
    let mut microphone = Microphone::open(number)?;
    follow(folder, stop, finish, tell, move || {
        std::thread::sleep(Duration::from_millis(30));
        microphone.read().map(Some)
    })
}

/// `next` gives more sound, or None when there is no more.
fn follow(
    folder: &Path,
    stop: &AtomicBool,
    finish: &AtomicBool,
    tell: impl Fn(Heard) + Sync,
    mut next: impl FnMut() -> Result<Option<Vec<i16>>>,
) -> Result<()> {
    let waiting = AtomicUsize::new(0);
    std::thread::scope(|threads| {
        let (tx, rx): (_, Receiver<Vec<i16>>) = channel();
        let (waiting, tell) = (&waiting, &tell);
        let worker = threads.spawn(move || -> Result<()> {
            for sentence in rx {
                if stop.load(SeqCst) {
                    break;
                }
                let text = recognise(folder, &sentence)?;
                let more = waiting.fetch_sub(1, SeqCst) > 1;
                if !stop.load(SeqCst) {
                    tell(Heard::Sure(text));
                    if more {
                        tell(Heard::Speaking);
                    }
                }
            }
            Ok(())
        });
        let mut cutter = Cutter::default();
        let mut recorded = Ok(());
        let send = |sentence| {
            waiting.fetch_add(1, SeqCst);
            tell(Heard::Speaking);
            let _ = tx.send(sentence);
        };
        while !stop.load(SeqCst) && !finish.load(SeqCst) && !worker.is_finished() {
            match next() {
                Ok(Some(sound)) => cutter.push(&sound).into_iter().for_each(&send),
                Ok(None) => break,
                Err(e) => {
                    recorded = Err(e);
                    break;
                }
            }
            if cutter.hears_voice() {
                tell(Heard::Speaking);
            }
        }
        cutter.end().into_iter().for_each(&send);
        drop(tx);
        // This turns the microphone off. The last words may take another second.
        drop(next);
        let recognised = worker.join().unwrap_or_else(|_| bail!("Whisper stopped."));
        recognised.and(recorded)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something like a voice: 140 vibrations in a second with overtones, in syllables.
    fn voice(seconds: f32) -> Vec<i16> {
        let tone = |t: f32, k: f32| (t * std::f32::consts::TAU * 140.0 * k).sin() / k;
        (0..(seconds * RATE as f32) as usize)
            .map(|i| i as f32 / RATE as f32)
            .map(|t| {
                let syllable = 0.3 + 0.7 * (t * 12.0).sin().abs();
                let sound: f32 = (1..6).map(|k| tone(t, k as f32)).sum();
                (sound * syllable * 2500.0) as i16
            })
            .collect()
    }

    fn noise(seconds: f32, loud: impl Fn(f32) -> f32) -> Vec<i16> {
        let mut seed = 7u32;
        (0..(seconds * RATE as f32) as usize)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let random = (seed >> 16) as f32 / 32768.0 - 1.0;
                (random * loud(i as f32 / RATE as f32)) as i16
            })
            .collect()
    }

    #[test]
    fn cuts_at_pauses_and_keeps_the_beginning() {
        let mut cutter = Cutter::default();
        let quiet = |s| noise(s, |_| 40.0);
        let sound = [quiet(1.0), voice(1.5), quiet(1.2), voice(0.8), quiet(1.2)].concat();
        // The microphone gives uneven pieces.
        let found: Vec<_> = sound.chunks(731).flat_map(|c| cutter.push(c)).collect();
        assert_eq!(found.len(), 2);
        let seconds = found[0].len() as f32 / RATE as f32;
        assert!((2.3..2.9).contains(&seconds), "{seconds}");
        assert!(!cutter.hears_voice());

        cutter.push(&voice(0.6));
        assert!(cutter.hears_voice());
        assert!(cutter.end().is_some(), "you pressed the button early");
        assert!(cutter.end().is_none());
    }

    #[test]
    fn noises_are_no_sentence() {
        let quiet = || noise(1.5, |_| 40.0);
        let knocks = noise(2.0, |t| 20000.0 * (-(t * 2.0).fract() * 18.0).exp());
        let clicks = noise(2.0, |t| {
            if (t * 6.0).fract() < 0.04 {
                20000.0
            } else {
                60.0
            }
        });
        for (name, sound) in [
            ("knocks", knocks),
            ("clicks", clicks),
            ("fan", noise(4.0, |_| 2500.0)),
        ] {
            let mut cutter = Cutter::default();
            let all = [quiet(), sound, quiet()].concat();
            assert!(cutter.push(&all).is_empty(), "{name}");
        }
    }

    #[test]
    fn a_guess_is_no_answer() {
        let answer = |text: &str, p: f32| {
            let json = format!(
                r#"{{"transcription":[{{"text":" {text}","tokens":[{{"text":"[_BEG_]","p":0.1}},{{"text":" a","p":{p}}}]}}]}}"#
            );
            understood(&json).unwrap()
        };
        assert_eq!(answer("Close Chrome.", 0.9), "Close Chrome.");
        assert_eq!(answer("Close Chrome.", 0.4), "");
        assert_eq!(answer("[BLANK_AUDIO]", 0.9), "");
        assert_eq!(understood(r#"{"transcription":[]}"#).unwrap(), "");
        assert!(understood("").is_err());
    }

    /// Needs SALI_WHISPER, a folder where Whisper is or will be, and SALI_SOUNDS, a folder with
    /// recordings. Prints what Whisper understands.
    #[test]
    #[ignore = "needs Whisper and recordings"]
    fn live_whisper_understands_recordings() {
        let folder = PathBuf::from(std::env::var_os("SALI_WHISPER").unwrap());
        if !folder.join("ready").is_file() {
            let done = AtomicU64::new(0);
            install_in(&folder, &done).unwrap();
            assert_eq!(done.load(SeqCst), SIZE);
        }
        let mut files: Vec<_> = std::fs::read_dir(std::env::var_os("SALI_SOUNDS").unwrap())
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            let bytes = std::fs::read(&file).unwrap();
            let start = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
            let sound = bytes[start..].chunks_exact(2);
            let mut sound: Vec<i16> = sound.map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            sound.extend(noise(1.0, |_| 20.0));
            let mut pieces = sound.chunks(800).map(<[i16]>::to_vec);
            let heard = std::sync::Mutex::new(vec![]);
            let (stop, finish) = (AtomicBool::new(false), AtomicBool::new(false));
            let began = std::time::Instant::now();
            let tell = |h| heard.lock().unwrap().push(h);
            follow(&folder, &stop, &finish, tell, || Ok(pieces.next())).unwrap();
            let heard = heard.into_inner().unwrap();
            let sure: Vec<_> = heard.iter().filter(|h| **h != Heard::Speaking).collect();
            let name = file.file_name().unwrap();
            println!("{name:?} {} ms {sure:?}", began.elapsed().as_millis());
        }
    }
}
