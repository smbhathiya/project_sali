//! Better ears: Whisper, a free speech recogniser that runs on this PC. It is downloaded when you
//! ask for it. Sali records a sentence, waits for the pause, and gives it to Whisper. The sound
//! goes straight from memory to Whisper: it is never saved, and never leaves the PC.

use crate::update::fetch;
use crate::voice::Heard;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use windows::Win32::Media::Audio::*;

/// The languages you speak to Sali.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speech {
    #[default]
    Both,
    English,
    Sinhala,
}

/// Something to download. Its mark is written when it is complete.
struct Part {
    link: &'static str,
    size: u64,
    sha256: &'static str,
    file: &'static str,
    mark: &'static str,
}

const PROGRAM: Part = Part {
    link: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip",
    size: 9_168_428,
    sha256: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",
    file: "program.zip",
    mark: "ready-program",
};
const ENGLISH: Part = Part {
    link: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin",
    size: 190_085_487,
    sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    file: "model.bin",
    mark: "ready-english",
};
/// Whisper small, trained on Sinhala by SinhaSpeech (University of Moratuwa). On our recordings
/// it got 1 word in 12 wrong, where the ordinary Whisper doesn't even find the language.
const SINHALA: Part = Part {
    link: "https://huggingface.co/ceylonailabs/whisper-small-sinhala-ggml/resolve/main/ggml-small-sinhala-q8_0.bin",
    size: 264_464_624,
    sha256: "31cd2b148cbc883e842a42754952a20068b2df70c9230721bfdf197add5fbda8",
    file: "sinhala.bin",
    mark: "ready-sinhala",
};

impl Speech {
    pub const ALL: [(Self, &str); 3] = [
        (Self::Both, "Both"),
        (Self::English, "English"),
        (Self::Sinhala, "Sinhala"),
    ];

    fn parts(self) -> &'static [Part] {
        match self {
            Self::Both => &[PROGRAM, ENGLISH, SINHALA],
            Self::English => &[PROGRAM, ENGLISH],
            Self::Sinhala => &[PROGRAM, SINHALA],
        }
    }
}

pub const RATE: usize = 16000;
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

impl Part {
    fn is_in(&self, folder: &Path) -> bool {
        // Sali 0.7.0 marked the program and the English model together.
        folder.join(self.mark).is_file()
            || (self.mark != SINHALA.mark && folder.join("ready").is_file())
    }
}

/// How much has to be downloaded before Sali understands this well.
pub fn missing(speech: Speech) -> u64 {
    folder().map_or(0, |f| missing_in(&f, speech))
}

fn missing_in(folder: &Path, speech: Speech) -> u64 {
    let parts = speech.parts().iter().filter(|p| !p.is_in(folder));
    parts.map(|p| p.size).sum()
}

/// What can listen now: everything you chose, or else the part of it that is there.
pub fn ready(speech: Speech) -> Option<(PathBuf, Speech)> {
    let folder = folder().ok()?;
    [speech, Speech::English, Speech::Sinhala]
        .into_iter()
        .find(|s| (*s == speech || speech == Speech::Both) && missing_in(&folder, *s) == 0)
        .map(|s| (folder, s))
}

pub fn remove() -> Result<()> {
    std::fs::remove_dir_all(folder()?).context("Whisper is in use. Try again in a moment")
}

/// Downloads what is missing, makes sure it arrived unchanged, and tries it.
pub fn install(speech: Speech, done: &AtomicU64) -> Result<()> {
    install_in(&folder()?, speech, done)
}

fn install_in(folder: &Path, speech: Speech, done: &AtomicU64) -> Result<()> {
    let mut before = 0;
    for part in speech.parts().iter().filter(|p| !p.is_in(folder)) {
        let file = folder.join(part.file);
        let tell = |n| done.store(before + n, SeqCst);
        fetch(part.link, part.size, part.sha256, &file, &tell)?;
        before += part.size;
        if part.mark == PROGRAM.mark {
            unpack(&file, folder)?;
            let _ = std::fs::remove_file(&file);
        } else {
            run(folder, part.file, "en", &vec![0; RATE]).context("Whisper doesn't run on this PC. It may need the Microsoft Visual C++ Redistributable (x64)")?;
        }
        std::fs::write(folder.join(part.mark), "1").context("Whisper can't be saved")?;
    }
    Ok(())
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
    result: Language,
    transcription: Vec<Piece>,
}

