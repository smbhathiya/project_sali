//! Sali's ears and voice: the speech recognition and the voices that come with Windows. Both work
//! on this PC without the internet, and nothing you say is kept.

use crate::whisper;
use anyhow::{Context, Result, ensure};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Win32::Media::Audio::waveInGetNumDevs;
use windows::Win32::Media::Speech::*;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::core::{GUID, HSTRING, IUnknown, Interface, PCWSTR, PWSTR};

const NO_MICROPHONE: &str = "I can't find a microphone. Connect one and try again.";
/// A pause this long ends a question.
const PAUSE: Duration = Duration::from_millis(1600);

/// Keeps COM ready on a thread. Make it before, and drop it after, everything that uses COM.
struct Com(bool);

impl Com {
    fn new() -> Self {
        // SAFETY: a success is paired with `CoUninitialize` on the same thread.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: see `new`.
            unsafe { CoUninitialize() };
        }
    }
}

fn make<T: Interface>(class: &GUID) -> windows::core::Result<T> {
    // SAFETY: plain creation of a COM object. `T` is asked for, not assumed.
    unsafe { CoCreateInstance(class, None, CLSCTX_ALL) }
}

fn has_microphone() -> bool {
    // SAFETY: only counts devices.
    unsafe { waveInGetNumDevs() > 0 }
}

/// Is a microphone connected? Stays right when one is plugged in or out.
pub fn watch_microphones(wake: impl Fn() + Send + 'static) -> Arc<AtomicBool> {
    let found = Arc::new(AtomicBool::new(false));
    let shared = Arc::downgrade(&found);
    std::thread::spawn(move || {
        while let Some(found) = shared.upgrade() {
            let now = has_microphone();
            if found.swap(now, SeqCst) != now {
                wake();
            }
            drop(found);
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    found
}

#[derive(Debug, PartialEq)]
pub enum Heard {
    /// Somebody is speaking. The words come later.
    Speaking,
    /// The words so far. They can still change.
    Maybe(String),
    Sure(String),
    Ended(Option<String>),
}

/// Listens until this is dropped.
pub struct Listening {
    stop: Arc<AtomicBool>,
    /// Only Whisper needs this. The recognition of Windows already gave all words.
    finish: Option<Arc<AtomicBool>>,
    pub heard: Receiver<Heard>,
    /// How long to wait for more after the last certain words.
    pub pause: Duration,
}

impl Listening {
    /// Turns the microphone off, but still gives the words that were already spoken, and then
    /// `Ended`. False if there is nothing to wait for.
    pub fn finish(&self) -> bool {
        let Some(finish) = &self.finish else {
            return false;
        };
        finish.store(true, SeqCst);
        true
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
    }
}

/// Ears for tests, and what they will hear.
#[cfg(test)]
pub fn pretend() -> (Sender<Heard>, Listening) {
    let (tx, heard) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let listening = Listening {
        stop,
        finish: None,
        heard,
        pause: PAUSE,
    };
    (tx, listening)
}

/// Starts listening to the microphone.
pub fn listen(wake: impl Fn() + Send + Sync + 'static) -> Listening {
    let (tx, heard) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let until = stop.clone();
    let whisper = whisper::ready();
    let finish = whisper.is_some().then(Arc::<AtomicBool>::default);
    let finished = finish.clone().unwrap_or_default();
    // Whisper only starts after a pause, so most of the waiting is already done.
    let pause = if whisper.is_some() { PAUSE / 3 } else { PAUSE };
    std::thread::spawn(move || {
        let tell = |what| {
            let _ = tx.send(what);
            wake();
        };
        let result = match whisper {
            Some(_) if !has_microphone() => Err(anyhow::anyhow!(NO_MICROPHONE)),
            Some(folder) => whisper::listen(&folder, &until, &finished, tell),
            None => microphone().and_then(|from| recognise(from, &until, tell)),
        };
        tell(Heard::Ended(result.err().map(|e| e.to_string())));
    });
    Listening {
        stop,
        finish,
        heard,
        pause,
    }
}

struct Source {
    sound: IUnknown,
    _com: Com,
}

fn microphone() -> Result<Source> {
    let com = Com::new();
    ensure!(
        has_microphone(),
        NO_MICROPHONE
    );
    let sound = make(&SpMMAudioIn).context("I can't use your microphone.")?;
    Ok(Source { sound, _com: com })
}

const fn interest(event: SPEVENTENUM) -> u64 {
    // SAPI wants bits 30 and 33 as a check.
    1 << event.0 | 1 << 30 | 1 << 33
}

fn recognise(from: Source, stop: &AtomicBool, tell: impl Fn(Heard)) -> Result<()> {
    let missing = "Windows has no speech recognition for your language. You can add it in Windows Settings, under Time & language, Speech.";
    let blocked = "Windows doesn't let me use the microphone. Allow it in Windows Settings, under Privacy & security, Microphone.";
    let events =
        interest(SPEI_HYPOTHESIS) | interest(SPEI_RECOGNITION) | interest(SPEI_END_SR_STREAM);
    // SAFETY: every object lives until the end of this function, and `from` keeps COM ready.
    unsafe {
        let ear: ISpRecognizer = make(&SpInprocRecognizer).context(missing)?;
        ear.SetInput(&from.sound, true).context(blocked)?;
        let context = ear.CreateRecoContext().context(missing)?;
        context.SetNotifyWin32Event()?;
        context.SetInterest(events, events)?;
        let grammar = context.CreateGrammar(1).context(missing)?;
        grammar
            .LoadDictation(PCWSTR::null(), SPLO_STATIC)
            .context(missing)?;
        grammar.SetDictationState(SPRS_ACTIVE).context(blocked)?;
        ear.SetRecoState(SPRST_ACTIVE).context(blocked)?;
        while !stop.load(SeqCst) {
            context.WaitForNotifyEvent(100)?;
            loop {
                let (mut event, mut count) = (SPEVENT::default(), 0);
                context.GetEvents(1, &mut event, &mut count)?;
                if count == 0 {
                    break;
                }
                let id = SPEVENTENUM(event._bitfield & 0xFFFF);
                if id == SPEI_END_SR_STREAM {
                    return Ok(());
                }
                if event._bitfield >> 16 != SPET_LPARAM_IS_OBJECT.0 || event.lParam.0 == 0 {
                    continue;
                }
                // SAPI hands the result over to us. It is released when this is dropped.
                let result = IUnknown::from_raw(event.lParam.0 as *mut _);
                let text = words(&result.cast()?)?;
                if text.is_empty() || stop.load(SeqCst) {
                    continue;
                }
                tell(if id == SPEI_RECOGNITION {
                    Heard::Sure(text)
                } else {
                    Heard::Maybe(text)
                });
            }
        }
        let _ = ear.SetRecoState(SPRST_INACTIVE);
    }
    Ok(())
}

fn words(phrase: &ISpPhrase) -> Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: `text` receives a string that we free once, after copying it.
    unsafe {
        phrase.GetText(u32::MAX, u32::MAX, true, &mut text, None)?;
        if text.is_null() {
            return Ok(String::new());
        }
        let copy = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0 as *const _));
        Ok(copy.trim().into())
    }
}

