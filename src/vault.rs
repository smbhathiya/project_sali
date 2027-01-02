//! Keeps chats and notes on disk, encrypted by Windows so that only this Windows user can read them.

use anyhow::{Result, bail};
use std::io::Write;
use std::path::Path;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

fn run(data: &[u8], lock: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len())?,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let none = std::ptr::null_mut();
    // SAFETY: `input` points at `data` for the whole call and is only read. On success Windows
    // gives us `output`, which we copy and then free once.
    unsafe {
        let (entropy, prompt) = (std::ptr::null(), std::ptr::null());
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        let ok = if lock {
            CryptProtectData(
                &input,
                std::ptr::null(),
                entropy,
                none,
                prompt,
                flags,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                none.cast(),
                entropy,
                none,
                prompt,
                flags,
                &mut output,
            )
        };
        if ok == 0 {
            bail!(std::io::Error::last_os_error());
        }
        let copy = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(copy)
    }
}

/// Nothing saved yet gives `None`.
pub fn read(file: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(file) {
        Ok(data) => run(&data, false).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Writes a new file first, so that a crash can't leave half a file behind.
pub fn write(file: &Path, data: &[u8]) -> Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    let mut out = std::fs::File::create(&new)?;
    out.write_all(&run(data, true)?)?;
    // It must be on the disk before it takes the place of the old one. Otherwise a power cut
    // could leave an empty file.
    out.sync_all()?;
    drop(out);
    Ok(std::fs::rename(new, file)?)
}
