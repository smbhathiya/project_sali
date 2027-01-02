//! Things Sali does for you on this PC: sound, light, opening apps, locking and turning off, and
//! a picture of the screen. Who may ask for what is decided in `tools.rs`.

use crate::voice::{Com, make};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Power::SetSuspendState;
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_KEYUP, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, keybd_event,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How long you have to change your mind about turning off.
const GRACE: &str = "30";

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Opens a file, a folder, or a place of Windows, as if you had double-clicked it.
pub fn open(what: &str) -> Result<()> {
    open_with(what, "")
}

/// The same, for a program with arguments. Windows asks if it needs an administrator.
pub fn open_with(what: &str, args: &str) -> Result<()> {
    let (verb, what, args) = (wide("open"), wide(what), wide(args));
    let none = std::ptr::null();
    // SAFETY: all texts end with zero and live until the call is over.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            what.as_ptr(),
            args.as_ptr(),
            none,
            SW_SHOWNORMAL,
        )
    };
    ensure!(result as isize > 32, "Windows can't open it");
    Ok(())
}

/// A program of Windows itself, never one that only has the same name.
fn windows_program(name: &str) -> Command {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut command = Command::new(Path::new(&windows).join("System32").join(name));
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// What a PowerShell script writes. Only for scripts without anything from outside in them.
pub fn powershell(script: &str) -> Result<String> {
    let out = windows_program(r"WindowsPowerShell\v1.0\powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"
        ))
        .env_remove("PSModulePath")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .context("Windows didn't answer")?;
    ensure!(out.status.success(), "This PC can't do that");
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}

/// Sets the volume, or only reads it. Gives it in percent, and whether the sound is off.
pub fn volume(to: Option<u8>, mute: Option<bool>) -> Result<(u8, bool)> {
    let _com = Com::new();
    // SAFETY: COM is ready, and the objects are released before it ends.
    unsafe {
        let all: IMMDeviceEnumerator = make(&MMDeviceEnumerator)?;
        let speakers = all
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .context("This PC has no speakers")?;
        let volume: IAudioEndpointVolume = speakers.Activate(CLSCTX_ALL, None)?;
        if let Some(to) = to {
            let to = f32::from(to.min(100)) / 100.0;
            volume.SetMasterVolumeLevelScalar(to, std::ptr::null())?;
            volume.SetMute(false, std::ptr::null())?;
        }
        if let Some(mute) = mute {
            volume.SetMute(mute, std::ptr::null())?;
        }
        let now = volume.GetMasterVolumeLevelScalar()?;
        Ok(((now * 100.0).round() as u8, volume.GetMute()?.as_bool()))
    }
}

