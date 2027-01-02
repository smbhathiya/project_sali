//! Finds and removes cache files from a fixed list of known cache folders.
//!
//! Safety rules: nothing outside the folders listed in `targets` is ever touched, links and
//! junctions are never followed, and files used in the last day are kept in shared folders.

use std::fs::{self, Metadata};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const REPARSE_POINT: u32 = 0x400;

pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// This program must be closed first; cleaning a cache in use can corrupt it.
    pub program: Option<&'static str>,
    keep_recent: bool,
}

const fn browser(id: &'static str, name: &'static str, program: &'static str) -> Category {
    Category {
        id,
        name,
        about: "Saved page files. Logins and history stay.",
        program: Some(program),
        keep_recent: false,
    }
}

pub const CATEGORIES: [Category; 7] = [
    Category {
        id: "temp",
        name: "Temporary files",
        about: "Left behind by apps, older than one day.",
        program: None,
        keep_recent: true,
    },
    browser("chrome", "Chrome cache", "chrome.exe"),
    browser("edge", "Edge cache", "msedge.exe"),
    browser("brave", "Brave cache", "brave.exe"),
    browser("firefox", "Firefox cache", "firefox.exe"),
    Category {
        id: "shaders",
        name: "Graphics cache",
        about: "Rebuilt when games and apps need it.",
        program: None,
        keep_recent: true,
    },
    Category {
        id: "crashes",
        name: "Crash reports",
        about: "Saved app crash dumps, older than one day.",
        program: None,
        keep_recent: true,
    },
];

pub fn category(id: &str) -> Option<&'static Category> {
    CATEGORIES.iter().find(|c| c.id == id)
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Tally {
    pub files: u64,
    pub bytes: u64,
    /// Files that could not be removed, usually because an app is using them.
    pub skipped: u64,
}

pub struct Cleaner {
    local: PathBuf,
}

impl Cleaner {
    /// Cleaner for the current user's local app data folder.
    pub fn for_user() -> Option<Self> {
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
        local.is_absolute().then_some(Self { local })
    }

    /// The only folders a category may touch.
    fn targets(&self, id: &str) -> Vec<PathBuf> {
        let chromium = |data: &str| {
            let caches = ["Cache", "Code Cache", "GPUCache"];
            children(&self.local.join(data))
                .into_iter()
                .filter(|p| p.join("Preferences").is_file())
                .flat_map(|p| caches.map(|c| p.join(c)))
                .collect()
        };
        let found: Vec<PathBuf> = match id {
            "temp" => vec![self.local.join("Temp")],
            "chrome" => chromium(r"Google\Chrome\User Data"),
            "edge" => chromium(r"Microsoft\Edge\User Data"),
            "brave" => chromium(r"BraveSoftware\Brave-Browser\User Data"),
            "firefox" => children(&self.local.join(r"Mozilla\Firefox\Profiles"))
                .into_iter()
                .map(|p| p.join("cache2"))
                .collect(),
            "shaders" => vec![self.local.join("D3DSCache")],
            "crashes" => vec![self.local.join("CrashDumps")],
            _ => vec![],
        };
        found.into_iter().filter(|p| real_dir(p)).collect()
    }

    pub fn scan(&self, category: &Category) -> Tally {
        self.run(category, false)
    }

    pub fn clean(&self, category: &Category) -> Tally {
        self.run(category, true)
    }

    /// Like `clean`, but keeps everything from the last `days` days.
    pub fn clean_older(&self, category: &Category, days: u32) -> Tally {
        self.walk_all(category, Some(SystemTime::now() - DAY * days.max(1)), true)
    }

    fn run(&self, category: &Category, delete: bool) -> Tally {
        let cutoff = category.keep_recent.then(|| SystemTime::now() - DAY);
        self.walk_all(category, cutoff, delete)
    }

    fn walk_all(&self, category: &Category, cutoff: Option<SystemTime>, delete: bool) -> Tally {
        let mut tally = Tally::default();
        for root in self.targets(category.id) {
            walk(&root, cutoff, delete, &mut tally);
        }
        tally
    }
}

fn is_link(meta: &Metadata) -> bool {
    meta.file_attributes() & REPARSE_POINT != 0
}

fn real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

fn children(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| real_dir(p))
        .collect()
}

