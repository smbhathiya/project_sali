//! Encrypted chat with other people on the local network who also run Sali.
//!
//! Each PC has one secret key, and its public half is the person's identity. PCs announce only
//! that key and a port. Names and messages travel over encrypted connections, straight from
//! one PC to the other. A message to everyone is sent to each person separately.

mod door;
mod files;
mod link;
mod look;

use crate::clock::local_time;
use crate::vault;
use anyhow::{Context, Result, bail, ensure};
use files::{Fetch, Offer, Ready};
pub use files::{MOST_FILES, Progress, Progressing, Shared};
use link::Link;
pub use look::{Look, PHOTO, Photo, initials};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const LONGEST_NAME: usize = 32;
pub const LONGEST_TEXT: usize = 4000;
const PORT: u16 = 47853;
const HELLO: &[u8; 5] = b"SALI1";
/// Messages kept in each chat.
const KEPT: usize = 500;
const MOST_PEOPLE: usize = 200;
const MOST_CALLS: usize = 32;
/// Messages one person may send us in ten seconds.
const BURST: usize = 30;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Key([u8; 32]);

impl TryFrom<&[u8]> for Key {
    type Error = anyhow::Error;
    fn try_from(bytes: &[u8]) -> Result<Self> {
        Ok(Self(bytes.try_into()?))
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        hex(&key.0)
    }
}

impl TryFrom<String> for Key {
    type Error = anyhow::Error;
    fn try_from(text: String) -> Result<Self> {
        ensure!(text.len() == 64 && text.is_ascii(), "not a key");
        let mut key = [0; 32];
        for (i, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)?;
        }
        Ok(Self(key))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Everyone,
    Person(Key),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    /// `None` for your own messages.
    pub from: Option<Key>,
    /// The sender's name at that time.
    pub name: String,
    pub text: String,
    pub when: String,
    /// People it was sent to, and those it hasn't reached yet or couldn't reach.
    pub sent_to: usize,
    pub waiting: Vec<Key>,
    pub missing: Vec<Key>,
    #[serde(default)]
    pub file: Option<Shared>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Chat {
    pub messages: VecDeque<Message>,
    pub unread: usize,
}

impl Chat {
    fn add(&mut self, message: Message) {
        self.messages.push_back(message);
        while self.messages.len() > KEPT {
            self.messages.pop_front();
        }
    }

    fn find(&mut self, id: &str) -> Option<&mut Message> {
        let mine = |m: &&mut Message| m.from.is_none() && m.id == id;
        self.messages.iter_mut().rev().find(mine)
    }
}

struct Online {
    at: SocketAddr,
    seen: Instant,
}

#[derive(Serialize, Deserialize)]
pub struct Person {
    pub key: Key,
    pub name: String,
    /// You compared the safety code with this person.
    pub checked: bool,
    pub blocked: bool,
    #[serde(default)]
    pub look: Look,
    pub chat: Chat,
    #[serde(skip)]
    online: Option<Online>,
}

impl Person {
    pub fn online(&self) -> bool {
        self.online.is_some()
    }

    /// Somebody who left without a single message is not worth a place in the list. They may
    /// have installed Sali again, and then they are a new person here.
    pub fn is_shown(&self) -> bool {
        self.online() || self.blocked || self.checked || !self.chat.messages.is_empty()
    }
}

#[derive(Serialize, Deserialize)]
pub struct State {
    secret: Key,
    pub public: Key,
    pub on: bool,
    /// You used chat before, so being off means that you are offline for now.
    #[serde(default)]
    joined: bool,
    /// Empty until you choose one.
    pub name: String,
    #[serde(default)]
    pub look: Look,
    pub people: Vec<Person>,
    pub everyone: Chat,
    #[serde(skip)]
    pub problem: Option<String>,
}

impl State {
    /// Chat was never turned on here, so there is nothing to show yet.
    pub fn is_new(&self) -> bool {
        !self.on && !self.joined && self.people.is_empty()
    }

    pub fn person(&self, key: Key) -> Option<&Person> {
        self.people.iter().find(|p| p.key == key)
    }

