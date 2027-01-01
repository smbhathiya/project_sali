//! Draws the app icon and embeds it, with version details, into the Windows executable.

#[path = "src/icon.rs"]
mod icon;

/// A single-image .ico file holding 32-bit BMP data.
fn ico(size: u32) -> Vec<u8> {
    let rgba = icon::face_rgba(size);
    let mask_len = size.div_ceil(32) * 4 * size;
    let image_len = 40 + size * size * 4 + mask_len;
    let mut f = Vec::new();
    f.extend([0u8, 0, 1, 0, 1, 0]);
    f.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]); // a size byte of 0 means 256
    f.extend(image_len.to_le_bytes());
    f.extend(22u32.to_le_bytes());
    f.extend(40u32.to_le_bytes());
    f.extend(size.to_le_bytes());
    f.extend((size * 2).to_le_bytes());
    f.extend([1u8, 0, 32, 0]);
    f.extend([0u8; 24]);
    for row in rgba.chunks_exact(size as usize * 4).rev() {
        for p in row.chunks_exact(4) {
            f.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    f.resize(f.len() + mask_len as usize, 0);
    f
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("sali.ico");
    std::fs::write(&path, ico(256)).unwrap();
    let mut res = winresource::WindowsResource::new();
    res.set_icon(path.to_str().unwrap())
        .set("ProductName", "Sali")
        .set("FileDescription", "Sali")
        .set("OriginalFilename", "sali.exe");
    if let Err(e) = res.compile() {
        println!("cargo:warning=Could not embed the Windows icon: {e}");
    }
}
