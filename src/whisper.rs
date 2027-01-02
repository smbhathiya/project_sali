//! Better ears: Whisper, a free speech recogniser that runs on this PC. It is downloaded when you
//! ask for it. While you speak, Sali already gives it what she has, so the words appear early. The
//! sound goes straight from memory to Whisper: it is never saved, and never leaves the PC.

use crate::helper::{EARS, Library, VOICE, threads};
use crate::update::fetch;
use crate::voice::Heard;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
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

/// Runs the natural voice.
const ENGINE: Part = Part {
    link: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release.tar.bz2",
    size: 28_718_737,
    sha256: "5a1ad01f99cc4ccb4dfd2078d55bd96a3b22b369e9c55d293202f5851919a84a",
    file: "voice/engine.tar.bz2",
    mark: "ready-engine",
};
/// Supertonic 3. The program is free under the MIT licence, the voice under OpenRAIL-M.
const NATURAL: Part = Part {
    link: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2",
    size: 128_774_318,
    sha256: "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
    file: "voice/voice.tar.bz2",
    mark: "ready-voice",
};
const VOICE_FOLDER: &str = "voice";

/// The folder of the natural voice, when it is there.
pub fn voice_folder() -> Option<PathBuf> {
    let folder = folder().ok()?;
    let there = ENGINE.is_in(&folder) && NATURAL.is_in(&folder);
    there.then(|| folder.join(VOICE_FOLDER))
}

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
const NAMES: &str = "Sali, Molly, Maya, Chloe, Nova, Claude, Chrome, Edge, Firefox, Brave, Spotify, Windows.";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn folder() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("Windows didn't say where to save")?;
    Ok(PathBuf::from(base).join("Sali").join("whisper"))
}

impl Part {
    fn is_in(&self, folder: &Path) -> bool {
        // Sali 0.7.0 marked the program and the English model together.
        folder.join(self.mark).is_file()
            || ([PROGRAM.mark, ENGLISH.mark].contains(&self.mark) && folder.join("ready").is_file())
    }
}

/// How much has to be downloaded before Sali understands this well, and speaks naturally if that
/// is what you want.
pub fn missing(speech: Speech, natural: bool) -> u64 {
    folder().map_or(0, |f| {
        missing_in(&f, speech) + if natural { missing_voice(&f) } else { 0 }
    })
}

fn missing_in(folder: &Path, speech: Speech) -> u64 {
    let parts = speech.parts().iter().filter(|p| !p.is_in(folder));
    parts.map(|p| p.size).sum()
}

fn missing_voice(folder: &Path) -> u64 {
    let parts = [&ENGINE, &NATURAL].into_iter().filter(|p| !p.is_in(folder));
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
    EARS.stop();
    VOICE.stop();
    std::fs::remove_dir_all(folder()?).context("The speech files are in use. Try again in a moment")
}

/// Downloads what is missing, makes sure it arrived unchanged, and tries it.
pub fn install(speech: Speech, natural: bool, done: &AtomicU64) -> Result<()> {
    install_in(&folder()?, speech, natural, done)
}

fn install_in(folder: &Path, speech: Speech, natural: bool, done: &AtomicU64) -> Result<()> {
    let mut before = 0;
    let voice: &[Part] = if natural { &[ENGINE, NATURAL] } else { &[] };
    let all = speech.parts().iter().chain(voice);
    for part in all.filter(|p| !p.is_in(folder)) {
        let file = folder.join(part.file);
        let tell = |n| done.store(before + n, SeqCst);
        fetch(part.link, part.size, part.sha256, &file, &tell)?;
        before += part.size;
        match part.mark {
            m if m == PROGRAM.mark => {
                unpack(&file, folder)?;
                let _ = std::fs::remove_file(&file);
            }
            m if m == ENGINE.mark || m == NATURAL.mark => {
                let result = unpack_voice(&file, part.mark == ENGINE.mark);
                let _ = std::fs::remove_file(&file);
                result?;
            }
            m => {
                let speech = if m == ENGLISH.mark { Speech::English } else { Speech::Sinhala };
                ask(folder, speech, None, Care::Full, &vec![0; RATE])?;
            }
        }
        std::fs::write(folder.join(part.mark), "1").context("The speech files can't be saved")?;
    }
    Ok(())
}

/// Windows can unpack this kind of archive itself.
fn unpack_voice(archive: &Path, engine: bool) -> Result<()> {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut tar = Command::new(Path::new(&windows).join(r"System32\tar.exe"));
    let folder = archive.parent().context("The voice can't be unpacked")?;
    tar.arg("-xjf").arg(archive).arg("-C").arg(folder);
    if engine {
        tar.args(["--strip-components=2", "*/lib/onnxruntime.dll", "*/lib/sherpa-onnx-c-api.dll"]);
    } else {
        tar.arg("--strip-components=1");
    }
    let status = tar
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    ensure!(status.is_ok_and(|s| s.success()), "The voice can't be unpacked");
    Ok(())
}

/// Takes only the files that are needed out of the archive.
fn unpack(zip: &Path, folder: &Path) -> Result<()> {
    let file = std::fs::File::open(zip).context("Whisper can't be unpacked")?;
    let mut archive = zip::ZipArchive::new(file).context("Whisper can't be unpacked")?;
    for i in 0..archive.len() {
        let mut inside = archive.by_index(i).context("Whisper can't be unpacked")?;
        let name = inside.name().context("Whisper can't be unpacked")?;
        let name = name.rsplit('/').next().unwrap_or("").to_string();
        let library = name.starts_with("ggml") && name.ends_with(".dll");
        let plain = name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if plain && (library || name == "whisper.dll") {
            let mut out =
                std::fs::File::create(folder.join(name)).context("Whisper can't be saved")?;
            std::io::copy(&mut inside, &mut out).context("Whisper can't be unpacked")?;
        }
    }
    Ok(())
}

