//! Small Windows helpers: closing apps politely, screen areas and the single-instance lock.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, WAIT_OBJECT_0, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateRectRgn, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    SetWindowRgn,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32EnumProcesses};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcessId, INFINITE, SetEvent, WaitForSingleObject, GetCurrentThreadId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState, SetWindowSubclass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetForegroundWindow,
    GetSystemMetrics, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, MB_ICONASTERISK, PostMessageW,
    SM_SWAPBUTTON, STYLESTRUCT, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WM_CLOSE, WM_NCACTIVATE, WM_NCPAINT,
    WM_STYLECHANGING, WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME,
    WS_EX_STATICEDGE, WS_EX_WINDOWEDGE, WS_THICKFRAME, WindowFromPoint,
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
            return Ok(format!(
                "{name} is still open. It may be asking to save work."
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(format!("{name} closed."))
}

fn free_memory() -> u64 {
    // SAFETY: dwLength is set as the API requires and the struct is fully initialised.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        GlobalMemoryStatusEx(&mut m);
        m.ullAvailPhys
    }
}

/// Makes background programs give back memory they aren't using right now. Nothing is closed or
/// lost: Windows loads a part again when it is needed. Returns how many bytes became free.
pub fn boost_memory() -> u64 {
    let before = free_memory();
    let mut front = 0;
    // SAFETY: only asks which program you are using.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut front) };
    let front = process_name(front);
    let mut pids = vec![0u32; 8192];
    let mut used = 0;
    // SAFETY: the size given is the real size of the list, in bytes.
    unsafe { K32EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut used) };
    pids.truncate(used as usize / 4);
    for pid in pids {
        // Leave the program you are using alone, so that it stays fast.
        if pid == 0 || pid == std::process::id() || (front.is_some() && process_name(pid) == front) {
            continue;
        }
        // SAFETY: the handle is checked and closed. Windows refuses programs of other users.
        unsafe {
            let handle = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                0,
                pid,
            );
            if !handle.is_null() {
                K32EmptyWorkingSet(handle);
                CloseHandle(handle);
            }
        }
    }
    std::thread::sleep(Duration::from_millis(1500));
    free_memory().saturating_sub(before)
}