#[derive(Deserialize)]
struct Language {
    language: String,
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
fn recognise(folder: &Path, speech: Speech, samples: &[i16]) -> Result<String> {
    if speech != Speech::Sinhala {
        let language = if speech == Speech::Both { "auto" } else { "en" };
        let (text, found) = run(folder, ENGLISH.file, language, samples)?;
        if found == "en" {
            return Ok(text);
        }
    }
    let mut all = String::new();
    for piece in short_pieces(samples) {
        let (text, _) = run(folder, SINHALA.file, "si", piece)?;
        if !all.is_empty() && !text.is_empty() {
            all.push(' ');
        }
        all.push_str(&text);
    }
    Ok(all)
}

/// The Sinhala model writes only one sentence at a time, so long speech is cut where it is
/// quietest.
fn short_pieces(mut samples: &[i16]) -> Vec<&[i16]> {
    const LONGEST: usize = 8 * RATE;
    let mut pieces = vec![];
    while samples.len() > LONGEST {
        let power = |at: &usize| -> u64 {
            let frame = &samples[*at..*at + FRAME * 4];
            frame
                .iter()
                .map(|&v| u64::from(v.unsigned_abs()).pow(2))
                .sum()
        };
        let places = (LONGEST / 2..LONGEST - FRAME * 4).step_by(FRAME);
        let at = places.min_by_key(power).unwrap_or(LONGEST) + FRAME * 2;
        let (piece, rest) = samples.split_at(at);
        pieces.push(piece);
        samples = rest;
    }
    pieces.push(samples);
    pieces
}

/// Gives the words and the language of the sound.
fn run(folder: &Path, model: &str, language: &str, samples: &[i16]) -> Result<(String, String)> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() / 2);
    // Whisper looks at 30 seconds, in 1500 steps. Fewer steps are faster.
    let steps = (samples.len() * 50 / RATE + 128).clamp(512, 1500);
    let mut command = Command::new(folder.join("whisper-cli.exe"));
    command
        .current_dir(folder)
        .args(["-m", model, "-f", "-", "-l", language])
        .args(["-nt", "-sns", "-oj", "-ojf", "-bs", "1", "-bo", "1"])
        .args(["-t", &threads.clamp(2, 8).to_string()])
        .args(["-ac", &steps.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    if language != "si" {
        command.args(["--prompt", NAMES]);
    }
    let mut run = command.spawn().context("Whisper can't be started")?;
    let mut input = run.stdin.take().context("Whisper doesn't listen")?;
    let sound = wav(samples);
    let writer = std::thread::spawn(move || {
        let _ = input.write_all(&sound);
    });
    let mut stdout = run.stdout.take().context("Whisper doesn't answer")?;
    let reader = std::thread::spawn(move || {
        let mut out = vec![];
        stdout.read_to_end(&mut out).map(|_| out)
    });
    let mut reports = BufReader::new(run.stderr.take().context("Whisper doesn't answer")?);
    let mut line = vec![];
    while reports.read_until(b'\n', &mut line)? > 0 {
        // It would now write nonsense in a language that it doesn't know. That takes seconds.
        if let Some(found) = other_language(&String::from_utf8_lossy(&line)) {
            let _ = run.kill();
            let _ = (run.wait(), writer.join(), reader.join());
            return Ok((String::new(), found));
        }
        line.clear();
    }
    let _ = writer.join();
    let out = reader.join().unwrap_or_else(|_| Ok(vec![]))?;
    ensure!(run.wait()?.success(), "Whisper stopped unexpectedly");
    understood(&String::from_utf8_lossy(&out))
}

/// The language in Whisper's report, if it isn't English.
fn other_language(report: &str) -> Option<String> {
    let (_, found) = report.split_once("auto-detected language: ")?;
    let found = found.split_whitespace().next()?;
    (found != "en").then(|| found.into())
}

fn understood(answer: &str) -> Result<(String, String)> {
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
        return Ok((String::new(), output.result.language));
    }
    let text: String = output
        .transcription
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    let text = text.trim();
    // Such as [BLANK_AUDIO] or (music).
    let sound_only = text.starts_with(['[', '(', '*']) && text.ends_with([']', ')', '*']);
    // A letter that was cut in half.
    let text = if sound_only { "" } else { text }.replace('\u{FFFD}', "");
    Ok((text, output.result.language))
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
    /// How many frames need the pitch of a voice: 0.15 seconds.
    const VOICED: usize = 5;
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
pub struct Microphone {
    device: HWAVEIN,
    // Boxed, because Windows keeps pointers to both while it records.
    blocks: Vec<(Box<WAVEHDR>, Box<[i16; RATE / 20]>)>,
    next: usize,
}

const HEADER: u32 = size_of::<WAVEHDR>() as u32;

impl Microphone {
    pub fn open(number: u32) -> Result<Self> {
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
    pub fn read(&mut self) -> Result<Vec<i16>> {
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
    (folder, speech): (&Path, Speech),
    number: u32,
    stop: &AtomicBool,
    finish: &AtomicBool,
    tell: impl Fn(Heard) + Sync,
) -> Result<()> {
    let mut microphone = Microphone::open(number)?;
    follow((folder, speech), stop, finish, tell, move || {
        std::thread::sleep(Duration::from_millis(30));
        microphone.read().map(Some)
    })
}

/// What follows "Hey Sali", in lower case. None if nobody called her.
fn called(text: &str) -> Option<String> {
    const HELLO: [&str; 8] = ["hey", "hay", "hi", "hello", "ok", "okay", "a", "he"];
    const NAME: [&str; 12] = [
        "sali", "sally", "saly", "sallie", "salley", "sari", "sully", "salli", "solly", "sahli",
        "saali", "sarli",
    ];
    let text = text.to_lowercase();
    let words = text.split(|c: char| !c.is_alphanumeric() && c != '\'');
    let words: Vec<_> = words.filter(|w| !w.is_empty()).collect();
    let at = words
        .windows(2)
        .take(3)
        .position(|w| HELLO.contains(&w[0]) && NAME.contains(&w[1]))?;
    Some(words[at + 2..].join(" "))
}

/// Can Sali listen for her name? It is an English name, so this needs the English model.
pub fn can_wait() -> bool {
    folder().is_ok_and(|f| missing_in(&f, Speech::English) == 0)
}

/// Waits until somebody says "Hey Sali", and gives what they said after it. The sound of
/// everything else is forgotten at once.
pub fn wait_for_name(speech: Speech, stop: &AtomicBool) -> Result<Option<String>> {
    let folder = folder()?;
    let number = crate::microphone::find()
        .context("There is no microphone")?
        .number;
    let mut microphone = Microphone::open(number)?;
    let mut cutter = Cutter::default();
    while !stop.load(SeqCst) {
        std::thread::sleep(Duration::from_millis(30));
        for sentence in cutter.push(&microphone.read()?) {
            if let Some(rest) = name_in(&folder, speech, &sentence)? {
                return Ok(Some(rest));
            }
        }
    }
    Ok(None)
}

fn name_in(folder: &Path, speech: Speech, sentence: &[i16]) -> Result<Option<String>> {
    // The name comes first, so the rest of a long sentence is not worth the work.
    let start = &sentence[..sentence.len().min(3 * RATE)];
    let (text, _) = run(folder, ENGLISH.file, "en", start)?;
    let Some(rest) = called(&text) else {
        return Ok(None);
    };
    if rest.is_empty() && sentence.len() == start.len() {
        return Ok(Some(rest));
    }
    let whole = recognise(folder, speech, sentence)?;
    // In Sinhala letters her name looks different: it is then the first two words.
    let after = called(&whole).unwrap_or_else(|| {
        let words: Vec<_> = whole.split_whitespace().skip(2).collect();
        words.join(" ")
    });
    Ok(Some(after))
}

/// Listens for her name on its own thread, until this is dropped.
pub struct Waiting {
    stop: Arc<AtomicBool>,
    /// What was said after the name, or why she can't listen for it.
    pub called: Receiver<Result<String, String>>,
}

impl Waiting {
    pub fn start(speech: Speech, wake: impl Fn() + Send + 'static) -> Self {
        let (tx, called) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let until = stop.clone();
        std::thread::spawn(move || {
            let result = wait_for_name(speech, &until);
            if let Some(answer) = result.map_err(|e| e.to_string()).transpose() {
                let _ = tx.send(answer);
                wake();
            }
        });
        Self { stop, called }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

/// `next` gives more sound, or None when there is no more.
fn follow(
    (folder, speech): (&Path, Speech),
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
                let text = recognise(folder, speech, &sentence)?;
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
    fn comes_only_when_called() {
        let rest = |text: &str| called(text);
        assert_eq!(rest("Hey, Sally.").as_deref(), Some(""));
        assert_eq!(
            rest("Hey Sali, what time is it?").as_deref(),
            Some("what time is it")
        );
        assert_eq!(rest("Um, hello Sali!").as_deref(), Some(""));
        for other in [
            "Sally went home.",
            "Hey, sorry.",
            "I said hi to my friend, hey Sali",
            "",
            "Hey",
        ] {
            assert_eq!(rest(other), None, "{other}");
        }
    }

    /// Needs the same folders as the next test.
    #[test]
    #[ignore = "needs Whisper and recordings"]
    fn live_hears_her_name() {
        let folder = PathBuf::from(std::env::var_os("SALI_WHISPER").unwrap());
        for file in std::fs::read_dir(std::env::var_os("SALI_SOUNDS").unwrap()).unwrap() {
            let file = file.unwrap().path();
            let found = name_in(&folder, Speech::Both, &read_wav(&file)).unwrap();
            let name = file.file_stem().unwrap().to_string_lossy().to_string();
            println!("{name}: {found:?}");
            assert_eq!(found.is_some(), name.contains("Hey Sali"), "{name}");
        }
    }

    fn read_wav(file: &Path) -> Vec<i16> {
        let bytes = std::fs::read(file).unwrap();
        let start = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
        let sound = bytes[start..].chunks_exact(2);
        sound.map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
    }

    #[test]
    fn notices_another_language() {
        let report = |l| format!("whisper_full_with_state: auto-detected language: {l} (p = 0.9)");
        assert_eq!(other_language(&report("hi")).as_deref(), Some("hi"));
        assert_eq!(other_language(&report("en")), None);
        assert_eq!(other_language("whisper_init: loading"), None);
    }

    #[test]
    fn long_speech_is_cut_where_it_is_quiet() {
        let sound = [voice(5.0), noise(0.4, |_| 20.0), voice(6.0)].concat();
        let pieces = short_pieces(&sound);
        assert_eq!(pieces.iter().map(|p| p.len()).sum::<usize>(), sound.len());
        assert_eq!(pieces.len(), 2);
        let cut = pieces[0].len() as f32 / RATE as f32;
        assert!((5.0..5.4).contains(&cut), "{cut}");
    }

    #[test]
    fn a_guess_is_no_answer() {
        let answer = |text: &str, p: f32| {
            let json = format!(
                r#"{{"result":{{"language":"en"}},"transcription":[{{"text":" {text}","tokens":[{{"text":"[_BEG_]","p":0.1}},{{"text":" a","p":{p}}}]}}]}}"#
            );
            understood(&json).unwrap().0
        };
        assert_eq!(answer("Close Chrome.", 0.9), "Close Chrome.");
        assert_eq!(answer("Close Chrome.", 0.4), "");
        assert_eq!(answer("[BLANK_AUDIO]", 0.9), "");
        assert_eq!(
            understood(r#"{"result":{"language":"en"},"transcription":[]}"#)
                .unwrap()
                .0,
            ""
        );
        assert!(understood("").is_err());
    }

    /// Needs SALI_WHISPER, a folder where Whisper is or will be, and SALI_SOUNDS, a folder with
    /// recordings. Prints what Whisper understands.
    #[test]
    #[ignore = "needs Whisper and recordings"]
    fn live_whisper_understands_recordings() {
        let folder = PathBuf::from(std::env::var_os("SALI_WHISPER").unwrap());
        let size = missing_in(&folder, Speech::Both);
        let done = AtomicU64::new(0);
        install_in(&folder, Speech::Both, &done).unwrap();
        assert_eq!(done.load(SeqCst), size);
        assert_eq!(missing_in(&folder, Speech::Both), 0);
        let mut files: Vec<_> = std::fs::read_dir(std::env::var_os("SALI_SOUNDS").unwrap())
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            let mut sound = read_wav(&file);
            sound.extend(noise(1.0, |_| 20.0));
            let mut pieces = sound.chunks(800).map(<[i16]>::to_vec);
            let heard = std::sync::Mutex::new(vec![]);
            let (stop, finish) = (AtomicBool::new(false), AtomicBool::new(false));
            let began = std::time::Instant::now();
            let tell = |h| heard.lock().unwrap().push(h);
            follow((&folder, Speech::Both), &stop, &finish, tell, || {
                Ok(pieces.next())
            })
            .unwrap();
            let heard = heard.into_inner().unwrap();
            let sure: Vec<_> = heard.iter().filter(|h| **h != Heard::Speaking).collect();
            let name = file.file_name().unwrap();
            println!("{name:?} {} ms {sure:?}", began.elapsed().as_millis());
        }
    }
}
