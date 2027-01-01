//! Sending files. The sender only offers a file. Each person who accepts it then fetches it
//! over their own encrypted connection, so several people can fetch at once, nobody gets a
//! file they didn't ask for, and a broken transfer can go on where it stopped.

use super::link::Link;
use super::*;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::AtomicU64;

pub const MOST_FILES: usize = 20;
/// People who can fetch from this PC at the same time. Others wait for their turn.
const MOST_UPLOADS: usize = 8;
const BLOCK: usize = 1 << 20;
const LONGEST_FILE_NAME: usize = 150;
/// A slow disk may keep the other side waiting for this long.
const PATIENCE: u64 = 30;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Progressing {
    /// Nobody decided yet. Also the state of files you send.
    Offered,
    Getting,
    Saved,
    Declined,
    Failed(String),
}

/// A file in a chat.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shared {
    pub name: String,
    pub size: u64,
    /// The file you send, or where a received one was saved.
    pub path: Option<PathBuf>,
    /// When your file was last changed. People must get what you offered.
    changed: u64,
    pub state: Progressing,
    /// Who may fetch your file, who has it, and who doesn't want it.
    pub to: Vec<Key>,
    pub got: Vec<Key>,
    pub declined: Vec<Key>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Offer {
    pub name: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Fetch {
    pub id: String,
    /// Bytes that are already here.
    pub from: u64,
}

#[derive(PartialEq, Serialize, Deserialize)]
pub(super) enum Ready {
    Now,
    Wait,
    Gone,
}

/// A transfer that is running.
pub struct Progress {
    pub done: AtomicU64,
    before: u64,
    started: Instant,
    stop: AtomicBool,
}

impl Progress {
    fn new(before: u64) -> Self {
        Self {
            done: AtomicU64::new(before),
            before,
            started: Instant::now(),
            stop: AtomicBool::new(false),
        }
    }

    /// Bytes per second so far.
    pub fn speed(&self) -> u64 {
        let moved = self.done.load(SeqCst) - self.before;
        (moved as f64 / self.started.elapsed().as_secs_f64().max(0.1)) as u64
    }
}

/// Counts one more, until it is dropped.
struct Turn<'a>(&'a AtomicUsize);

impl<'a> Turn<'a> {
    fn take(count: &'a AtomicUsize, most: usize) -> Option<Self> {
        let turn = Self(count);
        (count.fetch_add(1, SeqCst) < most).then_some(turn)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
    }
}

fn last_change(file: &std::fs::Metadata) -> u64 {
    let time = file.modified().unwrap_or(std::time::UNIX_EPOCH);
    let since = time.duration_since(std::time::UNIX_EPOCH);
    since.unwrap_or_default().as_nanos() as u64
}

/// A name from another PC, made safe to save: no folders and nothing special to Windows.
pub(super) fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = clean(name, 1000, false).replace(['<', '>', ':', '"', '|', '?', '*'], "_");
    let name = name.trim_end_matches(['.', ' ']).trim_start();
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) if end.chars().count() <= 12 => (stem, format!(".{end}")),
        _ => (name, String::new()),
    };
    let room = LONGEST_FILE_NAME - end.chars().count();
    let stem: String = stem.chars().take(room).collect();
    // Windows treats these as devices, whatever follows the first dot.
    let device = name.split('.').next().unwrap_or_default().trim_end();
    let device = device.to_uppercase();
    let numbered = device.chars().count() == 4
        && (device.starts_with("COM") || device.starts_with("LPT"))
        && !device.ends_with(|c: char| c.is_ascii_alphabetic());
    let special = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&device.as_str());
    match stem.is_empty() && end.is_empty() {
        true => "file".into(),
        false if special || numbered => format!("_{stem}{end}"),
        false => format!("{stem}{end}"),
    }
}

/// Makes an empty file with a name that is still free, such as "photo (2).jpg".
fn reserve(folder: &Path, name: &str) -> Result<PathBuf> {
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) => (stem, format!(".{end}")),
        None => (name, String::new()),
    };
    for n in 1..10_000 {
        let path = match n {
            1 => folder.join(name),
            _ => folder.join(format!("{stem} ({n}){end}")),
        };
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    bail!("No free file name")
}

impl State {
    /// A file that somebody offered you.
    fn offered(&mut self, to: To, from: Key, id: &str) -> Option<&mut Shared> {
        let messages = &mut self.chat_mut(to)?.messages;
        let found = messages.iter_mut().rev();
        let mut found = found.filter(|m| m.from == Some(from) && m.id == id);
        found.next()?.file.as_mut()
    }

    /// Your file `id`, if you offered it to this person.
    fn sharing(&mut self, with: Key, id: &str) -> Option<&mut Shared> {
        [To::Person(with), To::Everyone]
            .into_iter()
            .find(|to| self.chat_mut(*to).is_some_and(|c| c.find(id).is_some()))
            .and_then(|to| self.chat_mut(to)?.find(id)?.file.as_mut())
            .filter(|f| f.to.contains(&with))
    }
}