    fn person_mut(&mut self, key: Key) -> Option<&mut Person> {
        self.people.iter_mut().find(|p| p.key == key)
    }

    fn chat_mut(&mut self, to: To) -> Option<&mut Chat> {
        match to {
            To::Everyone => Some(&mut self.everyone),
            To::Person(key) => self.person_mut(key).map(|p| &mut p.chat),
        }
    }

    pub fn unread(&self) -> usize {
        let people = self.people.iter().filter(|p| !p.blocked);
        self.everyone.unread + people.map(|p| p.chat.unread).sum::<usize>()
    }

    /// Someone you already know uses this name on another PC: it may be a person pretending.
    pub fn name_is_taken(&self, person: &Person) -> bool {
        self.people.iter().any(|p| {
            p.key != person.key
                && p.name.to_lowercase() == person.name.to_lowercase()
                && (p.checked || !p.chat.messages.is_empty())
        })
    }

    /// Both people see the same 60 digits, unless somebody sits between them.
    pub fn safety_code(&self, other: Key) -> String {
        let mut keys = [self.public, other];
        keys.sort();
        let mut groups = vec![];
        for key in keys {
            let hash = Sha256::new()
                .chain_update(b"sali-safety-code")
                .chain_update(key.0)
                .finalize();
            for part in hash[..24].chunks(4) {
                let number = u32::from_be_bytes([part[0], part[1], part[2], part[3]]);
                groups.push(format!("{:05}", number % 100_000));
            }
        }
        let rows: Vec<_> = groups.chunks(4).map(|row| row.join("  ")).collect();
        rows.join("\n")
    }

    /// Finds or adds the person behind a proven key, and notes their name and address.
    fn meet(&mut self, key: Key, name: &str, look: Option<Look>, at: SocketAddr) -> Result<()> {
        let i = match self.people.iter().position(|p| p.key == key) {
            Some(i) => i,
            None => {
                ensure!(self.people.len() < MOST_PEOPLE, "too many people");
                self.people.push(Person {
                    key,
                    name: String::new(),
                    checked: false,
                    blocked: false,
                    look: Look::default(),
                    chat: Chat::default(),
                    online: None,
                });
                self.people.len() - 1
            }
        };
        let person = &mut self.people[i];
        person.name = name.into();
        if let Some(look) = look {
            person.look = look;
        }
        person.online = Some(Online {
            at,
            seen: Instant::now(),
        });
        Ok(())
    }
}

/// What one PC tells the other, always encrypted.
#[derive(Serialize, Deserialize)]
struct Wire {
    name: String,
    /// Where this PC takes calls.
    port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<WireMessage>,
    /// How the sender looks. It can be large, so it only goes with a greeting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    look: Option<Look>,
    /// Asks for a file, and the answer to that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fetch: Option<Fetch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ready: Option<Ready>,
    /// A file this person doesn't want.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    declined: Option<String>,
    /// This person goes offline now. Older versions ignore it, and notice the silence.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    leaving: bool,
    /// Nobody called the sender yet: please do, to see whether it works. Older versions ignore
    /// this and everything below.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    call_me: bool,
    /// This connection stays open, for somebody who can't be called. See `door`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    line: bool,
    /// On a line: call back, and say this word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ring: Option<String>,
    /// The word, from the one who was rung.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    answers: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct WireMessage {
    id: String,
    everyone: bool,
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<Offer>,
}

/// Removes characters that could hide or reorder text.
fn clean(text: &str, longest: usize, lines: bool) -> String {
    let fine = |c: &char| {
        let reorders = matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}');
        !reorders && (!c.is_control() || lines && *c == '\n')
    };
    let text: String = text.chars().filter(fine).collect();
    text.trim().chars().take(longest).collect()
}

fn nearby(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() || ip.is_loopback())
}

/// The broadcast address of every network this PC is on.
fn networks() -> Vec<SocketAddr> {
    let Ok(networks) = sysinfo::Networks::new_with_refreshed_list() else {
        return vec![];
    };
    let all = networks.values().flat_map(|n| n.ip_networks());
    let mut found: Vec<_> = all
        .filter_map(|n| broadcast(n.addr, n.prefix))
        .map(|ip| SocketAddr::new(ip.into(), PORT))
        .collect();
    found.sort();
    found.dedup();
    found
}

