//! Small Windows helpers: closing apps politely, screen areas and the single-instance lock.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, POINT,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindow,
    IsWindowVisible, PostMessageW, WM_CLOSE,
};

/// Parts of Windows itself, and Sali. Closing these would break the desktop.
const PROTECTED: [&str; 9] = [
    "sali.exe",
    "explorer.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "taskmgr.exe",
    "lockapp.exe",
];

fn process_name(pid: u32) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: the handle is checked and closed, and `len` is the buffer's real length.
    let ok = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        ok
    };
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buffer[..len as usize]);
    path.rsplit('\\').next().map(str::to_lowercase)
}

unsafe extern "system" fn collect(window: HWND, out: LPARAM) -> i32 {
    // SAFETY: `out` is the Vec passed by `app_windows`, which outlives the enumeration.
    unsafe {
        if IsWindowVisible(window) != 0
            && GetWindow(window, GW_OWNER).is_null()
            && GetWindowTextLengthW(window) > 0
        {
            (*(out as *mut Vec<HWND>)).push(window);
        }
    }
    1
}

/// Main windows of ordinary apps, with the lowercase program name of each.
fn app_windows() -> Vec<(HWND, String)> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: EnumWindows is synchronous, so the pointer stays valid throughout.
    unsafe { EnumWindows(Some(collect), &mut windows as *mut _ as LPARAM) };
    windows
        .into_iter()
        .filter_map(|w| {
            let mut pid = 0;
            // SAFETY: a stale window handle only makes this return 0.
            unsafe { GetWindowThreadProcessId(w, &mut pid) };
            Some((w, process_name(pid)?))
        })
        .filter(|(_, name)| !PROTECTED.contains(&name.as_str()))
        .collect()
}

/// Lowercase names of programs that `close_app` can close.
pub fn closable_apps() -> BTreeSet<String> {
    app_windows().into_iter().map(|(_, name)| name).collect()
}

/// Ask an app to close, as if its X button was clicked, so it can still offer to save work.
pub fn close_app(name: &str) -> Result<String, String> {
    let wanted = name.to_lowercase();
    let windows: Vec<HWND> = app_windows()
        .into_iter()
        .filter(|(_, n)| *n == wanted)
        .map(|(w, _)| w)
        .collect();
    if windows.is_empty() {
        return Err(format!("{name} has no open window that Sali can close."));
    }
    for &w in &windows {
        // SAFETY: posting to a window that has just gone away fails harmlessly.
        unsafe { PostMessageW(w, WM_CLOSE, 0, 0) };
    }
    let end = Instant::now() + Duration::from_secs(5);
    // SAFETY: IsWindow accepts any handle value.
    while windows.iter().any(|&w| unsafe { IsWindow(w) } != 0) {
        if Instant::now() > end {
            return Ok(format!("{name} is still open. It may be asking to save work."));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(format!("{name} closed."))
}

/// Usable screen area (without the taskbar) around a point: left, top, right, bottom pixels.
pub fn work_area(x: i32, y: i32) -> Option<[i32; 4]> {
    // SAFETY: cbSize is set as the API requires and the struct is fully initialised.
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let r = (GetMonitorInfoW(monitor, &mut info) != 0).then_some(info.rcWork)?;
        Some([r.left, r.top, r.right, r.bottom])
    }
}

/// True for the first running copy. The lock is held until the process ends.
pub fn is_first_instance() -> bool {
    let name: Vec<u16> = "Local\\ProjectSali\0".encode_utf16().collect();
    // SAFETY: `name` is null-terminated; the handle is deliberately kept open.
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        handle.is_null() || GetLastError() != ERROR_ALREADY_EXISTS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_itself_cannot_be_closed() {
        assert!(!closable_apps().contains("explorer.exe"));
        assert!(close_app("explorer.exe").is_err());
        assert!(close_app("no-such-app.exe").is_err());
    }

    #[test]
    fn finds_the_screen() {
        let [l, t, r, b] = work_area(10, 10).unwrap();
        assert!(r > l && b > t);
    }
}