/// Works for the built-in screen of a laptop.
pub fn brightness(to: u8) -> Result<()> {
    let to = to.clamp(5, 100);
    powershell(&format!(
        "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods; \
         $m | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=[uint32]1; Brightness=[byte]{to}}} | Out-Null"
    ))
    .context("The brightness of this screen can only be changed on the screen itself")?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Media {
    PlayPause,
    Next,
    Previous,
}

pub fn media(key: Media) {
    let key = match key {
        Media::PlayPause => VK_MEDIA_PLAY_PAUSE,
        Media::Next => VK_MEDIA_NEXT_TRACK,
        Media::Previous => VK_MEDIA_PREV_TRACK,
    };
    // SAFETY: presses and releases one key.
    unsafe {
        keybd_event(key as u8, 0, 0, 0);
        keybd_event(key as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

pub fn lock() -> Result<()> {
    // SAFETY: takes nothing.
    ensure!(unsafe { LockWorkStation() } != 0, "Windows can't lock now");
    Ok(())
}

pub fn sleep() {
    std::thread::spawn(|| {
        // Time for the answer to appear.
        std::thread::sleep(std::time::Duration::from_secs(3));
        // SAFETY: only plain values.
        unsafe { SetSuspendState(false, false, false) };
    });
}

/// Windows shows a message, closes the apps, and turns off or restarts.
pub fn turn_off(restart: bool) -> Result<()> {
    let how = if restart { "/r" } else { "/s" };
    let done = windows_program("shutdown.exe")
        .args([how, "/t", GRACE])
        .status()?;
    ensure!(done.success(), "Windows can't do that now");
    Ok(())
}

pub fn stay_on() -> Result<()> {
    let done = windows_program("shutdown.exe").arg("/a").status()?;
    ensure!(done.success(), "Windows wasn't turning off");
    Ok(())
}

#[derive(Deserialize, Debug)]
struct StartApp {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "AppID")]
    id: String,
}

fn simple(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// The app that is meant: the same name, or else the shortest that begins with or has it.
fn best<'a>(apps: &'a [StartApp], wanted: &str) -> Option<&'a StartApp> {
    let wanted = simple(wanted);
    if wanted.is_empty() {
        return None;
    }
    let rank = |app: &&StartApp| {
        let name = simple(&app.name);
        let how = [
            name == wanted,
            name.starts_with(&wanted),
            name.contains(&wanted),
        ];
        let uninstalls = name.contains("uninstall");
        let how = how.iter().position(|&fits| fits).filter(|_| !uninstalls)?;
        Some((how, name.len()))
    };
    let fitting = apps.iter().filter(|a| rank(a).is_some());
    fitting.min_by_key(|a| rank(a))
}

/// Opens an app from the Start menu, and gives its full name.
pub fn open_app(wanted: &str) -> Result<String> {
    let list = powershell("ConvertTo-Json -Compress @(Get-StartApps)")?;
    let apps: Vec<StartApp> = serde_json::from_str(&list).context("Windows lists no apps")?;
    let Some(app) = best(&apps, wanted) else {
        bail!("There is no app called {wanted} in the Start menu");
    };
    open(&format!(r"shell:AppsFolder\{}", app.id))?;
    Ok(app.name.clone())
}

/// A picture of the screen where the mouse is, without Sali herself, as RGB.
pub fn screenshot() -> Result<image::RgbImage> {
    crate::windows::hide_from_pictures(true);
    // Time for Windows to draw the screen without her.
    std::thread::sleep(std::time::Duration::from_millis(150));
    let picture = grab();
    crate::windows::hide_from_pictures(false);
    picture
}

fn grab() -> Result<image::RgbImage> {
    let (x, y) = crate::windows::cursor().unwrap_or((0, 0));
    // SAFETY: every object is made here, used here, and released once. The buffer has the size
    // that the header names.
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        ensure!(GetMonitorInfoW(monitor, &mut info) != 0, "No screen found");
        let r = info.rcMonitor;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let picture = CreateCompatibleBitmap(screen, w, h);
        let before = SelectObject(memory, picture);
        let copied = BitBlt(memory, 0, 0, w, h, screen, r.left, r.top, SRCCOPY);
        SelectObject(memory, before);
        let mut header: BITMAPINFO = std::mem::zeroed();
        header.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        header.bmiHeader.biWidth = w;
        // Negative: the first row is the top one.
        header.bmiHeader.biHeight = -h;
        header.bmiHeader.biPlanes = 1;
        header.bmiHeader.biBitCount = 32;
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        let rows = GetDIBits(
            memory,
            picture,
            0,
            h as u32,
            pixels.as_mut_ptr().cast(),
            &mut header,
            DIB_RGB_COLORS,
        );
        DeleteObject(picture);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        ensure!(copied != 0 && rows == h, "Windows doesn't show the screen");
        let rgb = pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]);
        image::RgbImage::from_raw(w as u32, h as u32, rgb.collect()).context("No picture")
    }
}

/// The screen as a small JPEG file, for Claude.
pub fn screen_for_claude() -> Result<Vec<u8>> {
    const WIDEST: u32 = 1568;
    let mut picture = screenshot()?;
    let longest = picture.width().max(picture.height());
    if longest > WIDEST {
        let size = |n: u32| (n * WIDEST / longest).max(1);
        let (w, h) = (size(picture.width()), size(picture.height()));
        picture = image::imageops::resize(&picture, w, h, image::imageops::Triangle);
    }
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&picture)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_app_that_is_meant() {
        let app = |name: &str| StartApp {
            name: name.into(),
            id: name.into(),
        };
        let apps = [
            "Uninstall Spotify",
            "Google Chrome",
            "Spotify",
            "Paint 3D",
            "Paint",
            "Word Pad",
        ];
        let apps = apps.map(app);
        let found = |wanted| best(&apps, wanted).map(|a| a.name.as_str());
        assert_eq!(found("chrome"), Some("Google Chrome"));
        assert_eq!(found("Spotify"), Some("Spotify"));
        assert_eq!(found("paint"), Some("Paint"));
        assert_eq!(found("wordpad"), Some("Word Pad"));
        assert_eq!(found("nothing"), None);
        assert_eq!(found("…"), None);
    }

    /// Reads only. Nothing on the PC changes.
    #[test]
    #[ignore = "looks at the real PC"]
    fn live_reads_the_pc() {
        println!("volume {:?}", volume(None, None));
        let list = powershell("ConvertTo-Json -Compress @(Get-StartApps)").unwrap();
        let apps: Vec<StartApp> = serde_json::from_str(&list).unwrap();
        println!("{} apps, chrome: {:?}", apps.len(), best(&apps, "chrome"));
        let picture = screen_for_claude().unwrap();
        println!("screen {} KB", picture.len() / 1024);
        assert!(picture.len() > 1000);
    }
}