impl Lan {
    /// Offers files. Nothing leaves this PC until somebody accepts.
    pub fn send_files(&self, to: To, paths: &[PathBuf]) -> Result<()> {
        ensure!(!paths.is_empty(), "Choose a file first");
        ensure!(
            paths.len() <= MOST_FILES,
            "Send up to {MOST_FILES} files at once"
        );
        let mut files = vec![];
        for path in paths {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let about = std::fs::metadata(path).with_context(|| format!("Can't read {name}"))?;
            ensure!(
                about.is_file(),
                "{name} is a folder. Zip it first, then send the zip file"
            );
            files.push(Shared {
                name: safe_name(&name),
                size: about.len(),
                path: Some(std::path::absolute(path)?),
                changed: last_change(&about),
                state: Progressing::Offered,
                to: vec![],
                got: vec![],
                declined: vec![],
            });
        }
        for file in files {
            self.add(to, file.name.clone(), Some(file))?;
        }
        Ok(())
    }

    pub fn progress(&self, id: &str, who: Key) -> Option<Arc<Progress>> {
        self.0
            .active
            .lock()
            .unwrap()
            .get(&(id.into(), who))
            .cloned()
    }

    /// Stops one transfer. What has arrived is kept, to go on from there.
    pub fn stop_file(&self, id: &str, who: Key) {
        if let Some(p) = self.progress(id, who) {
            p.stop.store(true, SeqCst);
        }
    }

    /// Nobody can fetch this file any more.
    pub fn stop_sharing(&self, to: To, id: &str) {
        let who = self.change(|s| {
            let file = s.chat_mut(to)?.find(id)?.file.as_mut()?;
            Some(std::mem::take(&mut file.to))
        });
        for key in who.into_iter().flatten() {
            self.stop_file(id, key);
        }
    }

    pub fn decline(&self, to: To, from: Key, id: &str) {
        self.change(|s| {
            if let Some(file) = s.offered(to, from, id) {
                file.state = Progressing::Declined;
            }
        });
        let _ = std::fs::remove_file(self.part(from, id));
        let session = self.0.session.lock().unwrap().clone();
        let at = self.address(from);
        if let (Some(session), Some(at)) = (session, at) {
            let (lan, id) = (self.clone(), id.to_string());
            std::thread::spawn(move || {
                let mut wire = lan.wire(&session, false);
                wire.declined = Some(id);
                let _ = lan.talk(&session, from, at, &wire);
            });
        }
    }

    /// Fetches a file you were offered, or goes on with it.
    pub fn accept(&self, to: To, from: Key, id: &str) {
        let Some(session) = self.0.session.lock().unwrap().clone() else {
            return;
        };
        let key = (id.to_string(), from);
        let part = self.part(from, id);
        let before = std::fs::metadata(&part).map_or(0, |m| m.len());
        let progress = Arc::new(Progress::new(before));
        {
            let mut active = self.0.active.lock().unwrap();
            if active.contains_key(&key) {
                return;
            }
            active.insert(key.clone(), progress.clone());
        }
        let set = |lan: &Lan, state: Progressing, path: Option<PathBuf>| {
            lan.change(|s| {
                if let Some(file) = s.offered(to, from, &key.0) {
                    file.state = state;
                    file.path = path;
                }
            });
        };
        set(self, Progressing::Getting, None);
        let lan = self.clone();
        let key = key.clone();
        std::thread::spawn(move || {
            let result = lan.fetch(&session, to, from, &key.0, &part, &progress);
            lan.0.active.lock().unwrap().remove(&key);
            let (state, path) = match result {
                Ok(path) => (Progressing::Saved, Some(path)),
                Err(_) if progress.stop.load(SeqCst) => {
                    (Progressing::Failed("Stopped".into()), None)
                }
                Err(e) => (Progressing::Failed(e.to_string()), None),
            };
            lan.change(|s| {
                if let Some(file) = s.offered(to, from, &key.0) {
                    // Declined while it was ending: leave it at that.
                    if file.state == Progressing::Getting {
                        file.state = state;
                        file.path = path;
                    }
                }
            });
        });
    }

    /// Where an unfinished file waits. The sender's key keeps equal ids apart.
    pub(super) fn part(&self, from: Key, id: &str) -> PathBuf {
        let name = format!("{}-{id}.sali-part", hex(&from.0[..8]));
        self.0.config.downloads.join(name)
    }

