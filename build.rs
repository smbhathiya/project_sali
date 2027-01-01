//! Embeds the app icon and version details into the Windows executable.

use winresource::{VersionInfo, WindowsResource};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/pill.png");
    println!("cargo:rerun-if-env-changed=SALI_BUILD");

    // `release.ps1` gives every release its own number. Anything else is a test build.
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let build: Option<u16> = std::env::var("SALI_BUILD")
        .ok()
        .map(|n| n.parse().expect("SALI_BUILD must be a number up to 65535"));
    let shown = match build {
        Some(n) => format!("{version} (build {n})"),
        None => format!("{version} (test build)"),
    };
    println!("cargo:rustc-env=SALI_VERSION={shown}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icon = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("sali.ico");
    image::open("assets/pill.png").unwrap().save(&icon).unwrap();
    let part = |name: &str| std::env::var(name).unwrap().parse::<u64>().unwrap();
    let number = part("CARGO_PKG_VERSION_MAJOR") << 48
        | part("CARGO_PKG_VERSION_MINOR") << 32
        | part("CARGO_PKG_VERSION_PATCH") << 16
        | build.unwrap_or(0) as u64;
    let mut res = WindowsResource::new();
    res.set_icon(icon.to_str().unwrap())
        .set_version_info(VersionInfo::FILEVERSION, number)
        .set_version_info(VersionInfo::PRODUCTVERSION, number)
        .set("FileVersion", &format!("{version}.{}", build.unwrap_or(0)))
        .set("ProductVersion", &shown)
        .set("ProductName", "Sali")
        .set("FileDescription", "Sali")
        .set("OriginalFilename", "sali.exe");
    if let Err(e) = res.compile() {
        println!("cargo:warning=Could not embed the Windows icon: {e}");
    }
}
