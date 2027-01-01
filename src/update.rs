//! New versions from GitHub Releases. Sali downloads the newest setup, makes sure it arrived
//! unchanged, and lets it replace her. `installer/sali.iss` does the rest and starts her again.
//!
//! A release needs a tag such as `v0.4.0`, equal to `version` in Cargo.toml, and a setup named
//! `Sali-Setup-….exe`. The command `release 0.5.0` makes both, on GitHub.

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;

const REPO: &str = "smbhathiya/project_sali";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Set this to stop Sali from looking by herself.
pub const DISABLE: &str = "SALI_NO_UPDATE_CHECK";
const LARGEST: u64 = 300 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// What is new, on the web.
    pub page: String,
    name: String,
    link: String,
    pub size: u64,
    sha256: String,
}

#[cfg(test)]
impl Release {
    pub fn pretend(version: &str) -> Self {
        Self {
            version: version.into(),
            page: String::new(),
            name: String::new(),
            link: String::new(),
            size: 1,
            sha256: String::new(),
        }
    }
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    html_url: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

fn number(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    let found = [next()?, next()?, next()?];
    parts.next().is_none().then_some(found)
}

fn get(link: &str, seconds: u64) -> Result<ureq::Body> {
    let request = ureq::get(link)
        .header("User-Agent", "Sali")
        .config()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build();
    Ok(request.call()?.into_body())
}

/// The newest release, if it is newer than `current`.
pub fn check(current: &str) -> Result<Option<Release>> {
    let link = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let text = get(&link, 20)
        .and_then(|mut body| Ok(body.read_to_string()?))
        .context("GitHub can't be reached. Check your internet connection")?;
    newer(&text, current)
}

fn newer(answer: &str, current: &str) -> Result<Option<Release>> {
    let answer: Answer = serde_json::from_str(answer).context("GitHub's answer is unclear")?;
    let version = number(&answer.tag_name).context("The newest version has no clear number")?;
    if Some(version) <= number(current) {
        return Ok(None);
    }
    let is_setup = |a: &Asset| a.name.starts_with("Sali-Setup-") && a.name.ends_with(".exe");
    let setup = answer.assets.into_iter().find(is_setup);
    let setup = setup.context("The newest version has no setup yet")?;
    let ours = format!("https://github.com/{REPO}/releases/");
    let plain = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
    ensure!(
        setup.browser_download_url.starts_with(&ours)
            && answer.html_url.starts_with(&ours)
            && setup.name.chars().all(plain)
            && setup.size <= LARGEST,
        "The newest version looks wrong"
    );
    let digest = setup.digest.unwrap_or_default();
    let sha256 = digest.strip_prefix("sha256:");
    let sha256 = sha256.context("The newest version can't be checked")?;
    Ok(Some(Release {
        version: answer.tag_name.trim_start_matches('v').into(),
        page: answer.html_url,
        name: setup.name,
        link: setup.browser_download_url,
        size: setup.size,
        sha256: sha256.to_lowercase(),
    }))
}

fn folder() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("Windows didn't say where to save")?;
    Ok(PathBuf::from(base).join("Sali").join("update"))
}

