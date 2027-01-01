//! Files and folders the Windows way: choosing, showing, free space and the Downloads folder.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
    OFN_NOCHANGEDIR, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Opens Windows' file chooser and passes on what was chosen, if anything. Call it on the
/// window thread: the chooser stays in front of the active window, without freezing it.
pub fn pick(pictures: bool, then: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
    // SAFETY: only asks which window is active. A window handle may be used on any thread.
    let owner = unsafe { GetActiveWindow() } as isize;
    std::thread::spawn(move || {
        let chosen = choose(owner, pictures);
        if !chosen.is_empty() {
            then(chosen);
        }
    });
}

fn choose(owner: isize, pictures: bool) -> Vec<PathBuf> {
    let (filter, title, more) = if pictures {
        ("Pictures\0*.jpg;*.jpeg;*.png\0\0", "Choose a picture", 0)
    } else {
        (
            "All files\0*.*\0\0",
            "Choose files to send",
            OFN_ALLOWMULTISELECT,
        )
    };
    let (filter, title) = (wide(filter), wide(title));
    let mut names = vec![0u16; 32 * 1024];
    // SAFETY: every pointer is to a buffer that outlives the call, with its real length.
    let ok = unsafe {
        let mut ask: OPENFILENAMEW = std::mem::zeroed();
        ask.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ask.hwndOwner = owner as _;
        ask.lpstrFilter = filter.as_ptr();
        ask.lpstrTitle = title.as_ptr();
        ask.lpstrFile = names.as_mut_ptr();
        ask.nMaxFile = names.len() as u32;
        ask.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | more;
        GetOpenFileNameW(&mut ask)
    };
    if ok == 0 { vec![] } else { chosen(&names) }
}

/// One full path, or a folder followed by the names of several files in it.
fn chosen(names: &[u16]) -> Vec<PathBuf> {
    let mut parts = names
        .split(|c| *c == 0)
        .take_while(|part| !part.is_empty())
        .map(|part| PathBuf::from(OsString::from_wide(part)));
    let Some(first) = parts.next() else {
        return vec![];
    };
    let files: Vec<_> = parts.map(|name| first.join(name)).collect();
    if files.is_empty() { vec![first] } else { files }
}

pub fn downloads() -> Option<PathBuf> {
    let mut text = std::ptr::null_mut();
    // SAFETY: on success Windows gives a null-terminated string, which we copy and then free.
    unsafe {
        let none = std::ptr::null_mut();
        let failed = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, none, &mut text) != 0;
        let path = (!failed).then(|| {
            let length = (0..).take_while(|&i| *text.add(i) != 0).count();
            let text = std::slice::from_raw_parts(text, length);
            PathBuf::from(OsString::from_wide(text))
        });
        CoTaskMemFree(text.cast());
        path
    }
}

/// Bytes this user can still write to the drive of `folder`.
pub fn free_space(folder: &Path) -> Option<u64> {
    let folder = wide(folder);
    let (mut free, none) = (0, std::ptr::null_mut());
    // SAFETY: `folder` is null-terminated and `free` is a valid place for the result.
    (unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, none, none) } != 0).then_some(free)
}

/// Opens the file's folder with the file selected. It doesn't open the file itself.
pub fn show_in_folder(file: &Path) {
    let mut select = OsString::from("/select,\"");
    select.push(file);
    select.push("\"");
    let _ = std::process::Command::new("explorer.exe")
        .raw_arg(select)
        .spawn();
}

/// Tells Windows that a file came from another PC, so it warns before running it.
pub fn mark_as_received(file: &Path) {
    let mut mark = file.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_one_or_many_chosen_files() {
        let read = |text: &str| chosen(&text.encode_utf16().collect::<Vec<_>>());
        assert_eq!(read("C:\\a b.txt\0\0"), [PathBuf::from("C:\\a b.txt")]);
        assert_eq!(
            read("C:\\My\0one.txt\0two.txt\0\0junk"),
            [PathBuf::from("C:\\My\\one.txt"), "C:\\My\\two.txt".into()]
        );
        assert!(read("\0\0").is_empty());
    }

    #[test]
    fn finds_downloads_and_its_free_space() {
        let folder = downloads().unwrap();
        assert!(folder.is_absolute());
        assert!(free_space(Path::new("C:\\")).unwrap() > 0);
    }
}
