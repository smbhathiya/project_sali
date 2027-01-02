//! Looking after the PC: apps that start with Windows, files that fill the disk, and apps you
//! no longer need.

use crate::control;
use crate::registry::{Key, Root};
use anyhow::{Context, Result, ensure};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHFILEOPSTRUCTW, SHFileOperationW,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Sali's own name among the apps that start with Windows.
const ME: &str = "Sali";
/// Here Windows and its Task Manager remember what you turned off.
const CHOSEN: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Clone, Debug, PartialEq)]
pub struct Startup {
    pub name: String,
    /// The file that starts, such as "chrome.exe".
    pub program: String,
    pub on: bool,
    /// For all users. Changing it needs an administrator, so Sali only shows it.
    pub everyone: bool,
    /// The part of `CHOSEN` where it is remembered.
    list: &'static str,
    value: String,
}

/// Some apps add a long number to their name, which tells you nothing.
fn readable(name: &str) -> String {
    let number = |end: &str| end.len() >= 16 && end.chars().all(|c| c.is_ascii_hexdigit());
    match name.rsplit_once('_') {
        Some((start, end)) if !start.is_empty() && number(end) => start.into(),
        _ => name.into(),
    }
}

fn program(command: &str) -> String {
    let path = split(command).map_or_else(|| command.into(), |(program, _)| program);
    path.rsplit('\\').next().unwrap_or_default().into()
}

/// Even numbers mean on. Without an entry, it is on.
fn is_on(entry: Option<&[u8]>) -> bool {
    entry.and_then(|e| e.first()).is_none_or(|b| b % 2 == 0)
}

fn entry(on: bool) -> [u8; 12] {
    let mut entry = [0; 12];
    entry[0] = if on { 2 } else { 3 };
    entry
}

/// Does Sali herself start with Windows?
pub fn starts_with_windows() -> bool {
    starts(RUN, CHOSEN)
}

fn starts(run: &str, chosen: &str) -> bool {
    let there = Key::open(Root::User, run, false).is_some_and(|k| k.text(ME).is_some());
    let chosen = Key::open(Root::User, &format!(r"{chosen}\Run"), false);
    there && is_on(chosen.and_then(|c| c.bytes(ME)).as_deref())
}

pub fn start_with_windows(on: bool) -> Result<()> {
    set_start(RUN, CHOSEN, &std::env::current_exe()?, on)
}

fn set_start(run: &str, chosen: &str, program: &Path, on: bool) -> Result<()> {
    let refused = "Windows doesn't let me change this";
    let key = Key::create(run).context(refused)?;
    if on {
        ensure!(key.set_text(ME, &format!("\"{}\"", program.display())), refused);
        // It may have been turned off in the Task Manager before.
        if let Some(chosen) = Key::open(Root::User, &format!(r"{chosen}\Run"), true) {
            chosen.delete(ME);
        }
    } else if key.text(ME).is_some() {
        ensure!(key.delete(ME), refused);
    }
    Ok(())
}

/// Is this the Sali that Setup installed, and not one that is being built or tried?
pub fn is_installed() -> bool {
    let place = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(r"Programs\Sali"));
    let program = std::env::current_exe().ok();
    place.is_some_and(|place| program.is_some_and(|p| p.parent() == Some(&place)))
}

pub fn startup_apps() -> Vec<Startup> {
    let mut found = vec![];
    for (root, path, list) in [
        (Root::User, RUN, "Run"),
        (Root::Machine, RUN, "Run"),
        (
            Root::Machine,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            "Run32",
        ),
    ] {
        let Some(key) = Key::open(root, path, false) else {
            continue;
        };
        let chosen = Key::open(root, &format!(r"{CHOSEN}\{list}"), false);
        for value in key.names().into_iter().filter(|n| !n.is_empty()) {
            let entry = chosen.as_ref().and_then(|c| c.bytes(&value));
            found.push(Startup {
                name: readable(&value),
                program: key.text(&value).map(|c| program(&c)).unwrap_or_default(),
                on: is_on(entry.as_deref()),
                everyone: root == Root::Machine,
                list,
                value,
            });
        }
    }
    let folders = [
        (
            Root::User,
            "APPDATA",
            r"Microsoft\Windows\Start Menu\Programs\Startup",
        ),
        (
            Root::Machine,
            "PROGRAMDATA",
            r"Microsoft\Windows\Start Menu\Programs\Startup",
        ),
    ];
    for (root, base, path) in folders {
        let Some(base) = std::env::var_os(base) else {
            continue;
        };
        let chosen = Key::open(root, &format!(r"{CHOSEN}\StartupFolder"), false);
        let files = std::fs::read_dir(PathBuf::from(base).join(path));
        for file in files.into_iter().flatten().flatten() {
            let value = file.file_name().to_string_lossy().to_string();
            if value.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let entry = chosen.as_ref().and_then(|c| c.bytes(&value));
            found.push(Startup {
                name: value.trim_end_matches(".lnk").into(),
                program: "In the startup folder".into(),
                on: is_on(entry.as_deref()),
                everyone: root == Root::Machine,
                list: "StartupFolder",
                value,
            });
        }
    }
    found.sort_by_key(|s| (s.everyone, s.name.to_lowercase()));
    found
}