/// What Whisper heard.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Words {
    pub text: String,
    /// It was Sinhala, and not English.
    pub sinhala: bool,
    /// How certain Whisper is, from 0 to 1.
    #[serde(default)]
    pub certain: f32,
}

/// How carefully Whisper listens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Care {
    /// These words count.
    Full,
    /// Words to show while you still speak. They come much sooner.
    Quick,
    /// Only the first words, to find her name. Also a guess counts.
    Name,
}

/// Asks the helper for the words in the sound. `known` says the language if that was found out
/// before. Without sound, the helper only gets ready.
fn ask(folder: &Path, speech: Speech, known: Option<bool>, care: Care, sound: &[i16]) -> Result<Words> {
    let mut work = Vec::with_capacity(3 + sound.len() * 2);
    work.push(speech as u8);
    work.push(known.map_or(0, |sinhala| 1 + sinhala as u8));
    work.push(care as u8);
    work.extend(sound.iter().flat_map(|s| s.to_le_bytes()));
    Ok(serde_json::from_slice(&EARS.ask(folder, &work)?)?)
}

/// Loads the models before you have said anything.
fn get_ready(folder: &Path, speech: Speech) {
    let folder = folder.to_path_buf();
    std::thread::spawn(move || {
        // One after the other, so the first words don't wait for both.
        for (one, other) in [(Speech::English, Speech::Sinhala), (Speech::Sinhala, Speech::English)] {
            if speech != other {
                let _ = ask(&folder, one, None, Care::Full, &[]);
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    });
}

/// The beginning of `whisper_full_params`, as in whisper.cpp b5907. What comes after it keeps
/// the values that the library chose.
#[repr(C)]
struct Settings {
    strategy: i32,
    threads: i32,
    max_text: i32,
    offset_ms: i32,
    duration_ms: i32,
    translate: bool,
    no_context: bool,
    no_timestamps: bool,
    single_segment: bool,
    print: [bool; 4],
    token_timestamps: bool,
    thresholds: [f32; 2],
    max_len: i32,
    split_on_word: bool,
    max_tokens: i32,
    debug: bool,
    audio_ctx: i32,
    speakers: bool,
    suppress_regex: *const c_char,
    prompt: *const c_char,
    carry_prompt: bool,
    prompt_tokens: *const i32,
    prompt_tokens_len: i32,
    language: *const c_char,
    detect_language: bool,
    suppress_blank: bool,
    suppress_noises: bool,
    temperature: f32,
    max_initial_ts: f32,
    length_penalty: f32,
    temperature_step: f32,
    limits: [f32; 3],
    best_of: i32,
}

type Context_ = *mut c_void;

/// The functions of whisper.dll. On 64-bit Windows, a large structure that is passed by value
/// travels as a pointer to a copy, so these types are right.
struct Whisper {
    context_settings: unsafe extern "C" fn() -> *mut c_void,
    open: unsafe extern "C" fn(*const c_char, *const c_void) -> Context_,
    settings: unsafe extern "C" fn(i32) -> *mut Settings,
    full: unsafe extern "C" fn(Context_, *const Settings, *const f32, i32) -> i32,
    decode: unsafe extern "C" fn(Context_, *const i32, i32, i32, i32) -> i32,
    logits: unsafe extern "C" fn(Context_) -> *const f32,
    start_token: unsafe extern "C" fn(Context_) -> i32,
    language_token: unsafe extern "C" fn(Context_, i32) -> i32,
    last_language: unsafe extern "C" fn() -> i32,
    language: unsafe extern "C" fn(i32) -> *const c_char,
    segments: unsafe extern "C" fn(Context_) -> i32,
    text: unsafe extern "C" fn(Context_, i32) -> *const c_char,
    tokens: unsafe extern "C" fn(Context_, i32) -> i32,
    token_text: unsafe extern "C" fn(Context_, i32, i32) -> *const c_char,
    token_p: unsafe extern "C" fn(Context_, i32, i32) -> f32,
    _libraries: [Library; 2],
}

impl Whisper {
    fn load(folder: &Path) -> Result<Self> {
        let ggml = Library::load(&folder.join("ggml.dll"))?;
        let w = Library::load(&folder.join("whisper.dll"))?;
        let path = CString::new(folder.to_string_lossy().as_bytes())?;
        // SAFETY: these are the types of this version, and the download is exactly this version.
        unsafe {
            // Picks the variant that suits this processor.
            let pick: unsafe extern "C" fn(*const c_char) = ggml.get("ggml_backend_load_all_from_path")?;
            pick(path.as_ptr());
            Ok(Self {
                context_settings: w.get("whisper_context_default_params_by_ref")?,
                open: w.get("whisper_init_from_file_with_params")?,
                settings: w.get("whisper_full_default_params_by_ref")?,
                full: w.get("whisper_full")?,
                decode: w.get("whisper_decode")?,
                logits: w.get("whisper_get_logits")?,
                start_token: w.get("whisper_token_sot")?,
                language_token: w.get("whisper_token_lang")?,
                last_language: w.get("whisper_lang_max_id")?,
                language: w.get("whisper_lang_str")?,
                segments: w.get("whisper_full_n_segments")?,
                text: w.get("whisper_full_get_segment_text")?,
                tokens: w.get("whisper_full_n_tokens")?,
                token_text: w.get("whisper_full_get_token_text")?,
                token_p: w.get("whisper_full_get_token_p")?,
                _libraries: [ggml, w],
            })
        }
    }
}

/// Whisper with its models, inside the helper.
pub struct Model {
    folder: PathBuf,
    whisper: Option<Whisper>,
    english: Option<Context_>,
    sinhala: Option<Context_>,
}

impl Model {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
            whisper: None,
            english: None,
            sinhala: None,
        }
    }

    pub fn answer(&mut self, work: &[u8]) -> Result<Vec<u8>> {
        let (Some(&[speech, known, care]), Some(sound)) = (work.first_chunk(), work.get(3..)) else {
            bail!("There is no sound");
        };
        let speech = match speech {
            0 => Speech::Both,
            1 => Speech::English,
            _ => Speech::Sinhala,
        };
        let care = [Care::Full, Care::Quick, Care::Name][care.min(2) as usize];
        let known = [None, Some(false), Some(true)][known.min(2) as usize];
        let sound: Vec<f32> = sound
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect();
        let words = if sound.is_empty() {
            for sinhala in [false, true] {
                let other = if sinhala { Speech::English } else { Speech::Sinhala };
                if speech != other {
                    self.model(sinhala)?;
                }
            }
            Words::default()
        } else {
            self.recognise(speech, known, care, &sound)?
        };
        Ok(serde_json::to_vec(&words)?)
    }

    fn model(&mut self, sinhala: bool) -> Result<(&Whisper, Context_)> {
        if self.whisper.is_none() {
            self.whisper = Some(Whisper::load(&self.folder)?);
        }
        let w = self.whisper.as_ref().context("Whisper isn't loaded")?;
        let place = if sinhala { &mut self.sinhala } else { &mut self.english };
        if place.is_none() {
            // The helper runs in the folder of the models.
            let file = CString::new(if sinhala { SINHALA.file } else { ENGLISH.file })?;
            // SAFETY: the name ends with zero, and the settings are the library's own.
            let model = unsafe { (w.open)(file.as_ptr(), (w.context_settings)()) };
            ensure!(!model.is_null(), "Whisper doesn't run on this PC");
            *place = Some(model);
        }
        Ok((w, place.context("Whisper isn't loaded")?))
    }

    fn recognise(&mut self, speech: Speech, known: Option<bool>, care: Care, sound: &[f32]) -> Result<Words> {
        let maybe_english = speech != Speech::Sinhala && known != Some(true);
        if maybe_english || speech == Speech::English {
            let (w, model) = self.model(false)?;
            let (mut text, mut certain) = write(w, model, "en", care, care != Care::Full, sound)?;
            if speech == Speech::English || known.is_some() || is_english(w, model)? {
                // A small window is right nearly always. If not, it shows.
                if care == Care::Full && (certain < 0.7 || repeats(&text)) {
                    (text, certain) = write(w, model, "en", care, true, sound)?;
                }
                let unclear = match care {
                    Care::Full => certain < 0.6,
                    Care::Quick => certain < 0.6 || repeats(&text),
                    Care::Name => certain < 0.3,
                };
                let text = if unclear { String::new() } else { text };
                return Ok(Words { text, sinhala: false, certain });
            }
        }
        let sinhala = true;
        let (w, model) = self.model(sinhala)?;
        let (mut all, mut least) = (String::new(), 1.0f32);
        for piece in short_pieces(sound) {
            let (text, certain) = write(w, model, "si", care, true, piece)?;
            if certain < 0.6 || text.is_empty() {
                continue;
            }
            least = least.min(certain);
            if !all.is_empty() {
                all.push(' ');
            }
            all.push_str(&text);
        }
        Ok(Words { text: all, sinhala, certain: least })
    }
}

