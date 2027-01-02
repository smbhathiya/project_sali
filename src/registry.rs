//! Reads and writes values in the Windows registry.

use crate::control::wide;
use windows_sys::Win32::System::Registry::*;

pub struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key is open, and closed only here.
        unsafe { RegCloseKey(self.0) };
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Root {
    User,
    Machine,
}

impl Key {
    pub fn open(root: Root, path: &str, write: bool) -> Option<Self> {
        let root = match root {
            Root::User => HKEY_CURRENT_USER,
            Root::Machine => HKEY_LOCAL_MACHINE,
        };
        let access = KEY_READ | if write { KEY_SET_VALUE } else { 0 };
        let mut key = std::ptr::null_mut();
        // SAFETY: the path ends with zero, and `key` is a place for the result.
        let error = unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, access, &mut key) };
        (error == 0).then_some(Self(key))
    }

    pub fn create(path: &str) -> Option<Self> {
        let mut key = std::ptr::null_mut();
        let none = std::ptr::null();
        // SAFETY: as in `open`. Only for the user's own part of the registry.
        let error = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                none,
                0,
                KEY_READ | KEY_SET_VALUE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        };
        (error == 0).then_some(Self(key))
    }

    pub fn children(&self) -> Vec<String> {
        let mut found = vec![];
        loop {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            // SAFETY: `len` is the real size of the buffer.
            let error = unsafe {
                RegEnumKeyExW(
                    self.0,
                    found.len() as u32,
                    name.as_mut_ptr(),
                    &mut len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if error != 0 {
                return found;
            }
            found.push(String::from_utf16_lossy(&name[..len as usize]));
        }
    }

    pub fn names(&self) -> Vec<String> {
        let mut found = vec![];
        loop {
            let mut name = vec![0u16; 16384];
            let mut len = name.len() as u32;
            // SAFETY: as above. The data itself isn't asked for.
            let error = unsafe {
                RegEnumValueW(
                    self.0,
                    found.len() as u32,
                    name.as_mut_ptr(),
                    &mut len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if error != 0 {
                return found;
            }
            found.push(String::from_utf16_lossy(&name[..len as usize]));
        }
    }

    pub fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        let name = wide(name);
        let mut size = 0;
        let (none, kind) = (std::ptr::null(), std::ptr::null_mut());
        // SAFETY: the first call asks for the size, the second fills a buffer of that size.
        unsafe {
            let data = std::ptr::null_mut();
            if RegQueryValueExW(self.0, name.as_ptr(), none, kind, data, &mut size) != 0 {
                return None;
            }
            let mut out = vec![0u8; size as usize];
            let data = out.as_mut_ptr();
            if RegQueryValueExW(self.0, name.as_ptr(), none, kind, data, &mut size) != 0 {
                return None;
            }
            out.truncate(size as usize);
            Some(out)
        }
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let bytes = self.bytes(name)?;
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .take_while(|&c| c != 0)
            .collect();
        Some(String::from_utf16_lossy(&units)).filter(|t| !t.is_empty())
    }

    pub fn number(&self, name: &str) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(name)?.try_into().ok()?))
    }

    pub fn set_text(&self, name: &str, text: &str) -> bool {
        let data = wide(text);
        // SAFETY: the text ends with zero, and its size is given in bytes.
        unsafe {
            let size = size_of_val(&*data) as u32;
            let (name, data) = (wide(name), data.as_ptr().cast());
            RegSetValueExW(self.0, name.as_ptr(), 0, REG_SZ, data, size) == 0
        }
    }

    pub fn delete(&self, name: &str) -> bool {
        // SAFETY: the name ends with zero.
        unsafe { RegDeleteValueW(self.0, wide(name).as_ptr()) == 0 }
    }

    pub fn set_bytes(&self, name: &str, data: &[u8]) -> bool {
        // SAFETY: the pointer and the size belong together.
        unsafe {
            let size = data.len() as u32;
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                REG_BINARY,
                data.as_ptr(),
                size,
            ) == 0
        }
    }
}