/// Turns it on or off the way the Task Manager does. Nothing is removed.
pub fn set_startup(app: &Startup, on: bool) -> Result<()> {
    ensure!(!app.everyone, "Only an administrator can change this");
    let key = Key::create(&format!(r"{CHOSEN}\{}", app.list));
    let key = key.context("Windows doesn't let me change this")?;
    ensure!(
        key.set_bytes(&app.value, &entry(on)),
        "Windows doesn't let me change this"
    );
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Big {
    pub path: PathBuf,
    pub size: u64,
}

const LARGE: u64 = 100 * 1024 * 1024;
const MOST: usize = 60;

/// Your own big files: everything in your user folder except the data of apps.
pub fn big_files(stop: &AtomicBool, seen: &AtomicU64) -> Vec<Big> {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return vec![];
    };
    let mut found = big_in(&home, LARGE, stop, seen);
    found.truncate(MOST);
    found
}

fn big_in(home: &Path, large: u64, stop: &AtomicBool, seen: &AtomicU64) -> Vec<Big> {
    const LINK: u32 = 0x400;
    /// Only in the cloud: it takes no space here.
    const AWAY: u32 = 0x1000 | 0x40_0000;
    let mut found = vec![];
    let mut folders = vec![home.to_path_buf()];
    while let Some(folder) = folders.pop() {
        if stop.load(SeqCst) {
            break;
        }
        for file in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(about) = file.metadata() else { continue };
            let marks = about.file_attributes();
            let name = file.file_name();
            if marks & LINK != 0 && marks & AWAY == 0 {
                continue;
            }
            if about.is_dir() {
                let apps = folder == home && name.eq_ignore_ascii_case("AppData");
                if !apps && !name.to_string_lossy().starts_with('.') {
                    folders.push(file.path());
                }
                continue;
            }
            seen.fetch_add(1, SeqCst);
            if about.len() >= large && marks & AWAY == 0 {
                found.push(Big {
                    path: file.path(),
                    size: about.len(),
                });
            }
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.size));
    found
}

/// Moves a file to the Recycle Bin. If it is too big for it, Windows asks first.
pub fn recycle(path: &Path) -> Result<()> {
    ensure!(path.is_absolute() && path.is_file(), "The file is gone");
    let mut from = control::wide(&path.display().to_string());
    // The list of files ends with a second zero.
    from.push(0);
    // SAFETY: the struct is plain data, and the list lives until the call is over.
    let (error, aborted) = unsafe {
        let mut what: SHFILEOPSTRUCTW = std::mem::zeroed();
        what.wFunc = FO_DELETE;
        what.pFrom = from.as_ptr();
        what.fFlags =
            (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING)
                as u16;
        (SHFileOperationW(&mut what), what.fAnyOperationsAborted != 0)
    };
    ensure!(error == 0 && !aborted, "The file is in use or protected");
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub name: String,
    pub maker: String,
    pub size: u64,
    /// The day you last opened it, in days since 1970, where Windows knows it.
    pub used: Option<i64>,
    remove: String,
}

/// What you opened: a path in lower case, and the last day.
fn opened() -> Vec<(String, i64)> {
    const PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";
    let mut found = vec![];
    let lists = Key::open(Root::User, PATH, false).map(|k| k.children());
    for list in lists.unwrap_or_default() {
        let Some(key) = Key::open(Root::User, &format!(r"{PATH}\{list}\Count"), false) else {
            continue;
        };
        for name in key.names() {
            if let Some(day) = key.bytes(&name).and_then(|b| opened_on(&b)) {
                found.push((plain(&name), day));
            }
        }
    }
    found
}

/// Windows turns each letter by 13 places here, and writes some folders as numbers.
fn plain(name: &str) -> String {
    let turn = |c: char| match c {
        'a'..='m' | 'A'..='M' => (c as u8 + 13) as char,
        'n'..='z' | 'N'..='Z' => (c as u8 - 13) as char,
        _ => c,
    };
    let name = name.chars().map(turn).collect::<String>().to_lowercase();
    let folders = [
        ("{6d809377-6af0-444b-8957-a3773f02200e}", "ProgramFiles"),
        ("{7c5a40ef-a0fb-4bfc-874a-c0f2e0b9fa8e}", "ProgramFiles(x86)"),
    ];
    for (number, folder) in folders {
        if let (Some(rest), Ok(folder)) = (name.strip_prefix(number), std::env::var(folder)) {
            return folder.to_lowercase() + rest;
        }
    }
    name
}