/// The language of what was just written. Whisper still knows the sound, so this asks it only for
/// one more word: the name of the language. Its own function would listen to everything again.
fn is_english(w: &Whisper, model: Context_) -> Result<bool> {
    // SAFETY: the model has just listened to something. There is a value for every token, and
    // the tokens of the languages are among them. Names of languages live forever.
    unsafe {
        let start = (w.start_token)(model);
        ensure!((w.decode)(model, &start, 1, 0, threads(8)) == 0, "Whisper failed");
        let values = (w.logits)(model);
        ensure!(!values.is_null(), "Whisper failed");
        let value = |n: &i32| *values.add((w.language_token)(model, *n) as usize);
        let best = (0..=(w.last_language)()).max_by(|a, b| value(a).total_cmp(&value(b)));
        let name = (w.language)(best.context("Whisper was unclear")?);
        ensure!(!name.is_null(), "Whisper was unclear");
        Ok(CStr::from_ptr(name) == c"en")
    }
}

/// With a small window, Whisper sometimes writes the same words again and again.
fn repeats(text: &str) -> bool {
    let words: Vec<_> = text.split_whitespace().collect();
    words.windows(2).any(|a| words.windows(2).filter(|b| a == *b).count() > 2)
}

/// Gives the words, and how certain Whisper is, from 0 to 1. `wide` takes longer and is safer.
fn write(w: &Whisper, model: Context_, language: &str, care: Care, wide: bool, sound: &[f32]) -> Result<(String, f32)> {
    let names = language == "en";
    let (language, names_text) = (CString::new(language)?, CString::new(NAMES)?);
    // SAFETY: everything lives until the calls return, and every number is in its range.
    unsafe {
        static SETTINGS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        // The library makes them once, and they are never freed.
        let settings = *SETTINGS.get_or_init(|| (w.settings)(0) as usize) as *mut Settings;
        ensure!(!settings.is_null(), "Whisper failed");
        let s = &mut *settings;
        s.threads = threads(8);
        s.no_context = true;
        s.no_timestamps = true;
        s.print = [false; 4];
        // Whisper looks at 30 seconds, in 1500 steps. Fewer steps are faster.
        let (more, least) = match (care, wide) {
            (Care::Full, true) => (128, 512),
            (Care::Full, false) => (128, 256),
            _ if !names => (128, 256),
            _ => (96, 160),
        };
        s.audio_ctx = (sound.len() * 50 / RATE + more).clamp(least, 1500) as i32;
        s.language = language.as_ptr();
        s.detect_language = false;
        s.suppress_noises = true;
        // One try is enough. More of them took up to 20 seconds when a word was cut off.
        (s.best_of, s.temperature_step) = (1, 0.0);
        // Nobody says more than this. Otherwise it may repeat a word again and again.
        s.max_tokens = match care {
            Care::Name => 12,
            _ => (sound.len() * 30 / RATE + 16).min(220) as i32,
        };
        s.prompt = if names { names_text.as_ptr() } else { std::ptr::null() };
        let done = (w.full)(model, settings, sound.as_ptr(), sound.len() as i32);
        (s.language, s.prompt) = (std::ptr::null(), std::ptr::null());
        ensure!(done == 0, "Whisper failed");
        let (mut text, mut sum, mut count) = (vec![], 0.0, 0);
        for i in 0..(w.segments)(model) {
            text.extend(CStr::from_ptr((w.text)(model, i)).to_bytes());
            for t in 0..(w.tokens)(model, i) {
                if !CStr::from_ptr((w.token_text)(model, i, t)).to_bytes().starts_with(b"[_") {
                    sum += (w.token_p)(model, i, t);
                    count += 1;
                }
            }
        }
        Ok((cleaned(&String::from_utf8_lossy(&text)), sum / count.max(1) as f32))
    }
}

