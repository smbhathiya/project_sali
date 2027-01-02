//! Remembers the text you copied, in memory only, while you have this turned on. Password
//! managers mark what they copy, and Sali never looks at that.

use crate::control::wide;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};

const TEXT: u32 = 13;
const MOST: usize = 30;
/// A longer text isn't remembered, in letters.
const LONGEST: usize = 100_000;

struct Open;

impl Open {
    fn now() -> Option<Self> {
        for _ in 0..5 {
            // SAFETY: no window is needed. Dropping this closes it again.
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Some(Self);
            }
            // Another app has it for a moment.
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }

    /// The raw data of one format.
    fn data(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open, so the data stays while it is copied.
        unsafe {
            let handle = GetClipboardData(format);
            if handle.is_null() {
                return None;
            }
            let at = GlobalLock(handle).cast::<u8>();
            if at.is_null() {
                return None;
            }
            let copy = std::slice::from_raw_parts(at, GlobalSize(handle)).to_vec();
            GlobalUnlock(handle);
            Some(copy)
        }
    }

    /// Did the app that copied it ask others to forget it?
    fn is_private(&self) -> bool {
        // SAFETY: the names end with zero.
        let named = |name: &str| unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) };
        // SAFETY: only asks.
        let has = |name| unsafe { IsClipboardFormatAvailable(named(name)) != 0 };
        let forbids = |name| {
            let data = has(name).then(|| self.data(named(name)));
            data.is_some_and(|d| d.is_none_or(|d| d.iter().take(4).all(|b| *b == 0)))
        };
        has("ExcludeClipboardContentFromMonitorProcessing")
            || has("Clipboard Viewer Ignore")
            || forbids("CanIncludeInClipboardHistory")
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: this thread opened it.
        unsafe { CloseClipboard() };
    }
}

fn from_wide(data: &[u8]) -> String {
    let units: Vec<u16> = data
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .take_while(|c| *c != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// The text that is copied now. None if there is none, or if it is marked as private.
pub fn text() -> Option<String> {
    let open = Open::now()?;
    if open.is_private() {
        return None;
    }
    Some(from_wide(&open.data(TEXT)?)).filter(|t| !t.trim().is_empty())
}

/// Copies a text. egui can do this only while its window has the keyboard.
pub fn copy(text: &str) -> bool {
    let Some(_open) = Open::now() else {
        return false;
    };
    let units = wide(text);
    // SAFETY: the block has room for all units. Windows owns it once it took it.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        if block.is_null() {
            return false;
        }
        let at = GlobalLock(block).cast::<u16>();
        if at.is_null() {
            GlobalFree(block);
            return false;
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), at, units.len());
        GlobalUnlock(block);
        EmptyClipboard();
        let done = !SetClipboardData(TEXT, block).is_null();
        if !done {
            GlobalFree(block);
        }
        done
    }
}

#[derive(Default)]
pub struct History {
    list: Arc<Mutex<VecDeque<String>>>,
    /// Ends the thread that watches.
    stop: Option<Arc<AtomicBool>>,
}

fn remember(list: &mut VecDeque<String>, text: String) {
    if text.chars().count() > LONGEST {
        return;
    }
    list.retain(|t| *t != text);
    list.push_front(text);
    list.truncate(MOST);
}

impl History {
    /// Turning it off forgets everything.
    pub fn set(&mut self, on: bool) {
        if on == self.stop.is_some() {
            return;
        }
        if let Some(stop) = self.stop.take() {
            stop.store(true, SeqCst);
            self.list.lock().unwrap().clear();
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        let list = self.list.clone();
        std::thread::spawn(move || {
            // SAFETY: only reads a number that changes with every copy.
            let number = || unsafe { GetClipboardSequenceNumber() };
            let mut last = number();
            while !stop.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(500));
                let now = number();
                if now == last {
                    continue;
                }
                last = now;
                if let Some(text) = text() {
                    let mut list = list.lock().unwrap();
                    if !stop.load(SeqCst) {
                        remember(&mut list, text);
                    }
                }
            }
        });
    }

    pub fn list(&self) -> Vec<String> {
        self.list.lock().unwrap().iter().cloned().collect()
    }

    pub fn forget(&self, text: &str) {
        self.list.lock().unwrap().retain(|t| t != text);
    }

    pub fn clear(&self) {
        self.list.lock().unwrap().clear();
    }
}

impl Drop for History {
    fn drop(&mut self) {
        self.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_once() {
        let mut list = VecDeque::new();
        for i in 0..40 {
            remember(&mut list, i.to_string());
        }
        remember(&mut list, "20".into());
        remember(&mut list, "x".repeat(LONGEST + 1));
        assert_eq!((list.len(), list[0].as_str(), list[1].as_str()), (MOST, "20", "39"));
        assert_eq!(list.iter().filter(|t| *t == "20").count(), 1);
    }

    #[test]
    fn reads_wide_text() {
        let bytes: Vec<u8> = wide("ආයුබෝවන්").iter().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(from_wide(&bytes), "ආයුබෝවන්");
    }
}