    fn fetch(
        &self,
        session: &Session,
        to: To,
        from: Key,
        id: &str,
        part: &Path,
        progress: &Progress,
    ) -> Result<PathBuf> {
        let (name, size) = {
            let mut state = self.state();
            let file = state.offered(to, from, id).context("This file is gone")?;
            (file.name.clone(), file.size)
        };
        let folder = &self.0.config.downloads;
        std::fs::create_dir_all(folder).context("The Downloads folder can't be used")?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(part)
            .context("The Downloads folder can't be used")?;
        let have = file.metadata()?.len();
        ensure!(have <= size, "The unfinished file is damaged. Decline it");
        if let Some(free) = crate::shell::free_space(folder) {
            let need = crate::format::bytes(size - have);
            ensure!(free > size - have, "Not enough disk space. It needs {need}");
        }
        crate::shell::mark_as_received(part);
        let stopped = || progress.stop.load(SeqCst) || session.stop.load(SeqCst);

        let mut link = loop {
            let at = self.address(from).context("This person is offline")?;
            let mut wire = self.wire(session, false);
            wire.fetch = Some(Fetch {
                id: id.into(),
                from: have,
            });
            let (link, reply) = self
                .talk(session, from, at, &wire)
                .context("This person can't be reached")?;
            match reply.ready {
                Some(Ready::Now) => break link,
                Some(Ready::Wait) => {}
                _ => bail!("The sender no longer shares this file"),
            }
            ensure!(!stopped(), "Stopped");
            std::thread::sleep(Duration::from_secs(1));
        };
        link.patience(PATIENCE)?;
        let mut done = have;
        let mut block = vec![];
        {
            let mut out = BufWriter::with_capacity(BLOCK, &mut file);
            while done < size {
                ensure!(!stopped(), "Stopped");
                link.receive_into(&mut block)
                    .context("The connection broke")?;
                done += block.len() as u64;
                ensure!(!block.is_empty() && done <= size, "The file was damaged");
                out.write_all(&block).context("The file can't be saved")?;
                progress.done.store(done, SeqCst);
            }
            out.flush().context("The file can't be saved")?;
        }
        file.sync_all().context("The file can't be saved")?;
        drop(file);
        let path = reserve(folder, &name)?;
        std::fs::rename(part, &path).context("The file can't be saved")?;
        let _ = link.send(b"saved");
        Ok(path)
    }

    /// Hands a file to someone it was offered to.
    pub(super) fn serve(
        &self,
        session: &Session,
        link: &mut Link<TcpStream>,
        who: Key,
        fetch: Fetch,
    ) -> Result<()> {
        let mut wire = self.wire(session, false);
        let turn = Turn::take(&session.uploads, MOST_UPLOADS);
        let found = self
            .state()
            .sharing(who, &fetch.id)
            .and_then(|f| Some((f.path.clone()?, f.size, f.changed)));
        let open = found.and_then(|(path, size, changed)| {
            let mut file = File::open(path).ok()?;
            let about = file.metadata().ok()?;
            let same = about.len() == size && last_change(&about) == changed;
            (same && fetch.from <= size).then_some(())?;
            file.seek(SeekFrom::Start(fetch.from)).ok()?;
            Some((file, size))
        });
        wire.ready = Some(match (&open, &turn) {
            (None, _) => Ready::Gone,
            (_, None) => Ready::Wait,
            _ => Ready::Now,
        });
        link.send(&serde_json::to_vec(&wire)?)?;
        let (Some((mut file, size)), Some(_turn)) = (open, turn) else {
            return Ok(());
        };

        link.patience(PATIENCE)?;
        let key = (fetch.id.clone(), who);
        let progress = Arc::new(Progress::new(fetch.from));
        let active = &self.0.active;
        active.lock().unwrap().insert(key.clone(), progress.clone());
        let mut stream = || -> Result<()> {
            let mut block = vec![0; BLOCK];
            let mut left = size - fetch.from;
            while left > 0 {
                let stopped = progress.stop.load(SeqCst) || session.stop.load(SeqCst);
                ensure!(!stopped, "stopped");
                let n = left.min(BLOCK as u64) as usize;
                file.read_exact(&mut block[..n])?;
                link.send_all(&block[..n])?;
                left -= n as u64;
                progress.done.store(size - left, SeqCst);
            }
            // A slow disk may still have much to write.
            link.patience(PATIENCE * 6)?;
            ensure!(link.receive()? == b"saved", "not saved");
            Ok(())
        };
        let result = stream();
        active.lock().unwrap().remove(&key);
        if result.is_ok() {
            self.change(|s| {
                if let Some(file) = s.sharing(who, &fetch.id) {
                    file.declined.retain(|k| *k != who);
                    if !file.got.contains(&who) {
                        file.got.push(who);
                    }
                }
            });
        }
        (self.0.wake)();
        result
    }

    pub(super) fn note_decline(&self, who: Key, id: &str) {
        self.change(|s| {
            if let Some(file) = s.sharing(who, id)
                && !file.declined.contains(&who)
            {
                file.declined.push(who);
            }
        });
    }
}

impl Offer {
    /// The offer as it appears in the chat.
    pub fn received(self) -> Shared {
        Shared {
            name: safe_name(&self.name),
            size: self.size,
            path: None,
            changed: 0,
            state: Progressing::Offered,
            to: vec![],
            got: vec![],
            declined: vec![],
        }
    }
}

impl Shared {
    /// Nothing is running after a restart.
    pub(super) fn settle(&mut self) {
        if self.state == Progressing::Getting {
            self.state = Progressing::Failed("Stopped".into());
        }
    }
}