/// Only what somebody said, without marks for noises.
fn cleaned(text: &str) -> String {
    let text = text.trim();
    // Such as [BLANK_AUDIO] or (music).
    let sound_only = text.starts_with(['[', '(', '*']) && text.ends_with([']', ')', '*']);
    // A letter that was cut in half.
    if sound_only { "" } else { text }.replace('\u{FFFD}', "")
}

/// The Sinhala model writes only one sentence at a time, so long speech is cut where it is
/// quietest.
fn short_pieces(mut samples: &[f32]) -> Vec<&[f32]> {
    const LONGEST: usize = 8 * RATE;
    let mut pieces = vec![];
    while samples.len() > LONGEST {
        let power = |at: &usize| -> f32 {
            samples[*at..*at + FRAME * 4].iter().map(|v| v * v).sum()
        };
        let places = (LONGEST / 2..LONGEST - FRAME * 4).step_by(FRAME);
        let at = places.min_by(|a, b| power(a).total_cmp(&power(b))).unwrap_or(LONGEST) + FRAME * 2;
        let (piece, rest) = samples.split_at(at);
        pieces.push(piece);
        samples = rest;
    }
    pieces.push(samples);
    pieces
}

/// Whether a piece of sound has the pitch of a human voice.
fn has_pitch(sound: &[i16]) -> bool {
    let s: Vec<f32> = sound.iter().map(|&v| v as f32).collect();
    let mean = s.iter().sum::<f32>() / s.len().max(1) as f32;
    // The pitch is in the low tones. Hiss and the sharp sounds of some voices would hide it.
    const SMOOTH: usize = 12;
    if s.len() < RATE / 80 + SMOOTH {
        return false;
    }
    let s: Vec<f32> = s.windows(SMOOTH).map(|w| w.iter().sum::<f32>() / SMOOTH as f32 - mean).collect();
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
    /// How long the sentence was at its last loud moment. The same number means: nothing new.
    spoken: usize,
    /// How many sentences ended before this one.
    number: usize,
    /// How loud it is now.
    level: f32,
}

/// Which part of which sentence a piece of sound is.
type Mark = (usize, usize);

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
        self.level = loudness;
        let room = self.loudness.iter().copied().fold(f32::MAX, f32::min);
        let loud = loudness > (room * 2.2).max(120.0);
        self.sound.extend_from_slice(frame);
        if loud {
            self.loud += 1;
            self.quiet = 0;
            let from = self.sound.len().saturating_sub(FRAME * 2);
            self.voiced += has_pitch(&self.sound[from..]) as usize;
            self.spoken = self.sound.len();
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
            self.spoken = self.spoken.saturating_sub(extra);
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

    fn mark(&self) -> Mark {
        (self.number, self.spoken)
    }

    /// The sentence so far, if it has a voice in it.
    fn end(&mut self) -> Option<Vec<i16>> {
        let voice = self.hears_voice();
        let sound = std::mem::take(&mut self.sound);
        self.number += 1;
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
        // Enough for 5 seconds, so nothing is lost while Whisper is busy.
        for _ in 0..100 {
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

/// What belongs to somebody who listens.
pub struct Order<'a> {
    pub folder: &'a Path,
    pub speech: Speech,
    pub stop: &'a AtomicBool,
    /// Turn off the microphone. Only what was said so far counts.
    pub finish: &'a AtomicBool,
    /// How loud it is now.
    pub level: &'a AtomicU32,
    /// Nothing counts before somebody says "Hey" and this name.
    pub name: Option<&'static str>,
}

/// Listens to the microphone until `stop`.
pub fn listen(order: Order, number: u32, tell: impl Fn(Heard) + Sync) -> Result<()> {
    get_ready(order.folder, order.speech);
    let mut microphone = Microphone::open(number)?;
    let mut next = move || {
        std::thread::sleep(Duration::from_millis(30));
        microphone.read().map(Some)
    };
    let mut cutter = Cutter::default();
    let mut first = None;
    if let Some(name) = order.name {
        let Some(called) = wait_for_name(&order, name, &mut cutter, &mut next)? else {
            return Ok(());
        };
        tell(Heard::Called);
        first = Some(called);
    }
    follow(order, cutter, first, tell, next)
}

fn is_hello(word: &str) -> bool {
    [
        "hey", "hay", "hei", "hej", "hi", "hello", "ok", "okay", "yo", "a", "he", "eh", "හේ", "හෙයි", "හායි",
    ]
    .contains(&word)
}

/// How Whisper may write a name.
struct Sounds {
    whole: &'static [&'static str],
    first: &'static [char],
    middle: &'static [char],
    end: &'static [&'static str],
    not: &'static [&'static str],
}

