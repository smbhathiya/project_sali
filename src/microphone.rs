//! Finds the microphone. Windows also lists inputs that only record the PC's own sound, such as
//! Stereo Mix, and may even prefer them. Sali must not listen to those.

use crate::voice::{Com, make};
use anyhow::Result;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantToStringAlloc, PropVariantToUInt32WithDefault,
};
use windows::Win32::System::Com::{CoTaskMemFree, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::PWSTR;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The number of the device for `waveInOpen` and the recogniser of Windows.
    pub number: u32,
    pub name: String,
}

struct Input {
    id: String,
    name: String,
    /// What Windows calls the form factor.
    kind: i32,
    jack: String,
}

/// KSNODETYPE_ANALOG_CONNECTOR. Together with an unknown form it is a mix of the PC's own sound.
const INSIDE: &str = "{DFF21FE1-F70F-11D0-B917-00A0C9223196}";

/// How well an input fits. None if it can't hear you.
fn fits(input: &Input) -> Option<u8> {
    let is = |kinds: &[EndpointFormFactor]| kinds.iter().any(|k| k.0 == input.kind);
    if is(&[Microphone, Headset, Handset]) {
        return Some(0);
    }
    let mix = is(&[UnknownFormFactor]) && input.jack.eq_ignore_ascii_case(INSIDE);
    (!mix).then_some(1)
}

/// The best input. Among equals, the one that Windows prefers.
fn choose<'a>(inputs: &'a [Input], preferred: &str) -> Option<&'a Input> {
    inputs
        .iter()
        .filter_map(|input| Some(((fits(input)?, input.id != preferred), input)))
        .min_by_key(|(order, _)| *order)
        .map(|(_, input)| input)
}

fn take(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: Windows gave us this string. It is copied, and then freed once.
    unsafe {
        let copy = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0 as *const _));
        copy
    }
}

fn text(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
    // SAFETY: the key and the value are valid.
    unsafe {
        let value = store.GetValue(key).unwrap_or_default();
        PropVariantToStringAlloc(&value)
            .map(take)
            .unwrap_or_default()
    }
}

/// The number that the older sound functions use for an input.
fn number(id: &str) -> Option<u32> {
    const ASK_ID: u32 = 2065;
    const ASK_SIZE: u32 = 2066;
    // SAFETY: for these two questions the number of a device takes the place of a handle. The
    // size is in bytes, and the buffer is at least that large.
    unsafe {
        (0..waveInGetNumDevs()).find(|&n| {
            let device = Some(HWAVEIN(n as usize as *mut _));
            let mut size = 0u32;
            waveInMessage(device, ASK_SIZE, Some(&raw mut size as usize), None);
            let mut name = vec![0u16; size as usize / 2 + 1];
            let place = Some(name.as_mut_ptr() as usize);
            let error = waveInMessage(device, ASK_ID, place, Some(size as usize));
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            error == 0 && size > 0 && String::from_utf16_lossy(&name[..end]) == id
        })
    }
}

fn inputs() -> Result<(Vec<Input>, String)> {
    // SAFETY: plain use of COM objects that live until the end of this function.
    unsafe {
        let all: IMMDeviceEnumerator = make(&MMDeviceEnumerator)?;
        let preferred = all
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .and_then(|d| d.GetId())
            .map(take)
            .unwrap_or_default();
        let active = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let mut found = vec![];
        for i in 0..active.GetCount()? {
            let device = active.Item(i)?;
            let store = device.OpenPropertyStore(STGM_READ)?;
            let kind = store.GetValue(&PKEY_AudioEndpoint_FormFactor)?;
            found.push(Input {
                id: take(device.GetId()?),
                name: text(&store, &PKEY_Device_FriendlyName),
                kind: PropVariantToUInt32WithDefault(&kind, UnknownFormFactor.0 as u32) as i32,
                jack: text(&store, &PKEY_AudioEndpoint_JackSubType),
            });
        }
        Ok((found, preferred))
    }
}

/// The microphone that Sali listens to, if one is connected.
pub fn find() -> Option<Found> {
    let _com = Com::new();
    let (inputs, preferred) = inputs().ok()?;
    let best = choose(&inputs, &preferred)?;
    Some(Found {
        number: number(&best.id)?,
        name: best.name.clone(),
    })
}

/// Is a microphone connected? Stays right when one is plugged in or out.
pub fn watch(wake: impl Fn() + Send + 'static) -> Arc<AtomicBool> {
    let found = Arc::new(AtomicBool::new(false));
    let shared = Arc::downgrade(&found);
    std::thread::spawn(move || {
        while let Some(found) = shared.upgrade() {
            let now = find().is_some();
            if found.swap(now, SeqCst) != now {
                wake();
            }
            drop(found);
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(id: &str, kind: EndpointFormFactor, jack: &str) -> Input {
        Input {
            id: id.into(),
            name: id.into(),
            kind: kind.0,
            jack: jack.into(),
        }
    }

    #[test]
    fn never_listens_to_the_pc_itself() {
        let mix = || input("mix", UnknownFormFactor, &INSIDE.to_lowercase());
        let line = || input("line", LineLevel, "");
        let mic = |id| input(id, Microphone, "");
        let best = |all: &[Input], preferred| choose(all, preferred).map(|i| i.id.clone());
        assert_eq!(best(&[mix()], "mix"), None);
        assert_eq!(best(&[mix(), mic("a")], "mix").unwrap(), "a");
        assert_eq!(best(&[line(), mic("a"), mic("b")], "b").unwrap(), "b");
        assert_eq!(best(&[mix(), line()], "mix").unwrap(), "line");
        let strange = input("usb", UnknownFormFactor, "");
        assert_eq!(best(&[mix(), strange], "mix").unwrap(), "usb");
    }

    #[test]
    #[ignore = "depends on what is connected"]
    fn live_inputs() {
        let _com = Com::new();
        let (all, preferred) = inputs().unwrap();
        for i in &all {
            let chosen = if i.id == preferred { "preferred" } else { "" };
            println!(
                "{} kind {} {} number {:?} fits {:?} {chosen}",
                i.name,
                i.kind,
                i.jack,
                number(&i.id),
                fits(i)
            );
            assert!(number(&i.id).is_some() && !i.name.is_empty());
        }
        println!("Sali uses {:?}", find());
    }
}
