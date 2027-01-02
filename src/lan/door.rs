//! Reaching a PC that nobody can connect to, usually because its firewall refuses calls.
//!
//! Such a PC can still call others. So it notices that nobody calls it back, and keeps one
//! connection open to each person: its line. Who wants to talk to it rings on that line, and it
//! calls back at once. From then on everything is as if the call had gone the other way.

use super::*;

/// How long somebody has to call back before we believe that they can't.
const CALL_BACK: Duration = Duration::from_secs(4);
/// How often a quiet line shows that it still works.
const PING: Duration = Duration::from_secs(5);

/// The open lines, and the calls that we wait for.
#[derive(Default)]
pub(super) struct Doors {
    /// People who have called us, so nothing keeps them out.
    callers: Mutex<HashSet<Key>>,
    /// People we keep a line to, or may soon.
    kept: Mutex<HashSet<Key>>,
    /// Lines that others keep to us, each with a number of its own.
    lines: Mutex<HashMap<Key, (u64, Sender<String>)>>,
    count: AtomicUsize,
    /// Who we rang, by the secret word that they bring.
    rung: Mutex<HashMap<String, (Key, Sender<Link<TcpStream>>)>>,
    /// Sessions that said goodbye. What they sent before that may arrive later.
    gone: Mutex<HashSet<(Key, u16)>>,
}

impl Doors {
    pub fn called_us(&self, key: Key) {
        self.callers.lock().unwrap().insert(key);
    }

    pub fn can_call_us(&self, key: Key) -> bool {
        self.callers.lock().unwrap().contains(&key)
    }

    pub fn said_goodbye(&self, key: Key, port: u16) {
        self.gone.lock().unwrap().insert((key, port));
    }

    pub fn is_gone(&self, key: Key, port: u16) -> bool {
        self.gone.lock().unwrap().contains(&(key, port))
    }

    pub fn has_line(&self, key: Key) -> bool {
        self.lines.lock().unwrap().contains_key(&key)
    }

    /// Hands a connection to whoever rang for it.
    pub fn bring(&self, word: &str, link: Link<TcpStream>) -> Result<()> {
        let mut rung = self.rung.lock().unwrap();
        let right = rung.get(word).is_some_and(|(key, _)| *key == link.peer);
        ensure!(right, "nobody rang");
        let (_, waiting) = rung.remove(word).context("nobody rang")?;
        drop(rung);
        waiting.send(link).ok().context("too late")
    }
}