const EE: &[&str] = &["i", "y", "ie", "ey", "ee", "ea", "ih"];
/// Sali, Sally, Saalee, Solly, Sari.
const SALI: Sounds = Sounds {
    whole: &["සාලි", "සලි", "සැලි", "සාලී", "සැලී", "siri"],
    first: &['s', 'z'],
    middle: &['l', 'r'],
    end: EE,
    not: &["sorry"],
};
/// Molly, Mollie, Moly, Maulee. Not Mary, because that is another name.
const MOLLY: Sounds = Sounds {
    whole: &["මොලි", "මොලී", "මෝලි", "මොල්ලි", "මොල්ලී", "මාලි"],
    first: &['m'],
    middle: &['l'],
    end: EE,
    not: &[],
};
/// Maya, Mya, Maia, Mayah.
const MAYA: Sounds = Sounds {
    whole: &["මායා", "මයා", "මාය", "maya", "mya", "maia", "miah"],
    first: &['m'],
    middle: &['y', 'i'],
    end: &["a", "ah", "er"],
    not: &[],
};
/// Chloe, Khloe, Cloey, Clowie.
const CHLOE: Sounds = Sounds {
    whole: &["ක්ලෝයි", "ක්ලොයි", "chloe", "khloe", "cloe", "cloey", "chloey"],
    first: &['c', 'k'],
    middle: &['l'],
    end: &["oe", "oey", "oi", "owie", "oy"],
    not: &["close"],
};
/// Nova, Novah, Nowa, Nover.
const NOVA: Sounds = Sounds {
    whole: &["නෝවා", "නොවා", "නෝව", "නොව"],
    first: &['n'],
    middle: &['v', 'w'],
    end: &["a", "ah", "er", "ar", "or"],
    not: &["never"],
};

/// Her name, in all the ways that Whisper writes it.
fn is_name(word: &str, name: &str) -> bool {
    let s = match name {
        "Molly" => MOLLY,
        "Maya" => MAYA,
        "Chloe" => CHLOE,
        "Nova" => NOVA,
        _ => SALI,
    };
    if s.whole.contains(&word) {
        return true;
    }
    let rest = word.trim_start_matches(s.first);
    let first = word.len() - rest.len();
    let vowels = rest.trim_start_matches(['a', 'o', 'u', 'e', 'h']);
    let middle = vowels.trim_start_matches(s.middle);
    (1..=2).contains(&first)
        && (1..=3).contains(&(rest.len() - vowels.len()))
        && (1..=3).contains(&(vowels.len() - middle.len()))
        && s.end.contains(&middle)
        && !s.not.contains(&word)
}

/// What follows "Hey" and her name. None if nobody called her.
fn called(text: &str, name: &str) -> Option<String> {
    let words: Vec<_> = text.split_whitespace().collect();
    let bare: Vec<String> = words
        .iter()
        .map(|w| w.to_lowercase().replace(|c: char| c.is_ascii_punctuation(), ""))
        .collect();
    let after = |n: usize| Some(words[n..].join(" "));
    for at in 0..words.len().min(3) {
        let next = bare.get(at + 1).is_some_and(|w| is_name(w, name));
        if is_hello(&bare[at]) && next {
            return after(at + 2);
        }
        let joined = ["hey", "hei", "hay", "hi", "he"].iter().filter_map(|h| bare[at].strip_prefix(h));
        if joined.into_iter().any(|w| is_name(w, name)) {
            return after(at + 1);
        }
    }
    // Only the name, and nothing else.
    (bare.len() == 1 && is_name(&bare[0], name)).then(String::new)
}

/// Can Sali listen for her name? It is an English name, so this needs the English model.
pub fn can_wait() -> bool {
    folder().is_ok_and(|f| missing_in(&f, Speech::English) == 0)
}

/// Somebody said her name.
struct Call {
    /// The whole sentence, if it is complete.
    sentence: Option<Vec<i16>>,
}