/// Removes the setup that brought this version.
pub fn tidy() {
    if let Ok(folder) = folder() {
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// Downloads the setup and starts it. Sali has to quit right after this.
pub fn install(release: &Release, done: &AtomicU64) -> Result<()> {
    let setup = download(release, &folder()?, done)?;
    let sali = std::env::current_exe()?;
    std::process::Command::new(&setup)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/UPDATE=1"])
        .arg(format!("/OLD={}", sali.display()))
        .spawn()
        .context("The setup can't be started")?;
    Ok(())
}

fn download(release: &Release, folder: &Path, done: &AtomicU64) -> Result<PathBuf> {
    let path = folder.join(&release.name);
    let tell = |size| done.store(size, SeqCst);
    fetch(&release.link, release.size, &release.sha256, &path, &tell)?;
    Ok(path)
}

/// Downloads a file, and keeps it only if it is exactly what was expected.
pub fn fetch(link: &str, size: u64, sha256: &str, path: &Path, done: &dyn Fn(u64)) -> Result<()> {
    let result = fetch_unchecked(link, size, path, done).and_then(|found| {
        ensure!(
            found == sha256,
            "The download was damaged on its way, so it was not installed. Try again"
        );
        Ok(())
    });
    // Windows may still be scanning a new file, and then it can't be deleted yet.
    for _ in 0..25 {
        if result.is_ok() || !path.exists() || std::fs::remove_file(path).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    result
}

/// Gives the SHA-256 of what arrived.
fn fetch_unchecked(link: &str, size: u64, path: &Path, done: &dyn Fn(u64)) -> Result<String> {
    let save = "The download can't be saved";
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).context(save)?;
    }
    let mut file = std::fs::File::create(path).context(save)?;
    let broke = "The download broke off. Try again";
    let mut body = get(link, 30 * 60).context(broke)?;
    let mut reader = body.as_reader();
    let (mut hash, mut block, mut have) = (Sha256::new(), vec![0; 64 * 1024], 0);
    loop {
        let n = reader.read(&mut block).context(broke)?;
        if n == 0 {
            break;
        }
        have += n as u64;
        ensure!(have <= size, "The download is not what was announced");
        hash.update(&block[..n]);
        file.write_all(&block[..n]).context(save)?;
        done(have);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, name: &str, link: &str, digest: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/{REPO}/releases/tag/{tag}",
            "assets":[{{"name":"notes.txt","size":1,"browser_download_url":"x","digest":null}},
            {{"name":"{name}","size":9,"browser_download_url":"{link}","digest":{digest}}}]}}"#
        )
    }

    #[test]
    fn only_a_newer_and_genuine_setup_is_offered() {
        let good = format!("https://github.com/{REPO}/releases/download/v0.10.0/Sali-Setup-a.exe");
        let sum = "\"sha256:AB\"";
        let name = "Sali-Setup-a.exe";
        let ask = |tag: &str, name: &str, link: &str, sum: &str, now: &str| {
            newer(&answer(tag, name, link, sum), now)
        };
        let found = ask("v0.10.0", name, &good, sum, "0.9.9").unwrap().unwrap();
        assert_eq!((&*found.version, &*found.sha256), ("0.10.0", "ab"));
        for now in ["0.10.0", "0.10.1", "1.0.0"] {
            assert_eq!(ask("v0.10.0", name, &good, sum, now).unwrap(), None);
        }
        assert!(ask("v0.10.0", name, "https://example.com/a.exe", sum, "0.1.0").is_err());
        assert!(ask("v0.10.0", "Sali-Setup-\\\\a.exe", &good, sum, "0.1.0").is_err());
        assert!(ask("v0.10.0", "Sali.exe", &good, sum, "0.1.0").is_err());
        assert!(ask("v0.10.0", name, &good, "null", "0.1.0").is_err());
        assert!(ask("newest", name, &good, sum, "0.1.0").is_err());
    }

    /// Needs no answer from GitHub's API, which allows only 60 questions in an hour.
    #[test]
    #[ignore = "needs the internet"]
    fn live_damaged_download_is_deleted() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new").join("setup.exe");
        let setup = "v0.6.0/Sali-Setup-v0.6.0-build-7.exe";
        let link = format!("https://github.com/{REPO}/releases/download/{setup}");
        let (size, sum) = (10_513_186, "00");
        let error = fetch(&link, size, sum, &path, &|_| {}).unwrap_err();
        assert!(error.to_string().contains("damaged"), "{error:#}");
        assert!(!path.exists());
        let error = fetch(&link, 1, sum, &path, &|_| {}).unwrap_err();
        assert!(error.to_string().contains("announced"), "{error:#}");
        assert!(!path.exists());
    }

    /// Downloads the published setup, but doesn't start it.
    #[test]
    #[ignore = "needs the internet and a published release"]
    fn live_update_arrives_unchanged() {
        let release = check("0.0.1").unwrap().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let done = AtomicU64::new(0);
        let path = download(&release, folder.path(), &done).unwrap();
        assert_eq!(std::fs::metadata(path).unwrap().len(), release.size);
        let mut wrong = release.clone();
        wrong.sha256 = "00".into();
        assert!(download(&wrong, folder.path(), &done).is_err());
        assert!(!folder.path().join(&release.name).exists());
        assert_eq!(check(&release.version).unwrap(), None);
    }
}