/// Unpacked files can carry an old modified date, so the creation date counts too.
fn old_enough(meta: &Metadata, cutoff: Option<SystemTime>) -> bool {
    let Some(cutoff) = cutoff else { return true };
    let before = |t: std::io::Result<SystemTime>| t.is_ok_and(|t| t < cutoff);
    before(meta.modified()) && before(meta.created())
}

fn walk(dir: &Path, cutoff: Option<SystemTime>, delete: bool, tally: &mut Tally) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        // A listing already carries these details, which makes scanning many times faster.
        // They can be slightly out of date, so ask the disk again before deleting.
        let meta = if delete {
            fs::symlink_metadata(&path)
        } else {
            entry.metadata()
        };
        let Ok(meta) = meta else {
            continue;
        };
        if is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            walk(&path, cutoff, delete, tally);
            if delete && old_enough(&meta, cutoff) {
                // Only succeeds when the folder is now empty.
                let _ = fs::remove_dir(&path);
            }
        } else if old_enough(&meta, cutoff) {
            if delete && fs::remove_file(&path).is_err() {
                tally.skipped += 1;
            } else {
                tally.files += 1;
                tally.bytes += meta.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{File, FileTimes};
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};

    fn write(path: &Path, days_old: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"12345").unwrap();
        let t = SystemTime::now() - DAY * days_old as u32;
        let times = FileTimes::new().set_modified(t).set_created(t);
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_times(times)
            .unwrap();
    }

    fn setup() -> (tempfile::TempDir, Cleaner) {
        let dir = tempfile::tempdir().unwrap();
        let cleaner = Cleaner {
            local: dir.path().to_path_buf(),
        };
        (dir, cleaner)
    }

    #[test]
    fn keeps_recent_temporary_files() {
        let (dir, cleaner) = setup();
        let (old, new) = (dir.path().join("Temp/a/old"), dir.path().join("Temp/new"));
        write(&old, 3);
        write(&new, 0);
        let temp = category("temp").unwrap();
        assert_eq!(
            cleaner.scan(temp),
            Tally {
                files: 1,
                bytes: 5,
                skipped: 0
            }
        );
        assert!(old.exists(), "scanning must not delete");
        assert_eq!(cleaner.clean(temp).files, 1);
        assert!(!old.exists() && new.exists());
    }

    #[test]
    fn keeps_a_week_of_files_when_it_cleans_by_itself() {
        let (dir, cleaner) = setup();
        let (old, newer) = (dir.path().join("Temp/old"), dir.path().join("Temp/newer"));
        write(&old, 8);
        write(&newer, 6);
        assert_eq!(cleaner.clean_older(category("temp").unwrap(), 7).files, 1);
        assert!(!old.exists() && newer.exists());
    }

    #[test]
    fn keeps_old_dated_files_that_were_just_created() {
        let (dir, cleaner) = setup();
        let file = dir.path().join("Temp/unpacked");
        write(&file, 30);
        let now = FileTimes::new().set_created(SystemTime::now());
        File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_times(now)
            .unwrap();
        assert_eq!(cleaner.clean(category("temp").unwrap()).files, 0);
        assert!(file.exists());
    }

    #[test]
    fn browser_logins_and_history_are_never_touched() {
        let (dir, cleaner) = setup();
        let profile = dir.path().join("Google/Chrome/User Data/Default");
        let keep = ["Preferences", "Login Data", "History", "Network/Cookies"];
        for name in keep {
            write(&profile.join(name), 9);
        }
        write(&profile.join("Cache/Cache_Data/f_1"), 0);
        assert_eq!(cleaner.clean(category("chrome").unwrap()).files, 1);
        assert!(keep.iter().all(|n| profile.join(n).exists()));
    }

    #[test]
    fn never_follows_junctions() {
        let (dir, cleaner) = setup();
        let precious = dir.path().join("Documents/keep.txt");
        write(&precious, 9);
        fs::create_dir_all(dir.path().join("Temp")).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(dir.path().join("Temp").join("link"))
            .arg(dir.path().join("Documents"))
            .output()
            .unwrap();
        assert!(made.status.success());
        assert_eq!(cleaner.clean(category("temp").unwrap()), Tally::default());
        assert!(precious.exists());
    }

    #[test]
    fn counts_files_in_use_as_skipped() {
        let (dir, cleaner) = setup();
        let file = dir.path().join("Temp/busy");
        write(&file, 3);
        let _open = File::options()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        let tally = cleaner.clean(category("temp").unwrap());
        assert_eq!((tally.files, tally.bytes, tally.skipped), (0, 0, 1));
    }
}