/// Waits until somebody says "Hey" and her name. The sound of everything else is forgotten at
/// once.
fn wait_for_name(
    order: &Order,
    name: &str,
    cutter: &mut Cutter,
    next: &mut impl FnMut() -> Result<Option<Vec<i16>>>,
) -> Result<Option<Call>> {
    // The name comes first, so a long sentence needs no more than these looks at its beginning.
    // The moment before the first sound is part of it.
    const LOOKS: [usize; 4] = [RATE * 11 / 10, RATE * 3 / 2, RATE * 2, RATE * 5 / 2];
    /// A pause this short may be the one after her name.
    const SHORT: usize = 4;
    let mut looked: Option<Mark> = None;
    let mut looks = 0;
    let is_called = |sound: &[i16]| -> Result<bool> {
        let start = &sound[..sound.len().min(3 * RATE)];
        let words = ask(order.folder, Speech::English, None, Care::Name, start)?;
        Ok(called(&words.text, name).is_some())
    };
    while !order.stop.load(SeqCst) {
        EARS.keep();
        let Some(sound) = next()? else { break };
        // Piece by piece: after a long look, several sentences may have come together.
        for part in sound.chunks(FRAME) {
            for sentence in cutter.push(part) {
                let seen = looked.is_some_and(|(n, at)| n + 1 == cutter.number && at == cutter.spoken);
                let long = looks >= LOOKS.len();
                (looked, looks) = (None, 0);
                if !seen && !long && is_called(&sentence)? {
                    return Ok(Some(Call { sentence: Some(sentence) }));
                }
            }
            if !cutter.hears_voice() || looked == Some(cutter.mark()) {
                continue;
            }
            let long = LOOKS.get(looks).is_some_and(|&n| cutter.sound.len() >= n);
            if long || (cutter.quiet == SHORT && looks < LOOKS.len()) {
                looks += long as usize;
                looked = Some(cutter.mark());
                if is_called(&cutter.sound)? {
                    return Ok(Some(Call { sentence: None }));
                }
            }
        }
    }
    Ok(None)
}

/// After this many quiet frames the sentence may be over, so its words are already looked up.
const EARLY: usize = 7;
/// Your first words appear after this much sound, and then there are more each time.
const FIRST: usize = RATE * 7 / 10;
const MORE: usize = RATE * 3 / 10;

enum Job {
    /// The sentence so far, while you speak.
    Early(Vec<i16>, Mark),
    /// The sentence, if this pause is its end.
    Pause(Vec<i16>, Mark),
    Whole(Vec<i16>, Mark),
}

/// `next` gives more sound, or None when there is no more. `first` is there when you called her
/// by name.
fn follow(
    order: Order,
    mut cutter: Cutter,
    first: Option<Call>,
    tell: impl Fn(Heard) + Sync,
    mut next: impl FnMut() -> Result<Option<Vec<i16>>>,
) -> Result<()> {
    let Order { folder, speech, stop, finish, level, name } = order;
    // How long the last quick look took, in milliseconds.
    let (waiting, took) = (AtomicUsize::new(0), AtomicU64::new(0));
    // The name is only in the sentence that was being said.
    let named = first.is_some().then_some(match &first {
        Some(Call { sentence: Some(_), .. }) => cutter.number - 1,
        _ => cutter.number,
    });
    let first = first.and_then(|f| f.sentence);
    std::thread::scope(|threads| {
        let (tx, rx): (_, Receiver<Job>) = channel();
        let (waiting, took, tell) = (&waiting, &took, &tell);
        let worker = threads.spawn(move || -> Result<()> {
            let mut early: Option<(Mark, Words, usize, Care)> = None;
            for job in rx {
                if stop.load(SeqCst) {
                    break;
                }
                let (sound, mark, care, whole) = match job {
                    Job::Early(sound, mark) => (sound, mark, Care::Quick, false),
                    Job::Pause(sound, mark) => (sound, mark, Care::Full, false),
                    Job::Whole(sound, mark) => (sound, mark, Care::Full, true),
                };
                let before = early.take().filter(|(m, ..)| m.0 == mark.0);
                let words = match before {
                    // Only silence came after it.
                    Some((m, words, _, before)) if m == mark && before == care => words,
                    before => {
                        // The language doesn't change inside a sentence.
                        let known = before.filter(|b| b.2 > RATE * 3 / 2 && b.1.certain > 0.7).map(|b| b.1.sinhala);
                        let began = Instant::now();
                        let words = ask(folder, speech, known, care, &sound)?;
                        if care == Care::Quick {
                            took.store(began.elapsed().as_millis() as u64, SeqCst);
                        }
                        words
                    }
                };
                let text = match named {
                    Some(n) if n == mark.0 => without_name(&words, name.unwrap_or_default()),
                    _ => words.text.clone(),
                };
                let more = waiting.fetch_sub(1, SeqCst) > 1;
                if stop.load(SeqCst) {
                    break;
                }
                if !whole {
                    early = Some((mark, words, sound.len(), care));
                    if !text.is_empty() {
                        tell(Heard::Maybe(text));
                    }
                    continue;
                }
                tell(Heard::Sure(text));
                if more {
                    tell(Heard::Speaking);
                }
            }
            Ok(())
        });
        let mut recorded = Ok(());
        let send = |job| {
            waiting.fetch_add(1, SeqCst);
            tell(Heard::Speaking);
            let _ = tx.send(job);
        };
        if let Some(sentence) = first {
            send(Job::Whole(sentence, (cutter.number - 1, cutter.spoken)));
        }
        let (mut early, mut paused, mut length) = (None, None, 0);
        while !stop.load(SeqCst) && !finish.load(SeqCst) && !worker.is_finished() {
            let sound = match next() {
                Ok(Some(sound)) => sound,
                Ok(None) => break,
                Err(e) => {
                    recorded = Err(e);
                    break;
                }
            };
            for sentence in cutter.push(&sound) {
                send(Job::Whole(sentence, (cutter.number - 1, cutter.spoken)));
                length = 0;
            }
            level.store(cutter.level as u32, SeqCst);
            if cutter.hears_voice() {
                tell(Heard::Speaking);
                // Words while you speak, if this PC is fast enough, and before the pause is over.
                // A slower PC gets as much rest as work, and so still shows words now and then.
                let took = took.load(SeqCst) as usize;
                let wait = if length == 0 { FIRST } else { MORE.max(2 * took * RATE / 1000) };
                let grown = cutter.sound.len() > length + wait && took < 1500;
                let mark = Some(cutter.mark());
                let idle = waiting.load(SeqCst) == 0;
                if idle && cutter.quiet >= EARLY && paused != mark {
                    (paused, length) = (mark, cutter.sound.len());
                    send(Job::Pause(cutter.sound.clone(), cutter.mark()));
                } else if idle && grown && cutter.quiet < EARLY && early != mark {
                    (early, length) = (mark, cutter.sound.len());
                    send(Job::Early(cutter.sound.clone(), cutter.mark()));
                }
            }
        }
        if let Some(sentence) = cutter.end() {
            send(Job::Whole(sentence, (cutter.number - 1, cutter.spoken)));
        }
        level.store(0, SeqCst);
        drop(tx);
        // This turns the microphone off. The last words may take another moment.
        drop(next);
        let recognised = worker.join().unwrap_or_else(|_| bail!("Whisper stopped."));
        recognised.and(recorded)
    })
}

