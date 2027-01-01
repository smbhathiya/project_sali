//! Embeds the app icon and version details into the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/face.png");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icon = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("sali.ico");
    image::open("assets/face.png").unwrap().save(&icon).unwrap();
    let mut res = winresource::WindowsResource::new();
    res.set_icon(icon.to_str().unwrap())
        .set("ProductName", "Sali")
        .set("FileDescription", "Sali")
        .set("OriginalFilename", "sali.exe");
    if let Err(e) = res.compile() {
        println!("cargo:warning=Could not embed the Windows icon: {e}");
    }
}