enum Order {
    Say(String),
    Hush,
}

/// Reads text aloud, one piece after the other.
pub struct Speaker {
    orders: Sender<Order>,
    busy: Arc<AtomicBool>,
}

impl Speaker {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (orders, rx) = channel();
        let busy = Arc::new(AtomicBool::new(false));
        let flag = busy.clone();
        std::thread::spawn(move || speak(&rx, &flag, &wake));
        Self { orders, busy }
    }

    pub fn say(&self, text: &str) {
        if text.chars().any(char::is_alphanumeric) {
            self.busy.store(true, SeqCst);
            let _ = self.orders.send(Order::Say(text.into()));
        }
    }

    pub fn hush(&self) {
        let _ = self.orders.send(Order::Hush);
    }

    pub fn busy(&self) -> bool {
        self.busy.load(SeqCst)
    }
}

fn speak(orders: &Receiver<Order>, busy: &AtomicBool, wake: &impl Fn()) {
    // The voice is made when it is needed for the first time.
    let Ok(mut next) = orders.recv() else { return };
    let _com = Com::new();
    let voice = new_voice();
    loop {
        if let Ok(voice) = &voice {
            let (text, how) = match next {
                Order::Say(text) => (HSTRING::from(text), SPF_ASYNC.0 | SPF_IS_NOT_XML.0),
                Order::Hush => (
                    HSTRING::new(),
                    SPF_ASYNC.0 | SPF_IS_NOT_XML.0 | SPF_PURGEBEFORESPEAK.0,
                ),
            };
            // SAFETY: SAPI copies the text before this returns.
            let _ = unsafe { voice.Speak(&text, how as u32, None) };
        }
        next = loop {
            match orders.recv_timeout(Duration::from_millis(100)) {
                Ok(order) => break order,
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    let done = voice.as_ref().map_or(true, |v| {
                        let mut status = SPVOICESTATUS::default();
                        let mut mark = PWSTR::null();
                        // SAFETY: both places are valid, and the bookmark is freed once.
                        unsafe {
                            let asked = v.GetStatus(&mut status, &mut mark);
                            CoTaskMemFree(Some(mark.0 as *const _));
                            asked.is_err() || status.dwRunningState & SPRS_DONE.0 as u32 != 0
                        }
                    });
                    if done && busy.swap(false, SeqCst) {
                        wake();
                    }
                }
            }
        };
    }
}

