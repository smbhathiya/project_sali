//! Keeps the speech models loaded, so Sali hears and speaks without waiting for them. They live
//! in a second sali.exe: if one fails, Sali goes on, and when it ends, all its memory is free.
//! Both sides talk through pipes that no other program can reach.

use crate::{voice_model, whisper};
use anyhow::{Context, Result, ensure};
use std::ffi::{CString, c_void};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// After this long without work, a helper ends and gives its memory back.
const IDLE: Duration = Duration::from_secs(180);
/// No sentence and no spoken answer is longer than this many bytes.
const LARGEST: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ears,
    Voice,
}

impl Kind {
    fn option(self) -> &'static str {
        match self {
            Self::Ears => "--ears",
            Self::Voice => "--voice",
        }
    }
}

struct Process {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
    folder: PathBuf,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Helper {
    kind: Kind,
    process: Mutex<Option<Process>>,
    used: Mutex<Option<Instant>>,
    watched: AtomicBool,
}

pub static EARS: Helper = Helper::new(Kind::Ears);
pub static VOICE: Helper = Helper::new(Kind::Voice);

impl Helper {
    const fn new(kind: Kind) -> Self {
        Self {
            kind,
            process: Mutex::new(None),
            used: Mutex::new(None),
            watched: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Process>> {
        self.process.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// It is still needed, also if there is no work at the moment.
    pub fn keep(&self) {
        *self.used.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }

    pub fn stop(&self) {
        *self.lock() = None;
    }

    /// Starts the helper if needed, gives it work and waits for the answer.
    pub fn ask(&'static self, folder: &Path, work: &[u8]) -> Result<Vec<u8>> {
        self.keep();
        if !self.watched.swap(true, SeqCst) {
            std::thread::spawn(|| self.watch());
        }
        let mut process = self.lock();
        if process.as_ref().is_some_and(|p| p.folder != folder) {
            *process = None;
        }
        let fresh = process.is_none();
        let answer = self.try_ask(&mut process, folder, work);
        if answer.is_ok() || fresh {
            if answer.is_err() {
                *process = None;
            }
            return answer;
        }
        // It may have been closed from outside. A new one gets one more chance.
        *process = None;
        let answer = self.try_ask(&mut process, folder, work);
        if answer.is_err() {
            *process = None;
        }
        answer
    }

    fn try_ask(&self, process: &mut Option<Process>, folder: &Path, work: &[u8]) -> Result<Vec<u8>> {
        let p = match process {
            Some(p) => p,
            None => process.insert(self.start(folder)?),
        };
        write(&mut p.input, work)?;
        let answer = read(&mut p.output)?.context("The speech helper stopped")?;
        self.keep();
        match answer.split_first() {
            Some((1, rest)) => Ok(rest.to_vec()),
            Some((_, why)) => anyhow::bail!("{}", String::from_utf8_lossy(why)),
            None => anyhow::bail!("The speech helper gave no answer"),
        }
    }

    fn start(&self, folder: &Path) -> Result<Process> {
        // Tests run in another program, so they say where sali.exe is.
        let program = std::env::var_os("SALI_EXE").filter(|_| cfg!(test));
        let program = program.map_or_else(std::env::current_exe, |p| Ok(p.into()))?;
        let mut child = Command::new(program)
            .arg(self.kind.option())
            .arg(folder)
            .current_dir(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("The speech helper can't be started")?;
        let input = child.stdin.take().context("The speech helper doesn't listen")?;
        let output = child.stdout.take().context("The speech helper doesn't answer")?;
        Ok(Process {
            child,
            input,
            output,
            folder: folder.into(),
        })
    }

    fn watch(&self) {
        loop {
            std::thread::sleep(Duration::from_secs(20));
            let used = *self.used.lock().unwrap_or_else(|e| e.into_inner());
            if used.is_some_and(|u| u.elapsed() > IDLE) {
                self.stop();
            }
        }
    }
}

fn write(to: &mut impl Write, data: &[u8]) -> Result<()> {
    to.write_all(&(data.len() as u32).to_le_bytes())?;
    to.write_all(data)?;
    Ok(to.flush()?)
}

/// None when the other side is gone.
fn read(from: &mut impl Read) -> Result<Option<Vec<u8>>> {
    let mut size = [0; 4];
    if from.read_exact(&mut size).is_err() {
        return Ok(None);
    }
    let size = u32::from_le_bytes(size) as usize;
    ensure!(size <= LARGEST, "The speech helper was unclear");
    let mut data = vec![0; size];
    from.read_exact(&mut data)?;
    Ok(Some(data))
}

/// The helper itself. It ends when Sali does, because then nothing more comes in.
pub fn serve(kind: &str, folder: &Path) -> Result<()> {
    full_speed();
    let (mut input, mut output) = (std::io::stdin().lock(), std::io::stdout().lock());
    let mut work: Box<dyn FnMut(&[u8]) -> Result<Vec<u8>>> = match kind {
        "--ears" => {
            let mut ears = whisper::Model::new(folder);
            Box::new(move |work| ears.answer(work))
        }
        _ => {
            let mut voice = voice_model::Model::new(folder);
            Box::new(move |work| voice.answer(work))
        }
    };
    while let Some(asked) = read(&mut input)? {
        let answer = match work(&asked) {
            Ok(answer) => [&[1], &*answer].concat(),
            Err(why) => [&[0], why.to_string().as_bytes()].concat(),
        };
        write(&mut output, &answer)?;
    }
    Ok(())
}

/// Windows moves programs without a window to the slow cores. Speech can't wait that long.
fn full_speed() {
    let how = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    // SAFETY: pointer and size belong together. Without this it only works slower.
    unsafe {
        let size = size_of_val(&how) as u32;
        let how = (&raw const how).cast();
        SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, how, size);
    }
}

/// How many threads do this work best. More than these only wait for each other.
pub fn threads(most: usize) -> i32 {
    let all = std::thread::available_parallelism().map_or(4, |n| n.get());
    (all / 2).clamp(2, most) as i32
}

/// A library from the downloads. It stays loaded until the helper ends.
pub struct Library(*mut c_void);

impl Library {
    pub fn load(file: &Path) -> Result<Self> {
        let path = crate::control::wide(&file.to_string_lossy());
        // SAFETY: the path ends with zero. Libraries that it needs are found beside it.
        let handle = unsafe {
            LoadLibraryExW(
                path.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            )
        };
        ensure!(
            !handle.is_null(),
            "{} doesn't run on this PC. It may need the Microsoft Visual C++ Redistributable (x64)",
            file.file_name().unwrap_or_default().to_string_lossy()
        );
        Ok(Self(handle))
    }

    /// # Safety
    /// `F` must be the type of the function with this name in the library.
    pub unsafe fn get<F: Copy>(&self, name: &str) -> Result<F> {
        assert_eq!(size_of::<F>(), size_of::<usize>());
        let text = CString::new(name)?;
        // SAFETY: the library is loaded, and the caller knows the type.
        unsafe {
            let found = GetProcAddress(self.0, text.as_ptr().cast());
            let found = found.with_context(|| format!("{name} is missing"))?;
            Ok(std::mem::transmute_copy(&found))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_arrive_whole() {
        let mut pipe = vec![];
        write(&mut pipe, b"one").unwrap();
        write(&mut pipe, b"").unwrap();
        let mut from = &pipe[..];
        assert_eq!(read(&mut from).unwrap().as_deref(), Some(&b"one"[..]));
        assert_eq!(read(&mut from).unwrap().as_deref(), Some(&b""[..]));
        assert_eq!(read(&mut from).unwrap(), None);
        assert!(read(&mut &[255u8, 255, 255, 255, 1][..]).is_err(), "too large");
        assert!(read(&mut &[9u8, 0, 0, 0, 1][..]).is_err(), "cut off");
    }
}
