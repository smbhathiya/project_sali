//! Plays sound that is still being made, without gaps.

use anyhow::{Result, ensure};
use std::collections::VecDeque;
use windows_sys::Win32::Media::Audio::*;

const HEADER: u32 = size_of::<WAVEHDR>() as u32;

pub struct Output {
    device: HWAVEOUT,
    pub rate: u32,
    // Boxed, because Windows keeps pointers to both while it plays.
    playing: VecDeque<(Box<WAVEHDR>, Box<[i16]>)>,
}

impl Output {
    pub fn open(rate: u32) -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut device = std::ptr::null_mut();
        // SAFETY: both places are valid.
        let error = unsafe { waveOutOpen(&mut device, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) };
        ensure!(error == 0, "Windows plays no sound");
        Ok(Self {
            device,
            rate,
            playing: VecDeque::new(),
        })
    }

    pub fn play(&mut self, samples: Vec<i16>) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        let mut samples = samples.into_boxed_slice();
        // SAFETY: zero is a valid value for every field.
        let mut header: Box<WAVEHDR> = Box::new(unsafe { std::mem::zeroed() });
        header.lpData = samples.as_mut_ptr().cast();
        header.dwBufferLength = size_of_val(&*samples) as u32;
        // SAFETY: both stay in place until Windows has finished with them, see `done` and `drop`.
        let error = unsafe {
            waveOutPrepareHeader(self.device, &mut *header, HEADER)
                + waveOutWrite(self.device, &mut *header, HEADER)
        };
        self.playing.push_back((header, samples));
        ensure!(error == 0, "Windows plays no sound");
        Ok(())
    }

    /// Has everything been played?
    pub fn done(&mut self) -> bool {
        while let Some((header, _)) = self.playing.front_mut() {
            let header: *mut WAVEHDR = &mut **header;
            // SAFETY: Windows sets the flag when it is finished with the sound.
            unsafe {
                if (&raw const (*header).dwFlags).read_unaligned() & WHDR_DONE == 0 {
                    return false;
                }
                waveOutUnprepareHeader(self.device, header, HEADER);
            }
            self.playing.pop_front();
        }
        true
    }

    pub fn stop(&mut self) {
        // SAFETY: the device is open. This gives every sound back.
        unsafe { waveOutReset(self.device) };
        self.done();
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: the reset gives every sound back before it is freed.
        unsafe {
            waveOutReset(self.device);
            for (header, _) in &mut self.playing {
                waveOutUnprepareHeader(self.device, &mut **header, HEADER);
            }
            waveOutClose(self.device);
        }
    }
}