/// The question after "Hey" and her name.
fn without_name(words: &Words, name: &str) -> String {
    called(&words.text, name).unwrap_or_else(|| {
        // In Sinhala letters her name may look different: it is then the first two words.
        let skip = if words.sinhala { 2 } else { 0 };
        let rest: Vec<_> = words.text.split_whitespace().skip(skip).collect();
        rest.join(" ")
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
    fn takes_only_the_libraries_out_of_the_archive() {
        use std::io::Write;
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("program.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        let how = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let text = "library ".repeat(500);
        for name in ["Release/whisper.dll", "Release/ggml-cpu.dll", "Release/main.exe", "../ggml-evil/x.exe"] {
            zip.start_file(name, how).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let out = folder.path().join("out");
        std::fs::create_dir(&out).unwrap();
        unpack(&file, &out).unwrap();
        let mut names: Vec<_> = std::fs::read_dir(&out).unwrap().map(|f| f.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["ggml-cpu.dll", "whisper.dll"]);
        assert_eq!(std::fs::read_to_string(out.join("whisper.dll")).unwrap(), text);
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
    fn hears_a_voice_through_hiss() {
        // As loud as the voice.
        let hiss = noise(1.0, |_| 3000.0);
        let both: Vec<i16> = voice(1.0).iter().zip(&hiss).map(|(v, h)| v / 2 + h / 2).collect();
        let found = |s: &[i16]| s.chunks_exact(FRAME * 2).filter(|c| has_pitch(c)).count();
        assert!(found(&both) > 12, "{}", found(&both));
        assert!(found(&hiss) < 3, "{}", found(&hiss));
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
        for (text, rest) in [
            ("Hey, Sally.", ""),
            ("Hey Sali, what time is it?", "what time is it?"),
            ("Um, hello Sali!", ""),
            ("Heysali, open Chrome", "open Chrome"),
            ("Hi Saalee", ""),
            ("Hey Siri, stop", "stop"),
            ("Sali!", ""),
            ("හේ සාලි වෙලාව කීයද", "වෙලාව කීයද"),
        ] {
            assert_eq!(called(text, "Sali").as_deref(), Some(rest), "{text}");
        }
        for other in [
            "Sally went home.",
            "Hey, sorry.",
            "Hey, silly.",
            "I said hi to my friend, hey Sali",
            "There is a sale on Sunday",
            "Hey Charlie",
            "",
            "Hey",
        ] {
            assert_eq!(called(other, "Sali"), None, "{other}");
        }
        let sinhala = Words { text: "හේ සෑලියේ වෙලාව කීයද".into(), sinhala: true, certain: 1.0 };
        assert_eq!(without_name(&sinhala, "Sali"), "වෙලාව කීයද");
    }

    #[test]
    fn each_character_has_her_own_name() {
        for (text, name) in [
            ("Hey Sally, stop.", "Sali"),
            ("Hey Molly, stop.", "Molly"),
            ("Hi, Mollie! Stop.", "Molly"),
            ("Hey Maya, stop.", "Maya"),
            ("Hey Chloe, stop.", "Chloe"),
            ("Hey Nova, stop.", "Nova"),
            ("Henova. Stop.", "Nova"),
            ("හේ නෝවා stop", "Nova"),
        ] {
            for who in ["Sali", "Molly", "Maya", "Chloe", "Nova"] {
                assert_eq!(called(text, who).is_some(), who == name, "{text} {who}");
            }
        }
        for other in ["Hey Mary", "Hey Polly", "Hey, never mind", "Hey Noah", "He moved over", "Hey, no"] {
            assert!(["Molly", "Maya", "Chloe", "Nova"].iter().all(|n| called(other, n).is_none()), "{other}");
        }
    }

    #[test]
    fn notices_repeated_words() {
        assert!(repeats("Hey Nova, Hey Nova, Hey Nova, Hey"));
        assert!(!repeats("Close Chrome, and then close Chrome again."));
        assert!(!repeats(""));
    }

    /// Listens to a recording as if it came from the microphone, `speed` times as fast.
    fn hear(file: &Path, name: Option<&'static str>, speed: u32) -> (Vec<(u128, Heard)>, Duration) {
        let folder = PathBuf::from(std::env::var_os("SALI_WHISPER").unwrap());
        let mut sound = noise(0.5, |_| 20.0);
        sound.extend(read_wav(file));
        let spoken = sound.iter().rposition(|v| v.unsigned_abs() > 600).unwrap_or(0);
        sound.extend(noise(2.5, |_| 20.0));
        let mut pieces = sound.chunks(480).map(<[i16]>::to_vec);
        let (stop, finish, level) = Default::default();
        let order = Order { folder: &folder, speech: Speech::Both, stop: &stop, finish: &finish, level: &level, name };
        let heard = std::sync::Mutex::new(vec![]);
        let began = Instant::now();
        let tell = |h| heard.lock().unwrap().push((began.elapsed().as_millis(), h));
        let mut count = 0;
        let mut next = || {
            count += 1;
            let due = Duration::from_millis(30) * count / speed;
            std::thread::sleep(due.saturating_sub(began.elapsed()));
            Ok(pieces.next())
        };
        let mut cutter = Cutter::default();
        let mut first = None;
        if let Some(name) = name {
            match wait_for_name(&order, name, &mut cutter, &mut next).unwrap() {
                Some(called) => first = Some(called),
                None => return (vec![], Duration::ZERO),
            }
            tell(Heard::Called);
        }
        follow(order, cutter, first, tell, next).unwrap();
        let mut heard = heard.into_inner().unwrap();
        heard.retain(|h| h.1 != Heard::Speaking);
        (heard, Duration::from_millis((spoken / 16) as u64))
    }

    fn sounds() -> Vec<PathBuf> {
        let folder = std::env::var_os("SALI_SOUNDS").unwrap();
        let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        files
    }

    /// Needs SALI_WHISPER with the speech files, SALI_SOUNDS with recordings, and SALI_EXE.
    /// Recordings that call somebody start with the name.
    #[test]
    #[ignore = "needs Whisper and recordings"]
    fn live_hears_her_name() {
        let (mut right, mut wrong) = (0, vec![]);
        let only = std::env::var("SALI_NAME").unwrap_or_default();
        for who in ["Sali", "Molly", "Nova"].into_iter().filter(|w| only.is_empty() || *w == only) {
            for file in sounds() {
                let name = file.file_stem().unwrap().to_string_lossy().to_string();
                let (heard, end) = hear(&file, Some(who), 1);
                println!("{who} {name}: ended at {} ms {heard:?}", end.as_millis());
                if heard.is_empty() == name.starts_with(&who.to_lowercase()) {
                    wrong.push(format!("{who} {name}"));
                } else {
                    right += 1;
                }
            }
        }
        println!("{right} right, wrong: {wrong:?}");
        assert!(wrong.len() * 10 <= right, "{wrong:?}");
    }

    fn read_wav(file: &Path) -> Vec<i16> {
        let bytes = std::fs::read(file).unwrap();
        let start = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
        let sound = bytes[start..].chunks_exact(2);
        sound.map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
    }

    #[test]
    fn long_speech_is_cut_where_it_is_quiet() {
        let sound = [voice(5.0), noise(0.4, |_| 20.0), voice(6.0)].concat();
        let sound: Vec<f32> = sound.iter().map(|&v| v as f32 / 32768.0).collect();
        let pieces = short_pieces(&sound);
        assert_eq!(pieces.iter().map(|p| p.len()).sum::<usize>(), sound.len());
        assert_eq!(pieces.len(), 2);
        let cut = pieces[0].len() as f32 / RATE as f32;
        assert!((5.0..5.4).contains(&cut), "{cut}");
    }

    #[test]
    fn noises_are_no_words() {
        assert_eq!(cleaned(" Close Chrome. "), "Close Chrome.");
        assert_eq!(cleaned("[BLANK_AUDIO]"), "");
        assert_eq!(cleaned("(music)"), "");
    }

    #[test]
    fn the_settings_are_where_the_library_has_them() {
        // Worked out from whisper.h of b5907.
        assert_eq!(std::mem::offset_of!(Settings, token_timestamps), 28);
        assert_eq!(std::mem::offset_of!(Settings, audio_ctx), 56);
        assert_eq!(std::mem::offset_of!(Settings, prompt), 72);
        assert_eq!(std::mem::offset_of!(Settings, language), 104);
        assert_eq!(std::mem::offset_of!(Settings, suppress_noises), 114);
        assert_eq!(std::mem::offset_of!(Settings, best_of), 144);
    }

    /// Gets the real voice into a new folder, as Sali does on another PC. Needs SALI_EXE.
    #[test]
    #[ignore = "downloads 157 MB"]
    fn live_voice_download() {
        let folder = tempfile::tempdir().unwrap();
        for part in Speech::Both.parts() {
            std::fs::write(folder.path().join(part.mark), "1").unwrap();
        }
        let size = missing_voice(folder.path());
        let done = AtomicU64::new(0);
        install_in(folder.path(), Speech::Both, true, &done).unwrap();
        assert_eq!((done.load(SeqCst), missing_voice(folder.path())), (size, 0));
        let voice = folder.path().join(VOICE_FOLDER);
        let files = std::fs::read_dir(&voice).unwrap().flatten();
        let files: Vec<_> = files.map(|f| f.file_name().into_string().unwrap()).collect();
        println!("{files:?}");
        assert!(!files.iter().any(|f| f.ends_with("bz2")), "the archives are gone");
        let work = br#"{"text": "Hello.", "speaker": 1}"#;
        assert!(VOICE.ask(&voice, work).unwrap().len() > 20_000);
        VOICE.stop();
    }

    /// Needs the same as the test above. Prints what Whisper understands, and when.
    #[test]
    #[ignore = "needs Whisper and recordings"]
    fn live_whisper_understands_recordings() {
        for file in sounds() {
            let (heard, end) = hear(&file, None, 1);
            println!("{:?}: ended at {} ms {heard:?}", file.file_name().unwrap(), end.as_millis());
        }
    }
}