fn opened_on(entry: &[u8]) -> Option<i64> {
    let time = u64::from_le_bytes(entry.get(60..68)?.try_into().ok()?);
    // In steps of 100 nanoseconds since 1601.
    (time > 0).then(|| (time / 864_000_000_000) as i64 - 134_774)
}

/// The last day for an app, by its folder or by the name of its shortcut.
fn last_used(opened: &[(String, i64)], name: &str, folder: Option<&str>) -> Option<i64> {
    let name = name.to_lowercase();
    let folder = folder.map(|f| f.trim_matches('"').trim_end_matches('\\').to_lowercase() + "\\");
    // A folder such as C:\ would fit everything.
    let folder = folder.filter(|f| f.matches('\\').count() >= 3);
    let fits = |path: &str| {
        let file = path.rsplit('\\').next().unwrap_or(path);
        let shortcut = file.strip_suffix(".lnk");
        folder.as_ref().is_some_and(|f| path.starts_with(f) && !file.contains("unins"))
            || shortcut.is_some_and(|s| s == name)
    };
    let days = opened.iter().filter(|(path, _)| fits(path)).map(|(_, day)| *day);
    days.max()
}

const INSTALLED: [(Root, &str); 3] = [
    (
        Root::User,
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
    (
        Root::Machine,
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
    (
        Root::Machine,
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
];

/// The same list as in the Windows settings, without Windows' own parts. Biggest first.
pub fn installed() -> Vec<Installed> {
    let mut found: Vec<Installed> = vec![];
    let opened = opened();
    for (root, path) in INSTALLED {
        let Some(key) = Key::open(root, path, false) else {
            continue;
        };
        for child in key.children() {
            let Some(app) = Key::open(root, &format!(r"{path}\{child}"), false) else {
                continue;
            };
            let hidden = app.number("SystemComponent") == Some(1)
                || app.text("ParentKeyName").is_some()
                || app.number("NoRemove") == Some(1);
            let (Some(name), Some(remove)) = (app.text("DisplayName"), app.text("UninstallString"))
            else {
                continue;
            };
            if hidden || name == "Sali" || found.iter().any(|f| f.name == name) {
                continue;
            }
            let folder = app.text("InstallLocation");
            found.push(Installed {
                used: last_used(&opened, &name, folder.as_deref()),
                name,
                maker: app.text("Publisher").unwrap_or_default(),
                size: u64::from(app.number("EstimatedSize").unwrap_or(0)) * 1024,
                remove,
            });
        }
    }
    found.sort_by_key(|a| (std::cmp::Reverse(a.size), a.name.to_lowercase()));
    found
}

/// The program and its arguments. Many apps write a path with spaces and no quotes.
fn split(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let (program, args) = rest.split_once('"')?;
        return Some((program.into(), args.trim().into()));
    }
    let end = command.to_lowercase().find(".exe")? + 4;
    Some((
        command.get(..end)?.into(),
        command.get(end..)?.trim().into(),
    ))
}

/// Starts the app's own uninstaller, which asks you again. Windows may ask for permission.
pub fn uninstall(app: &Installed) -> Result<()> {
    let (program, args) = split(&app.remove).context("This app doesn't say how to remove it")?;
    let args = if program.to_lowercase().contains("msiexec") {
        // Some say "install", which only offers to repair.
        args.replace("/I{", "/X{").replace("/i{", "/X{")
    } else {
        args
    };
    control::open_with(&program, &args).context("The uninstaller can't be started")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sali_can_start_with_windows() {
        // Not the real place, so nothing on this PC changes.
        let place = format!(r"Software\SaliTest{}", std::process::id());
        let (run, chosen) = (format!(r"{place}\Run"), format!(r"{place}\Chosen"));
        assert!(!starts(&run, &chosen));
        set_start(&run, &chosen, Path::new(r"C:\My Apps\sali.exe"), true).unwrap();
        let key = Key::open(Root::User, &run, false).unwrap();
        assert_eq!(key.text(ME).as_deref(), Some(r#""C:\My Apps\sali.exe""#));
        assert!(starts(&run, &chosen));
        let off = Key::create(&format!(r"{chosen}\Run")).unwrap();
        off.set_bytes(ME, &entry(false));
        assert!(!starts(&run, &chosen), "turned off in the Task Manager");
        set_start(&run, &chosen, Path::new("sali.exe"), true).unwrap();
        assert!(starts(&run, &chosen));
        set_start(&run, &chosen, Path::new("sali.exe"), false).unwrap();
        assert!(!starts(&run, &chosen));
        let path = crate::control::wide(&place);
        // SAFETY: the path ends with zero, and only this test uses it.
        unsafe {
            use windows_sys::Win32::System::Registry::*;
            RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr());
        }
    }

    #[test]
    fn startup_choices_match_the_task_manager() {
        assert!(is_on(None) && is_on(Some(&entry(true))) && is_on(Some(&[6, 0])));
        assert!(!is_on(Some(&entry(false))) && !is_on(Some(&[7])));
    }

    #[test]
    fn finds_big_files_but_not_in_app_data() {
        let home = tempfile::tempdir().unwrap();
        let file = |path: &str, size: usize| {
            let path = home.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; size]).unwrap();
        };
        file("Videos/a.mp4", 3000);
        file("Downloads/deep/b.iso", 5000);
        file("small.txt", 10);
        file("AppData/Local/c.bin", 9000);
        file("Videos/AppData/d.bin", 2000);
        let (stop, seen) = (AtomicBool::new(false), AtomicU64::new(0));
        let found = big_in(home.path(), 1000, &stop, &seen);
        let sizes: Vec<_> = found.iter().map(|f| f.size).collect();
        assert_eq!((sizes, seen.load(SeqCst)), (vec![5000, 3000, 2000], 4));
        stop.store(true, SeqCst);
        assert!(big_in(home.path(), 1000, &stop, &seen).is_empty());
    }

    #[test]
    fn finds_the_last_day_an_app_was_used() {
        assert_eq!(plain(r"P:\Nccf\N.rkr"), r"c:\apps\a.exe");
        let mut entry = vec![0u8; 72];
        assert_eq!(opened_on(&entry), None);
        entry[60..68].copy_from_slice(&((134_774u64 + 20_000) * 864_000_000_000).to_le_bytes());
        assert_eq!(opened_on(&entry), Some(20_000));
        let opened = [
            (r"c:\apps\paint\p.exe".to_string(), 5),
            (r"c:\menu\my notes.lnk".to_string(), 9),
            (r"c:\apps\paint\unins000.exe".to_string(), 99),
        ];
        assert_eq!(last_used(&opened, "Paint", Some(r"C:\Apps\Paint\")), Some(5));
        assert_eq!(last_used(&opened, "My Notes", None), Some(9));
        assert_eq!(last_used(&opened, "Other", Some(r"C:\")), None);
    }

    #[test]
    fn uninstall_commands_are_understood() {
        let to = |c: &str| split(c).unwrap();
        assert_eq!(
            to(r#""C:\Program Files\A b\un.exe" /x"#),
            (r"C:\Program Files\A b\un.exe".into(), "/x".into())
        );
        assert_eq!(
            to(r"C:\Program Files\A b\Un.EXE /S"),
            (r"C:\Program Files\A b\Un.EXE".into(), "/S".into())
        );
        assert_eq!(
            to("MsiExec.exe /I{1}"),
            ("MsiExec.exe".into(), "/I{1}".into())
        );
        assert!(split("rundll32 something").is_none());
        assert_eq!(program(r#""C:\Program Files\Edge\msedge.exe" --hidden"#), "msedge.exe");
        assert_eq!(readable("EdgeLaunch_8714F0D917266FE3AFB7"), "EdgeLaunch");
        assert_eq!(readable("My_App"), "My_App");
    }

    /// Only reads, and recycles a file that it made itself.
    #[test]
    #[ignore = "looks at the real PC"]
    fn live_care() {
        for app in startup_apps() {
            println!(
                "startup {} on={} everyone={}",
                app.name, app.on, app.everyone
            );
        }
        let apps = installed();
        println!("{} installed, {} with a last day", apps.len(), apps.iter().filter(|a| a.used.is_some()).count());
        for app in apps.iter().take(5) {
            println!(
                "  {} {} MB {:?}",
                app.name,
                app.size >> 20,
                split(&app.remove).is_some()
            );
        }
        let (stop, seen) = (AtomicBool::new(false), AtomicU64::new(0));
        let began = std::time::Instant::now();
        let big = big_files(&stop, &seen);
        println!(
            "{} big of {} files in {:?}",
            big.len(),
            seen.load(SeqCst),
            began.elapsed()
        );
        let file = std::env::temp_dir().join("sali-recycle-test.txt");
        std::fs::write(&file, "x").unwrap();
        recycle(&file).unwrap();
        assert!(!file.exists());
    }
}