fn broadcast(ip: IpAddr, prefix: u8) -> Option<Ipv4Addr> {
    match ip {
        IpAddr::V4(ip) if nearby(ip.into()) && !ip.is_loopback() && (1..31).contains(&prefix) => {
            Some(Ipv4Addr::from_bits(ip.to_bits() | (u32::MAX >> prefix)))
        }
        _ => None,
    }
}

pub struct Config {
    ip: Ipv4Addr,
    port: u16,
    targets: fn() -> Vec<SocketAddr>,
    /// How often this PC announces itself.
    every: Duration,
    /// Where received files go.
    downloads: PathBuf,
    /// As if a firewall refused every call.
    #[cfg(test)]
    shut: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ip: Ipv4Addr::UNSPECIFIED,
            port: PORT,
            targets: networks,
            every: Duration::from_secs(5),
            downloads: crate::shell::downloads().unwrap_or_default().join("Sali"),
            #[cfg(test)]
            shut: false,
        }
    }
}

type Job = (To, WireMessage);

/// Everything that runs while chat is on.
struct Session {
    stop: AtomicBool,
    port: u16,
    calls: AtomicUsize,
    uploads: AtomicUsize,
    greeting: Mutex<HashSet<Key>>,
    queues: Mutex<HashMap<Key, Sender<Job>>>,
    recent: Mutex<HashMap<Key, VecDeque<Instant>>>,
    doors: door::Doors,
}

struct Inner {
    state: Mutex<State>,
    /// How often something changed.
    changes: AtomicUsize,
    /// Which of those changes is on the disk. Locked while writing.
    saved: Mutex<usize>,
    session: Mutex<Option<Arc<Session>>>,
    file: PathBuf,
    config: Config,
    /// Running transfers, by message and person.
    active: Mutex<HashMap<(String, Key), Arc<Progress>>>,
    wake: Box<dyn Fn() + Send + Sync>,
}

#[derive(Clone)]
pub struct Lan(Arc<Inner>);

impl Lan {
    /// Loads the saved chats, and goes online again if chat was on.
    pub fn open(
        file: PathBuf,
        config: Config,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        let state = match vault::read(&file).context("Your saved chats can't be opened")? {
            Some(data) => {
                let mut state: State = serde_json::from_slice(&data)?;
                state.give_up_waiting();
                state.people.retain(Person::is_shown);
                state
            }
            None => {
                let (secret, public) = link::new_keys()?;
                State {
                    secret,
                    public,
                    on: false,
                    joined: false,
                    name: String::new(),
                    look: Look::default(),
                    people: vec![],
                    everyone: Chat::default(),
                    problem: None,
                }
            }
        };
        let (on, name) = (state.on, state.name.clone());
        let lan = Self(Arc::new(Inner {
            state: Mutex::new(state),
            changes: AtomicUsize::new(0),
            saved: Mutex::new(0),
            session: Mutex::new(None),
            file,
            config,
            active: Default::default(),
            wake: Box::new(wake),
        }));
        if on {
            lan.start(&name);
        }
        Ok(lan)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap()
    }

    /// Look at everything. Don't call other methods from inside.
    pub fn read<R>(&self, look: impl FnOnce(&State) -> R) -> R {
        look(&self.state())
    }

    /// Change something, save it and redraw.
    /// Changes something, and returns when it is on the disk. A disk can take long, so nobody
    /// who only wants to look has to wait for it.
    fn change<R>(&self, edit: impl FnOnce(&mut State) -> R) -> R {
        let mut state = self.state();
        let result = edit(&mut state);
        let data = serde_json::to_vec(&*state);
        let number = self.0.changes.fetch_add(1, SeqCst) + 1;
        drop(state);
        let mut saved = self.0.saved.lock().unwrap();
        // Somebody who came later may have written this change with their own.
        if *saved < number {
            match data.map_err(Into::into).and_then(|d| vault::write(&self.0.file, &d)) {
                Ok(()) => *saved = number,
                Err(e) => self.state().problem = Some(format!("Your chats couldn't be saved: {e}")),
            }
        }
        drop(saved);
        (self.0.wake)();
        result
    }