impl Lan {
    /// Connects to a person. If their PC refuses calls, rings on their line. `wait` is for
    /// something important: their line may be open in a moment.
    pub(super) fn dial(&self, session: &Session, key: Key, at: SocketAddr, wait: bool) -> Result<Link<TcpStream>> {
        let doors = &session.doors;
        if doors.has_line(key)
            && let Ok(link) = self.ring(session, key)
        {
            return Ok(link);
        }
        let direct = self.connect(at);
        if direct.is_ok() || !wait {
            return direct;
        }
        let began = Instant::now();
        while began.elapsed() < CALL_BACK + Duration::from_secs(1) && !session.stop.load(SeqCst) {
            if doors.has_line(key) {
                return self.ring(session, key);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        direct
    }

    fn connect(&self, at: SocketAddr) -> Result<Link<TcpStream>> {
        let stream = TcpStream::connect_timeout(&at, Duration::from_secs(3))?;
        patient(&stream)?;
        let secret = self.state().secret;
        Link::open(stream, &secret, true)
    }

    fn ring(&self, session: &Session, key: Key) -> Result<Link<TcpStream>> {
        let mut word = [0; 16];
        getrandom::fill(&mut word)?;
        let word = hex(&word);
        let (tx, rx) = channel();
        let doors = &session.doors;
        doors.rung.lock().unwrap().insert(word.clone(), (key, tx));
        let line = doors.lines.lock().unwrap().get(&key).map(|l| l.1.clone());
        let rang = line.is_some_and(|l| l.send(word.clone()).is_ok());
        let link = if rang { rx.recv_timeout(Duration::from_secs(5)).ok() } else { None };
        doors.rung.lock().unwrap().remove(&word);
        link.context("no answer")
    }

    /// Somebody keeps a line to us. Returns when it ends.
    pub(super) fn hold_line(&self, session: &Session, link: &mut Link<TcpStream>, at: SocketAddr) -> Result<()> {
        let key = link.peer;
        let doors = &session.doors;
        let number = doors.count.fetch_add(1, SeqCst) as u64;
        let (tx, rx) = channel();
        let mut wire = self.wire(session, false);
        wire.line = true;
        link.send(&serde_json::to_vec(&wire)?)?;
        // A newer line replaces an old one, which then ends.
        doors.lines.lock().unwrap().insert(key, (number, tx));
        let result = self.watch_line(session, link, at, &rx);
        let mut lines = doors.lines.lock().unwrap();
        if lines.get(&key).is_some_and(|l| l.0 == number) {
            lines.remove(&key);
        }
        result
    }

    fn watch_line(&self, session: &Session, link: &mut Link<TcpStream>, at: SocketAddr, rings: &Receiver<String>) -> Result<()> {
        let key = link.peer;
        let mut last = Instant::now();
        loop {
            let ring = match rings.recv_timeout(Duration::from_millis(300)) {
                Ok(word) => Some(word),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
            if self.state().person(key).is_none_or(|p| p.blocked) {
                return Ok(());
            }
            let leaving = session.stop.load(SeqCst);
            if ring.is_none() && !leaving && last.elapsed() < PING {
                continue;
            }
            let mut wire = self.wire(session, false);
            (wire.ring, wire.leaving) = (ring, leaving);
            link.send(&serde_json::to_vec(&wire)?)?;
            if leaving {
                return Ok(());
            }
            link.receive()?;
            self.is_here(session, key, at);
            last = Instant::now();
        }
    }

    /// We reached this person. If they can't call us, keeps a line to them.
    pub(super) fn watch_door(&self, session: &Arc<Session>, key: Key) {
        if session.doors.can_call_us(key) || !session.doors.kept.lock().unwrap().insert(key) {
            return;
        }
        let (lan, session) = (self.clone(), session.clone());
        std::thread::spawn(move || {
            let began = Instant::now();
            while began.elapsed() < CALL_BACK && !session.stop.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
                if session.doors.can_call_us(key) {
                    break;
                }
            }
            while !session.stop.load(SeqCst) && !session.doors.can_call_us(key) {
                // None when they went offline, or you blocked them.
                let Some(at) = lan.address(key) else { break };
                if let Ok(false) = lan.keep_line(&session, key, at) {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            session.doors.kept.lock().unwrap().remove(&key);
        });
    }

    /// False if that Sali is too old for this, or goes offline.
    fn keep_line(&self, session: &Arc<Session>, key: Key, at: SocketAddr) -> Result<bool> {
        let mut link = self.connect(at)?;
        ensure!(link.peer == key, "somebody else answered");
        let mut wire = self.wire(session, false);
        wire.line = true;
        link.send(&serde_json::to_vec(&wire)?)?;
        let reply: Wire = serde_json::from_slice(&link.receive()?)?;
        if !reply.line {
            return Ok(false);
        }
        link.patience(3 * PING.as_secs())?;
        while !session.stop.load(SeqCst) && self.address(key).is_some() {
            let asked: Wire = serde_json::from_slice(&link.receive()?)?;
            if asked.leaving {
                self.left(session, key, at.port());
                return Ok(false);
            }
            self.is_here(session, key, at);
            if let Some(word) = asked.ring
                && session.calls.load(SeqCst) < MOST_CALLS
            {
                session.calls.fetch_add(1, SeqCst);
                let (lan, session) = (self.clone(), session.clone());
                std::thread::spawn(move || {
                    let _ = lan.call_back(&session, key, at, word);
                    session.calls.fetch_sub(1, SeqCst);
                });
            }
            link.send(&serde_json::to_vec(&self.wire(session, false))?)?;
        }
        Ok(true)
    }

    fn call_back(&self, session: &Arc<Session>, key: Key, at: SocketAddr, word: String) -> Result<()> {
        let mut link = self.connect(at)?;
        ensure!(link.peer == key, "somebody else answered");
        let mut wire = self.wire(session, false);
        wire.answers = Some(word);
        link.send(&serde_json::to_vec(&wire)?)?;
        self.hear(session, link, at.ip())
    }
}