/// How full the battery is in percent, and whether it is charging. None without a battery.
pub fn battery() -> Option<(u8, bool)> {
    // SAFETY: fills a struct that is a valid place for the result.
    unsafe {
        let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
        let known = GetSystemPowerStatus(&mut s) != 0 && s.BatteryLifePercent <= 100;
        // Bit 128 says that there is no battery.
        (known && s.BatteryFlag & 128 == 0).then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
    }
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

#[cfg(test)]
thread_local! {
    /// What a test says about the mouse: where it is, and whether the main button is down.
    pub static PRETEND: std::cell::Cell<Option<((i32, i32), bool)>> = const { std::cell::Cell::new(None) };
}

/// Mouse position on the whole desktop, in pixels.
pub fn cursor() -> Option<(i32, i32)> {
    #[cfg(test)]
    if let Some((at, _)) = PRETEND.get() {
        return Some(at);
    }
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` is a valid place for the result.
    (unsafe { GetCursorPos(&mut at) } != 0).then_some((at.x, at.y))
}

/// Whether the main mouse button was pressed since the last time anybody asked.
pub fn primary_mouse_pressed() -> bool {
    // SAFETY: both calls only read the state of the mouse.
    unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let button = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(button as i32) as u16 & 1 != 0
    }
}

/// Whether one of Sali's own windows is at this place.
pub fn is_ours(x: i32, y: i32) -> bool {
    let mut process = 0;
    // SAFETY: only asks which window is there and who owns it. A missing window gives 0.
    unsafe {
        GetWindowThreadProcessId(WindowFromPoint(POINT { x, y }), &mut process);
        process == GetCurrentProcessId()
    }
}

/// Leaves Sali's own windows out of pictures of the screen, or puts them back in.
pub fn hide_from_pictures(hide: bool) {
    unsafe extern "system" fn each(window: HWND, hide: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: Windows gave this window. Only Sali's own are changed.
        unsafe {
            GetWindowThreadProcessId(window, &mut process);
            if process == GetCurrentProcessId() {
                let how = if hide != 0 { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
                SetWindowDisplayAffinity(window, how);
            }
        }
        1
    }
    // SAFETY: `each` keeps nothing.
    unsafe { EnumWindows(Some(each), hide as LPARAM) };
}

/// True while the primary mouse button is physically held down anywhere on the desktop.
pub fn primary_mouse_down() -> bool {
    #[cfg(test)]
    if let Some((_, down)) = PRETEND.get() {
        return down;
    }
    // SAFETY: Both Win32 queries read global input state without side effects.
    unsafe {
        let vk = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0
    }
}

const FRAME: u32 = WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME;
const EDGES: u32 = WS_EX_DLGMODALFRAME | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE;

/// Sits in front of a window's own message handling and keeps Windows from framing it. The
/// window library puts the frame styles back whenever it changes a window, for example when
/// clicks start to pass through, so removing them once is not enough.
unsafe extern "system" fn frameless(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // Undocumented messages that draw an old-style title bar and frame.
    const DRAW_CAPTION: u32 = 0xAE;
    const DRAW_FRAME: u32 = 0xAF;
    // SAFETY: for WM_STYLECHANGING, Windows passes a STYLESTRUCT that we may change. Everything
    // else goes on to the window's own handler.
    unsafe {
        match message {
            WM_STYLECHANGING => {
                let result = DefSubclassProc(window, message, w, l);
                let unwanted = if w as i32 == GWL_STYLE { FRAME } else { EDGES };
                (*(l as *mut STYLESTRUCT)).styleNew &= !unwanted;
                result
            }
            WM_NCPAINT | DRAW_CAPTION | DRAW_FRAME => 0,
            // -1 means: note the change of focus, but don't redraw the frame.
            WM_NCACTIVATE => DefSubclassProc(window, message, w, -1),
            _ => DefSubclassProc(window, message, w, l),
        }
    }
}

/// False while the screen is locked, or something fills it such as a game or a presentation.
pub fn can_interrupt() -> bool {
    let mut state = 0;
    // SAFETY: `state` is a valid place for the result.
    let failed = unsafe { SHQueryUserNotificationState(&mut state) } != 0;
    let busy = [
        QUNS_NOT_PRESENT,
        QUNS_BUSY,
        QUNS_RUNNING_D3D_FULL_SCREEN,
        QUNS_PRESENTATION_MODE,
    ];
    failed || !busy.contains(&state)
}

/// The sound Windows uses for information.
pub fn chime() {
    // SAFETY: plays a sound in the background; nothing is passed but a number.
    unsafe { MessageBeep(MB_ICONASTERISK) };
}

/// Windows draws a thin frame and shadow around every window, even see-through ones. Turn that
/// off for Sali's windows, and keep it off.
pub fn remove_outlines() {
    unsafe extern "system" fn plain(window: HWND, _: LPARAM) -> i32 {
        let (none, square) = (DWMWA_COLOR_NONE, DWMWCP_DONOTROUND);
        // SAFETY: only touches windows of the calling thread, which owns them.
        unsafe {
            // Hidden helper windows of the libraries have no title. Leave them alone.
            if GetWindowTextLengthW(window) == 0 {
                return 1;
            }
            SetWindowSubclass(window, Some(frameless), 1, 0);
            let style = GetWindowLongPtrW(window, GWL_STYLE);
            let edges = GetWindowLongPtrW(window, GWL_EXSTYLE);
            if style & FRAME as isize != 0 || edges & EDGES as isize != 0 {
                SetWindowLongPtrW(window, GWL_STYLE, style & !(FRAME as isize));
                SetWindowLongPtrW(window, GWL_EXSTYLE, edges & !(EDGES as isize));
                let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                let flags = keep | SWP_FRAMECHANGED;
                SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0, flags);
            }
            // Windows 10 doesn't know these two and ignores them.
            for (name, value) in [
                (DWMWA_BORDER_COLOR, &raw const none as *const _),
                (
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &raw const square as *const _,
                ),
            ] {
                DwmSetWindowAttribute(window, name as u32, value, 4);
            }
            // Cut off the outermost pixels, where a line could still show. Windows owns the
            // region after this call.
            let mut r = std::mem::zeroed();
            if GetWindowRect(window, &mut r) != 0 {
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                if w > 4 && h > 4 {
                    SetWindowRgn(window, CreateRectRgn(1, 1, w - 1, h - 1), 1);
                }
            }
        }
        1
    }
    // SAFETY: walks only the windows of this thread, synchronously.
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(plain), 0) };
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

/// Both copies of Sali find the same signal by this name.
const STARTED_AGAIN: &str = "Local\\ProjectSaliStartedAgain";

fn signal(name: &str) -> HANDLE {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: `name` is null-terminated. The signal turns itself off after each wait.
    unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) }
}

/// Runs `then` each time somebody starts Sali while this copy is running.
pub fn when_started_again(then: impl Fn() + Send + 'static) {
    wait_for(STARTED_AGAIN, then);
}

fn wait_for(name: &str, then: impl Fn() + Send + 'static) {
    // A number, because a handle may be used on any thread but Rust can't know that.
    let signal = signal(name) as usize;
    std::thread::spawn(move || {
        // SAFETY: the handle stays open until the program ends.
        while signal != 0
            && unsafe { WaitForSingleObject(signal as HANDLE, INFINITE) } == WAIT_OBJECT_0
        {
            then();
        }
    });
}

/// Asks the copy that is already running to show itself.
pub fn call_first_instance() {
    call(STARTED_AGAIN);
}

fn call(name: &str) {
    let signal = signal(name);
    if !signal.is_null() {
        // SAFETY: the handle was checked, and is closed once.
        unsafe {
            SetEvent(signal);
            CloseHandle(signal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "makes the programs on this PC give back memory"]
    fn live_boost_frees_memory() {
        println!("freed {} MB", boost_memory() / 1_000_000);
    }

    #[test]
    fn a_second_start_reaches_the_first() {
        let name = format!("Local\\SaliTest{}", std::process::id());
        let (tx, rx) = std::sync::mpsc::channel();
        wait_for(&name, move || {
            let _ = tx.send(());
        });
        for _ in 0..2 {
            call(&name);
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }
    }

    #[test]
    fn windows_itself_cannot_be_closed() {
        assert!(!closable_apps().contains("explorer.exe"));
        assert!(close_app("explorer.exe").is_err());
        assert!(close_app("no-such-app.exe").is_err());
    }

    /// The window library sets these styles again on its own; they must not stick.
    #[test]
    fn a_frame_cannot_come_back() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_OVERLAPPEDWINDOW,
        };
        let text = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (class, title) = (text("STATIC"), text("Sali test"));
        let none = std::ptr::null_mut();
        // SAFETY: a hidden window of this thread, destroyed at the end.
        unsafe {
            let window = CreateWindowExW(
                WS_EX_WINDOWEDGE,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                200,
                100,
                none,
                none,
                none,
                std::ptr::null(),
            );
            assert!(!window.is_null());
            let framed = || {
                GetWindowLongPtrW(window, GWL_STYLE) & FRAME as isize != 0
                    || GetWindowLongPtrW(window, GWL_EXSTYLE) & EDGES as isize != 0
            };
            assert!(framed());
            remove_outlines();
            assert!(!framed());
            SetWindowLongPtrW(window, GWL_STYLE, WS_OVERLAPPEDWINDOW as isize);
            SetWindowLongPtrW(window, GWL_EXSTYLE, WS_EX_CLIENTEDGE as isize);
            assert!(!framed());
            DestroyWindow(window);
        }
    }

    #[test]
    fn finds_the_screen() {
        let [l, t, r, b] = work_area(10, 10).unwrap();
        assert!(r > l && b > t);
    }
}