    pub fn start(&self, name: &str) {
        let name = clean(name, LONGEST_NAME, false);
        if name.is_empty() {
            return;
        }
        self.end_session();
        let started = self.begin_session();
        self.change(|s| {
            s.name = name;
            s.on = started.is_ok();
            s.joined |= s.on;
            s.problem = started
                .err()
                .map(|e| format!("Chat couldn't start on this network: {e}"));
        });
    }

    /// Changes your name and icon, and shows them to everybody who is online.
    pub fn set_profile(&self, name: &str, look: Look) {
        let name = clean(name, LONGEST_NAME, false);
        if name.is_empty() {
            return;
        }
        let online: Vec<_> = self.change(|s| {
            s.name = name;
            s.look = look;
            let people = s.people.iter().filter(|p| !p.blocked);
            people
                .filter_map(|p| Some((p.key, p.online.as_ref()?.at)))
                .collect()
        });
        let Some(session) = self.0.session.lock().unwrap().clone() else {
            return;
        };
        let lan = self.clone();
        std::thread::spawn(move || {
            for (key, at) in online {
                let _ = lan.call(&session, key, at, None);
            }
        });
    }

    /// Goes offline: nobody sees you, and nothing is sent or received. Your chats stay.
    pub fn stop(&self) {
        let session = self.end_session();
        let online = self.change(|s| {
            s.on = false;
            s.give_up_waiting();
            let mut online = vec![];
            for p in &mut s.people {
                if let Some(was) = p.online.take()
                    && !p.blocked
                {
                    online.push((p.key, was.at));
                }
            }
            online
        });
        // Tell them, so that they don't see you as online until they notice the silence.
        let Some(session) = session else { return };
        for (key, at) in online {
            let (lan, session) = (self.clone(), session.clone());
            std::thread::spawn(move || {
                let mut wire = lan.wire(&session, false);
                wire.leaving = true;
                let _ = lan.talk(&session, key, at, &wire);
            });
        }
    }

    fn end_session(&self) -> Option<Arc<Session>> {
        let old = self.0.session.lock().unwrap().take()?;
        old.stop.store(true, SeqCst);
        Some(old)
    }