/// Sali sounds like a woman if Windows has such a voice, best in the user's language.
fn new_voice() -> Result<ISpVoice> {
    let voice: ISpVoice = make(&SpVoice)?;
    let choose = || -> Result<()> {
        // SAFETY: the objects are alive, and `token` is a valid place for one result.
        unsafe {
            let all: ISpObjectTokenCategory = make(&SpObjectTokenCategory)?;
            all.SetId(SPCAT_VOICES, false)?;
            let language = windows::Win32::Globalization::GetUserDefaultLangID();
            let wish = HSTRING::from(format!("Language={language:x}"));
            let found = all.EnumTokens(&HSTRING::from("Gender=Female"), &wish)?;
            let mut token = None;
            found.Next(1, &mut token, None)?;
            voice.SetVoice(&token.context("no such voice")?)?;
        }
        Ok(())
    };
    let _ = choose();
    Ok(voice)
}

/// Takes the finished sentences out of text that is still being written.
pub fn finished(text: &mut String) -> Option<String> {
    let mut end = None;
    let mut before = ' ';
    for (i, c) in text.char_indices() {
        if c == '\n' || c.is_whitespace() && ".!?:。".contains(before) {
            end = Some(i + c.len_utf8());
        }
        before = c;
    }
    let rest = text.split_off(end?);
    Some(std::mem::replace(text, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_in_whole_sentences() {
        let mut text = "You use 3.5 GB. That is".to_string();
        assert_eq!(finished(&mut text).as_deref(), Some("You use 3.5 GB. "));
        assert_eq!(text, "That is");
        assert_eq!(finished(&mut text), None);
        text.push_str(" fine!\nNext");
        assert_eq!(finished(&mut text).as_deref(), Some("That is fine!\n"));
        assert_eq!(text, "Next");
    }

    #[test]
    fn says_when_there_is_no_microphone() {
        if has_microphone() {
            return;
        }
        let ear = listen(|| {});
        let heard = ear.heard.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(heard, Heard::Ended(Some(why)) if why.contains("microphone")));
    }

    /// Sali's voice speaks into a file, and her ears listen to that file.
    #[test]
    #[ignore = "needs English speech recognition in Windows"]
    fn hears_what_she_says() {
        let _com = Com::new();
        let folder = tempfile::tempdir().unwrap();
        let file = HSTRING::from(folder.path().join("said.wav").as_os_str());
        let format = windows::Win32::Media::Audio::WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 1,
            nSamplesPerSec: 16000,
            nAvgBytesPerSec: 32000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SPDFID_WaveFormatEx
        let wave = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
        unsafe {
            let sound: ISpStream = make(&SpStream).unwrap();
            sound
                .BindToFile(&file, SPFM_CREATE_ALWAYS, Some(&wave), Some(&format), 0)
                .unwrap();
            let voice = new_voice().unwrap();
            voice.SetOutput(&sound, true).unwrap();
            let text = HSTRING::from(
                "How much memory is my computer using? <Please> clean my temporary files.",
            );
            voice.Speak(&text, SPF_IS_NOT_XML.0 as u32, None).unwrap();
            sound.Close().unwrap();
            let sound: ISpStream = make(&SpStream).unwrap();
            sound
                .BindToFile(&file, SPFM_OPEN_READONLY, None, None, 0)
                .unwrap();
            let heard = std::cell::RefCell::new(vec![]);
            let from = Source {
                sound: sound.cast().unwrap(),
                _com: Com::new(),
            };
            recognise(from, &AtomicBool::new(false), |h| {
                heard.borrow_mut().push(h)
            })
            .unwrap();
            let heard = heard.into_inner();
            println!("{heard:?}");
            assert!(heard.iter().any(|h| matches!(h, Heard::Maybe(_))));
            let sure: Vec<_> = heard
                .iter()
                .filter_map(|h| match h {
                    Heard::Sure(text) => Some(text.to_lowercase()),
                    _ => None,
                })
                .collect();
            let sure = sure.join(" ");
            assert!(sure.contains("memory is my computer using"), "{sure}");
            assert!(sure.contains("temporary files"), "{sure}");
        }
    }

    #[test]
    #[ignore = "makes a sound"]
    fn stops_speaking_at_once() {
        let s = Speaker::new(|| {});
        s.say(
            "This is a long sentence that would take quite a few seconds to say from start to end.",
        );
        std::thread::sleep(Duration::from_millis(1200));
        assert!(s.busy());
        s.hush();
        std::thread::sleep(Duration::from_millis(800));
        assert!(!s.busy());
    }
}
