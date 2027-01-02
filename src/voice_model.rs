//! Supertonic, a natural voice that runs on this PC. This part lives in the helper.

use crate::helper::{Library, threads};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::ffi::{CString, c_char, c_void};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
pub struct Order {
    pub text: String,
    pub speaker: i32,
}

type Text = *const c_char;

/// The settings of sherpa-onnx 2.0.4, in its order. Parts for other kinds of voices stay empty.
#[repr(C)]
struct Settings {
    vits: [usize; 7],
    threads: i32,
    debug: i32,
    provider: Text,
    matcha: [usize; 7],
    kokoro: [usize; 8],
    kitten: [usize; 6],
    zipvoice: [usize; 8],
    pocket: [usize; 8],
    supertonic: [Text; 7],
    rule_fsts: Text,
    sentences: i32,
    rule_fars: Text,
    silence: f32,
}

#[repr(C)]
struct How {
    silence: f32,
    speed: f32,
    speaker: i32,
    reference: *const f32,
    reference_len: i32,
    reference_rate: i32,
    reference_text: Text,
    steps: i32,
    extra: Text,
    codepoints: *const i32,
    codepoints_lens: *const i32,
    codepoints_sentences: i32,
    tokens: *const Text,
    tokens_lens: *const i32,
    tokens_sentences: i32,
}

#[repr(C)]
struct Sound {
    samples: *const f32,
    count: i32,
    rate: i32,
}

type Create = unsafe extern "C" fn(*const Settings) -> *const c_void;
type Generate =
    unsafe extern "C" fn(*const c_void, Text, *const How, *const c_void, *mut c_void) -> *const Sound;
type Free = unsafe extern "C" fn(*const Sound);

struct Loaded {
    voice: *const c_void,
    generate: Generate,
    free: Free,
    _library: Library,
}

pub struct Model {
    folder: PathBuf,
    loaded: Option<Loaded>,
}

impl Model {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
            loaded: None,
        }
    }

    fn load(&self) -> Result<Loaded> {
        let files = [
            "duration_predictor.int8.onnx",
            "text_encoder.int8.onnx",
            "vector_estimator.int8.onnx",
            "vocoder.int8.onnx",
            "tts.json",
            "unicode_indexer.bin",
            "voice.bin",
        ];
        // The helper runs in the folder of these files, so their names are enough.
        let files = files.map(|f| CString::new(f).expect("no zero inside"));
        let library = Library::load(&self.folder.join("sherpa-onnx-c-api.dll"))?;
        // SAFETY: the types are those of this version, and the download is exactly this version.
        // The library copies the settings.
        unsafe {
            let create: Create = library.get("SherpaOnnxCreateOfflineTts")?;
            let settings = Settings {
                vits: [0; 7],
                threads: threads(4),
                debug: 0,
                provider: c"cpu".as_ptr(),
                matcha: [0; 7],
                kokoro: [0; 8],
                kitten: [0; 6],
                zipvoice: [0; 8],
                pocket: [0; 8],
                supertonic: std::array::from_fn(|i| files[i].as_ptr()),
                rule_fsts: std::ptr::null(),
                sentences: 1,
                rule_fars: std::ptr::null(),
                silence: 0.2,
            };
            let voice = create(&settings);
            ensure!(!voice.is_null(), "The voice can't be loaded");
            Ok(Loaded {
                voice,
                generate: library.get("SherpaOnnxOfflineTtsGenerateWithConfig")?,
                free: library.get("SherpaOnnxDestroyOfflineTtsGeneratedAudio")?,
                _library: library,
            })
        }
    }

    /// Gives how many values a second has, and then the sound. Without text it only gets ready.
    pub fn answer(&mut self, work: &[u8]) -> Result<Vec<u8>> {
        let order: Order = serde_json::from_slice(work)?;
        if self.loaded.is_none() {
            self.loaded = Some(self.load()?);
        }
        let model = self.loaded.as_ref().context("The voice isn't loaded")?;
        if order.text.is_empty() {
            return Ok(44100u32.to_le_bytes().to_vec());
        }
        let text = CString::new(order.text.replace('\0', " "))?;
        let how = How {
            silence: 0.2,
            speed: 1.05,
            speaker: order.speaker,
            reference: std::ptr::null(),
            reference_len: 0,
            reference_rate: 0,
            reference_text: std::ptr::null(),
            steps: 5,
            extra: c"{\"lang\":\"en\"}".as_ptr(),
            codepoints: std::ptr::null(),
            codepoints_lens: std::ptr::null(),
            codepoints_sentences: 0,
            tokens: std::ptr::null(),
            tokens_lens: std::ptr::null(),
            tokens_sentences: 0,
        };
        let none = std::ptr::null();
        // SAFETY: everything lives until the call returns. The sound is copied, then freed once.
        unsafe {
            let sound = (model.generate)(model.voice, text.as_ptr(), &how, none, std::ptr::null_mut());
            ensure!(!sound.is_null(), "The voice failed");
            let Sound { samples, count, rate } = *sound;
            let mut out = (rate as u32).to_le_bytes().to_vec();
            if !samples.is_null() && count > 0 {
                let samples = std::slice::from_raw_parts(samples, count as usize);
                let values = samples.iter().map(|s| (s.clamp(-1.0, 1.0) * 32000.0) as i16);
                out.extend(values.flat_map(i16::to_le_bytes));
            }
            (model.free)(sound);
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_have_the_right_size() {
        // As in c-api.h: a wrong size would mean wrong pointers.
        assert_eq!(size_of::<Settings>(), 8 * (7 + 2 + 7 + 8 + 6 + 8 + 8 + 7 + 4));
        assert_eq!(size_of::<How>(), 104);
    }
}