    fn begin_session(&self) -> Result<()> {
        let config = &self.0.config;
        let listener = TcpListener::bind((config.ip, 0))?;
        listener.set_nonblocking(true)?;
        // A session that just ended may hold the port for a moment.
        let mut tries = 0;
        let socket = loop {
            match UdpSocket::bind((config.ip, config.port)) {
                Ok(socket) => break socket,
                Err(_) if tries < 15 => tries += 1,
                Err(e) => return Err(e.into()),
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        socket.set_broadcast(true)?;
        socket.set_read_timeout(Some(Duration::from_millis(300)))?;
        let session = Arc::new(Session {
            stop: AtomicBool::new(false),
            port: listener.local_addr()?.port(),
            calls: AtomicUsize::new(0),
            uploads: AtomicUsize::new(0),
            greeting: Default::default(),
            queues: Default::default(),
            recent: Default::default(),
            doors: Default::default(),
        });
        *self.0.session.lock().unwrap() = Some(session.clone());
        let (lan, s) = (self.clone(), session.clone());
        std::thread::spawn(move || lan.take_calls(&s, listener));
        let lan = self.clone();
        std::thread::spawn(move || lan.look_around(&session, socket));
        Ok(())
    }

    /// Announce this PC, and notice others who do.
    fn look_around(&self, session: &Arc<Session>, socket: UdpSocket) {
        let mut hello = HELLO.to_vec();
        hello.extend(self.state().public.0);
        hello.extend(session.port.to_be_bytes());
        let every = self.0.config.every;
        let mut announced: Option<Instant> = None;
        let mut answered: HashMap<IpAddr, Instant> = HashMap::new();
        let mut buffer = [0; 64];
        while !session.stop.load(SeqCst) {
            if announced.is_none_or(|t| t.elapsed() >= every) {
                for target in (self.0.config.targets)() {
                    let _ = socket.send_to(&hello, target);
                }
                announced = Some(Instant::now());
                self.forget_silent(session, every * 2, every * 3 + Duration::from_secs(1));
            }
            let Ok((length, from)) = socket.recv_from(&mut buffer) else {
                continue;
            };
            if length != hello.len() || &buffer[..5] != HELLO || !nearby(from.ip()) {
                continue;
            }
            let key = Key(buffer[5..37].try_into().unwrap());
            // Also straight back to them: a firewall that stops announcements lets answers in.
            if answered.get(&from.ip()).is_none_or(|t| t.elapsed() >= every * 4 / 5) {
                answered.retain(|_, t| t.elapsed() < every);
                if answered.len() < MOST_PEOPLE {
                    answered.insert(from.ip(), Instant::now());
                    let _ = socket.send_to(&hello, from);
                }
            }
            let port = u16::from_be_bytes([buffer[37], buffer[38]]);
            self.noticed(session, key, SocketAddr::new(from.ip(), port));
        }
    }

    /// Asks those who are silent for a while. Their announcements may only not get here.
    fn forget_silent(&self, session: &Arc<Session>, ask: Duration, limit: Duration) {
        let mut gone = false;
        let mut silent = vec![];
        for p in &mut self.state().people {
            if p.online.as_ref().is_some_and(|o| o.seen.elapsed() > limit) {
                p.online = None;
                gone = true;
            } else if let Some(o) = p.online.as_ref().filter(|o| o.seen.elapsed() > ask) {
                silent.push((p.key, o.at));
            }
        }
        for (key, at) in silent {
            self.greet(session, key, at);
        }
        if gone {
            (self.0.wake)();
        }
    }

    /// An announcement proves nothing, so a new address counts only after an encrypted hello.
    fn noticed(&self, session: &Arc<Session>, key: Key, at: SocketAddr) {
        {
            let mut state = self.state();
            if key == state.public {
                return;
            }
            if let Some(person) = state.person_mut(key) {
                if person.blocked {
                    return;
                }
                if let Some(online) = &mut person.online {
                    if online.at == at {
                        online.seen = Instant::now();
                    }
                    return;
                }
            }
        }
        self.greet(session, key, at);
    }

    /// Says hello in the background.
    fn greet(&self, session: &Arc<Session>, key: Key, at: SocketAddr) {
        let mut greeting = session.greeting.lock().unwrap();
        if greeting.len() >= 16 || !greeting.insert(key) {
            return;
        }
        drop(greeting);
        let (lan, session) = (self.clone(), session.clone());
        std::thread::spawn(move || {
            let _ = lan.call(&session, key, at, None);
            session.greeting.lock().unwrap().remove(&key);
        });
    }

    /// What every connection starts with.
    fn wire(&self, session: &Session, greeting: bool) -> Wire {
        let state = self.state();
        Wire {
            name: state.name.clone(),
            port: session.port,
            message: None,
            look: greeting.then(|| state.look.clone()),
            fetch: None,
            ready: None,
            declined: None,
            leaving: false,
            call_me: false,
            line: false,
            ring: None,
            answers: None,
        }
    }

    fn address(&self, key: Key) -> Option<SocketAddr> {
        let state = self.state();
        let person = state.person(key).filter(|p| !p.blocked)?;
        Some(person.online.as_ref()?.at)
    }

    /// Connects to a person, makes sure it is them, and exchanges one message each way.
    fn talk(
        &self,
        session: &Session,
        key: Key,
        at: SocketAddr,
        wire: &Wire,
    ) -> Result<(Link<TcpStream>, Wire)> {
        let important = wire.message.is_some() || wire.fetch.is_some() || wire.declined.is_some();
        let mut link = self.dial(session, key, at, important)?;
        ensure!(link.peer == key, "somebody else answered");
        link.send(&serde_json::to_vec(wire)?)?;
        let mut reply: Wire = serde_json::from_slice(&link.receive()?)?;
        let name = clean(&reply.name, LONGEST_NAME, false);
        ensure!(!name.is_empty(), "no name");
        if !session.stop.load(SeqCst) {
            let look = reply.look.take();
            self.met(session, key, &name, look, at)?;
        }
        Ok((link, reply))
    }

    /// Notes that a person is here. Saves only if there is something new about them.
    fn met(&self, session: &Session, key: Key, name: &str, look: Option<Look>, at: SocketAddr) -> Result<()> {
        ensure!(!session.doors.is_gone(key, at.port()), "already gone");
        let mut state = self.state();
        let same = |p: &Person| p.name == name && look.as_ref().is_none_or(|l| *l == p.look);
        if state.person(key).is_some_and(same) {
            state.meet(key, name, None, at)?;
            drop(state);
            (self.0.wake)();
            return Ok(());
        }
        drop(state);
        self.change(|s| s.meet(key, name, look, at))
    }

    /// Somebody you know just showed that they are still here.
    fn is_here(&self, session: &Session, key: Key, at: SocketAddr) {
        if session.doors.is_gone(key, at.port()) {
            return;
        }
        let mut state = self.state();
        let Some(person) = state.person_mut(key).filter(|p| !p.blocked) else { return };
        let new = person.online.is_none();
        person.online = Some(Online { at, seen: Instant::now() });
        drop(state);
        if new {
            (self.0.wake)();
        }
    }

    /// Hands over a message, or only says hello.
    fn call(
        &self,
        session: &Arc<Session>,
        key: Key,
        at: SocketAddr,
        message: Option<WireMessage>,
    ) -> Result<()> {
        let mut wire = self.wire(session, message.is_none());
        wire.message = message;
        wire.call_me = !session.doors.can_call_us(key);
        self.talk(session, key, at, &wire)?;
        self.watch_door(session, key);
        Ok(())
    }

    fn take_calls(&self, session: &Arc<Session>, listener: TcpListener) {
        while !session.stop.load(SeqCst) {
            let Ok((stream, from)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(60));
                continue;
            };
            #[cfg(test)]
            if self.0.config.shut {
                continue;
            }
            if !nearby(from.ip()) || session.calls.load(SeqCst) >= MOST_CALLS {
                continue;
            }
            session.calls.fetch_add(1, SeqCst);
            let (lan, session) = (self.clone(), session.clone());
            std::thread::spawn(move || {
                let _ = lan.answer(&session, stream, from.ip());
                session.calls.fetch_sub(1, SeqCst);
            });
        }
    }

    fn answer(&self, session: &Arc<Session>, stream: TcpStream, from: IpAddr) -> Result<()> {
        stream.set_nonblocking(false)?;
        patient(&stream)?;
        let secret = self.state().secret;
        let link = Link::open(stream, &secret, false)?;
        session.doors.called_us(link.peer);
        self.hear(session, link, from)
    }

    /// Takes what the other side says, and replies.
    fn hear(&self, session: &Arc<Session>, mut link: Link<TcpStream>, from: IpAddr) -> Result<()> {
        let key = link.peer;
        let mut wire: Wire = serde_json::from_slice(&link.receive()?)?;
        let name = clean(&wire.name, LONGEST_NAME, false);
        ensure!(!name.is_empty(), "no name");
        {
            let state = self.state();
            let blocked = state.person(key).is_some_and(|p| p.blocked);
            ensure!(key != state.public && !blocked, "not welcome");
        }
        if wire.leaving {
            self.left(session, key, wire.port);
            return link.send(&serde_json::to_vec(&self.wire(session, false))?);
        }
        if let Some(word) = &wire.answers {
            return session.doors.bring(word, link);
        }
        let hello = wire.look.is_some();
        if wire.message.is_some() || wire.declined.is_some() {
            self.slow_down(session, key)?;
        }
        ensure!(!session.stop.load(SeqCst), "chat is off");
        let at = SocketAddr::new(from, wire.port);
        self.met(session, key, &name, wire.look.take(), at)?;
        if wire.line {
            // It may stay for hours, so it takes no place from the others.
            session.calls.fetch_sub(1, SeqCst);
            let result = self.hold_line(session, &mut link, at);
            session.calls.fetch_add(1, SeqCst);
            return result;
        }
        if wire.call_me {
            self.greet(session, key, at);
        }
        let add = |message: WireMessage| self.change(|s| {
            let text = clean(&message.text, LONGEST_TEXT, true);
            // The id becomes part of a file's name.
            let plain = message.id.bytes().all(|b| b.is_ascii_alphanumeric());
            ensure!(!text.is_empty(), "empty");
            ensure!(plain && (1..=64).contains(&message.id.len()), "bad id");
            let to = if message.everyone {
                To::Everyone
            } else {
                To::Person(key)
            };
            let chat = s.chat_mut(to).context("no chat")?;
            // Sent again because our answer got lost: once is enough.
            let known = |m: &Message| m.from == Some(key) && m.id == message.id;
            if !chat.messages.iter().any(known) {
                chat.unread += 1;
                chat.add(Message {
                    id: message.id,
                    from: Some(key),
                    name,
                    text,
                    when: local_time(),
                    sent_to: 0,
                    waiting: vec![],
                    missing: vec![],
                    file: message.file.map(Offer::received),
                });
            }
            Ok(())
        });
        if let Some(message) = wire.message {
            add(message)?;
        }
        if let Some(id) = wire.declined {
            self.note_decline(key, &id);
        }
        match wire.fetch {
            Some(fetch) => self.serve(session, &mut link, key, fetch),
            None => link.send(&serde_json::to_vec(&self.wire(session, hello))?),
        }
    }

    /// Somebody went offline. They may be back already, and then they use another port.
    fn left(&self, session: &Session, key: Key, port: u16) {
        session.doors.said_goodbye(key, port);
        if let Some(p) = self.state().person_mut(key)
            && p.online.as_ref().is_some_and(|o| o.at.port() == port)
        {
            p.online = None;
        }
        (self.0.wake)();
    }

    fn slow_down(&self, session: &Session, key: Key) -> Result<()> {
        let mut recent = session.recent.lock().unwrap();
        let times = recent.entry(key).or_default();
        times.retain(|t| t.elapsed() < Duration::from_secs(10));
        ensure!(times.len() < BURST, "too many messages");
        times.push_back(Instant::now());
        Ok(())
    }

    /// Sends to one person, or to everyone who is online now.
    pub fn send(&self, to: To, text: &str) -> Result<()> {
        let text = clean(text, LONGEST_TEXT, true);
        ensure!(!text.is_empty(), "Write something first");
        self.add(to, text, None)
    }

    /// Puts your message in the chat and sends it.
    fn add(&self, to: To, text: String, mut file: Option<Shared>) -> Result<()> {
        let mut id = [0; 16];
        getrandom::fill(&mut id)?;
        let id = hex(&id);
        self.change(|s| {
            let waiting: Vec<_> = match to {
                To::Person(key) => vec![key],
                To::Everyone => {
                    let online = s.people.iter().filter(|p| p.online() && !p.blocked);
                    online.map(|p| p.key).collect()
                }
            };
            ensure!(!waiting.is_empty(), "Nobody else is online");
            if let Some(file) = &mut file {
                file.to = waiting.clone();
            }
            let name = s.name.clone();
            let chat = s.chat_mut(to).context("This person is gone")?;
            chat.add(Message {
                id: id.clone(),
                from: None,
                name,
                text,
                when: local_time(),
                sent_to: waiting.len(),
                waiting,
                missing: vec![],
                file,
            });
            Ok(())
        })?;
        self.post(to, &id);
        Ok(())
    }

    /// Sends again to the people a message didn't reach.
    pub fn retry(&self, to: To, id: &str) {
        self.change(|s| {
            if let Some(m) = s.chat_mut(to).and_then(|c| c.find(id)) {
                m.waiting.append(&mut m.missing);
            }
        });
        self.post(to, id);
    }

    /// Each person has a queue, which keeps messages in order.
    fn post(&self, to: To, id: &str) {
        let Some((text, file, waiting)) =
            self.state().chat_mut(to).and_then(|c| c.find(id)).map(|m| {
                let file = m.file.as_ref().map(|f| Offer {
                    name: f.name.clone(),
                    size: f.size,
                });
                (m.text.clone(), file, m.waiting.clone())
            })
        else {
            return;
        };
        let session = self.0.session.lock().unwrap().clone();
        let Some(session) = session else {
            return self.change(State::give_up_waiting);
        };
        let mut queues = session.queues.lock().unwrap();
        for key in waiting {
            let queue = queues.entry(key).or_insert_with(|| {
                let (tx, rx) = channel();
                let (lan, session) = (self.clone(), session.clone());
                std::thread::spawn(move || lan.deliver(&session, key, rx));
                tx
            });
            let message = WireMessage {
                id: id.into(),
                everyone: to == To::Everyone,
                text: text.clone(),
                file: file.clone(),
            };
            let _ = queue.send((to, message));
        }
    }

    fn deliver(&self, session: &Arc<Session>, key: Key, jobs: Receiver<Job>) {
        while !session.stop.load(SeqCst) {
            let (to, message) = match jobs.recv_timeout(Duration::from_millis(500)) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let id = message.id.clone();
            let at = self.address(key);
            let sent = match at {
                Some(at) => self.call(session, key, at, Some(message)),
                None => Err(anyhow::anyhow!("offline")),
            };
            self.change(|s| {
                if sent.is_err()
                    && let Some(person) = s.person_mut(key)
                {
                    person.online = None;
                }
                if let Some(m) = s.chat_mut(to).and_then(|c| c.find(&id))
                    && let Some(i) = m.waiting.iter().position(|k| *k == key)
                {
                    m.waiting.remove(i);
                    if sent.is_err() {
                        m.missing.push(key);
                    }
                }
            });
        }
    }

    pub fn mark_read(&self, to: To) {
        let unread = self.state().chat_mut(to).is_some_and(|c| c.unread > 0);
        if unread {
            self.change(|s| {
                if let Some(chat) = s.chat_mut(to) {
                    chat.unread = 0;
                }
            });
        }
    }

    /// Deletes a chat from this PC. Received files stay, and unfinished ones stop.
    pub fn clear(&self, to: To) {
        let mut gone = vec![];
        self.change(|s| {
            if let Some(chat) = s.chat_mut(to) {
                gone.extend(std::mem::take(&mut chat.messages));
                chat.unread = 0;
            }
        });
        for m in gone {
            let Some(file) = m.file else { continue };
            for who in m.from.into_iter().chain(file.to) {
                self.stop_file(&m.id, who);
            }
            if let Some(from) = m.from {
                let _ = std::fs::remove_file(self.part(from, &m.id));
            }
        }
    }

    /// Deletes a person with the whole chat. They come back when they are online or write to
    /// you, unless you block them. So a blocked person stays, with an empty chat.
    pub fn delete(&self, key: Key) {
        self.clear(To::Person(key));
        self.change(|s| s.people.retain(|p| p.key != key || p.blocked));
    }

    pub fn set_checked(&self, key: Key, checked: bool) {
        self.change(|s| {
            if let Some(p) = s.person_mut(key) {
                p.checked = checked;
            }
        });
    }

    pub fn set_blocked(&self, key: Key, blocked: bool) {
        self.change(|s| {
            if let Some(p) = s.person_mut(key) {
                p.blocked = blocked;
                p.online = None;
            }
        });
    }
}

impl State {
    fn give_up_waiting(&mut self) {
        let people = self.people.iter_mut().map(|p| &mut p.chat);
        for chat in people.chain([&mut self.everyone]) {
            for m in &mut chat.messages {
                m.missing.append(&mut m.waiting);
                if let Some(file) = &mut m.file {
                    file.settle();
                }
            }
        }
    }
}

/// Don't wait forever for a PC that stopped answering.
fn patient(stream: &TcpStream) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    Ok(stream.set_nodelay(true)?)
}

/// Where this Windows user's chats are kept.
pub fn saved_chats() -> Result<PathBuf> {
    match std::env::var_os("LOCALAPPDATA") {
        Some(folder) => Ok(PathBuf::from(folder).join("Sali").join("chats.dat")),
        None => bail!("Windows didn't say where to save chats"),
    }
}

#[cfg(test)]
mod tests;
