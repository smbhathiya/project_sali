use super::*;
use std::io::Write;
use tempfile::TempDir;

struct Node {
    lan: Lan,
    _folder: TempDir,
    file: PathBuf,
}

fn config() -> Config {
    Config {
        ip: Ipv4Addr::LOCALHOST,
        port: 0,
        targets: Vec::new,
        every: Duration::from_secs(60),
    }
}

fn node(name: &str) -> Node {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("chats.dat");
    let lan = Lan::open(file.clone(), config(), || {}).unwrap();
    lan.start(name);
    assert!(lan.read(|s| s.on && s.problem.is_none()));
    Node {
        lan,
        _folder: folder,
        file,
    }
}

impl Node {
    fn key(&self) -> Key {
        self.lan.read(|s| s.public)
    }
    fn session(&self) -> Arc<Session> {
        self.lan.0.session.lock().unwrap().clone().unwrap()
    }
    fn at(&self) -> SocketAddr {
        (Ipv4Addr::LOCALHOST, self.session().port).into()
    }
    /// As if the other PC's announcement arrived.
    fn sees(&self, other: &Node) {
        self.lan.noticed(&self.session(), other.key(), other.at());
        until("they meet", || {
            self.online(other.key()) && other.online(self.key())
        });
    }
    fn online(&self, key: Key) -> bool {
        self.lan.read(|s| s.person(key).is_some_and(Person::online))
    }
    fn texts(&self, to: To) -> Vec<String> {
        let mut s = self.lan.state();
        let chat = s.chat_mut(to);
        chat.map_or(vec![], |c| {
            c.messages.iter().map(|m| m.text.clone()).collect()
        })
    }
    fn last(&self, to: To) -> Message {
        let mut s = self.lan.state();
        s.chat_mut(to).unwrap().messages.back().unwrap().clone()
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(15), "never: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn private_messages_go_both_ways_in_order() {
    let (a, b, c) = (node("Amal"), node("Bimal"), node("Chamari"));
    a.sees(&b);
    a.sees(&c);
    assert_eq!(
        a.lan.read(|s| s.person(b.key()).unwrap().name.clone()),
        "Bimal"
    );
    let (to_a, to_b) = (To::Person(a.key()), To::Person(b.key()));
    for i in 0..10 {
        a.lan.send(to_b, &format!("number {i}")).unwrap();
    }
    until("ten arrive", || b.texts(to_a).len() == 10);
    assert_eq!(b.texts(to_a), a.texts(to_b));
    assert_eq!(b.lan.read(State::unread), 10);
    b.lan.mark_read(to_a);
    b.lan.send(to_a, "got them").unwrap();
    until("reply arrives", || a.texts(to_b).len() == 11);
    until("sender knows", || b.last(to_a).waiting.is_empty());
    assert!(b.last(to_a).missing.is_empty());
    assert!(c.texts(to_a).is_empty() && c.texts(To::Everyone).is_empty());
    assert_eq!(b.lan.read(State::unread), 0);
}

#[test]
fn a_message_to_everyone_reaches_each_person() {
    let (a, b, c) = (node("Amal"), node("Bimal"), node("Chamari"));
    assert!(a.lan.send(To::Everyone, "hello?").is_err());
    a.sees(&b);
    a.sees(&c);
    a.lan.send(To::Everyone, "lunch at one").unwrap();
    for other in [&b, &c] {
        until("it arrives", || {
            other.texts(To::Everyone) == ["lunch at one"]
        });
        assert_eq!(other.last(To::Everyone).name, "Amal");
        assert!(other.texts(To::Person(a.key())).is_empty());
    }
    until("all confirmed", || a.last(To::Everyone).waiting.is_empty());
    let sent = a.last(To::Everyone);
    assert_eq!((sent.sent_to, sent.missing.len()), (2, 0));
}

#[test]
fn an_unreached_message_can_be_sent_again_once() {
    let (a, b) = (node("Amal"), node("Bimal"));
    a.sees(&b);
    let (to_a, to_b) = (To::Person(a.key()), To::Person(b.key()));
    b.lan.stop();
    std::thread::sleep(Duration::from_millis(200));
    a.lan.send(to_b, "are you there").unwrap();
    until("it fails", || a.last(to_b).missing.len() == 1);
    b.lan.start("Bimal");
    a.sees(&b);
    a.lan.retry(to_b, &a.last(to_b).id);
    until("it arrives", || b.texts(to_a) == ["are you there"]);
    until("sender knows", || a.last(to_b).waiting.is_empty());
    assert!(a.last(to_b).missing.is_empty());

    // The same message twice, as when a confirmation was lost.
    let message = WireMessage {
        id: a.last(to_b).id,
        everyone: false,
        text: "are you there".into(),
    };
    a.lan
        .call(&a.session(), b.key(), b.at(), Some(message))
        .unwrap();
    assert_eq!(b.texts(to_a).len(), 1);
}

#[test]
fn nobody_can_pretend_to_be_someone_else() {
    let (a, b, liar) = (node("Amal"), node("Bimal"), node("Bimal"));
    // An announcement with Bimal's key, but from the liar's PC.
    let call = a.lan.call(&a.session(), b.key(), liar.at(), None);
    assert!(call.is_err());
    assert!(!a.online(b.key()));

    a.sees(&b);
    b.lan.send(To::Person(a.key()), "hi").unwrap();
    until("it arrives", || a.texts(To::Person(b.key())).len() == 1);
    a.sees(&liar);
    a.lan.read(|s| {
        assert!(s.name_is_taken(s.person(liar.key()).unwrap()));
        assert!(!s.name_is_taken(s.person(b.key()).unwrap()));
    });
}

#[test]
fn both_see_the_same_safety_code() {
    let (a, b, c) = (node("Amal"), node("Bimal"), node("Chamari"));
    let code = a.lan.read(|s| s.safety_code(b.key()));
    assert_eq!(code, b.lan.read(|s| s.safety_code(a.key())));
    assert_ne!(code, c.lan.read(|s| s.safety_code(a.key())));
    assert_eq!(code.chars().filter(char::is_ascii_digit).count(), 60);
}

#[test]
fn a_blocked_person_gets_nothing_through() {
    let (a, b) = (node("Amal"), node("Bimal"));
    a.sees(&b);
    a.lan.set_blocked(b.key(), true);
    b.lan.send(To::Person(a.key()), "let me in").unwrap();
    until("it fails", || {
        b.last(To::Person(a.key())).missing.len() == 1
    });
    assert!(a.texts(To::Person(b.key())).is_empty());
    assert!(a.lan.send(To::Everyone, "secret").is_err());
}

#[test]
fn chats_are_kept_and_unreadable_on_disk() {
    let (a, b) = (node("Amal"), node("Bimal"));
    a.sees(&b);
    let to_b = To::Person(b.key());
    a.lan.send(to_b, "the-password-is-plum").unwrap();
    until("sent", || a.last(to_b).waiting.is_empty());
    a.lan.stop();
    let raw = std::fs::read(&a.file).unwrap();
    for secret in [&b"the-password-is-plum"[..], b"Bimal", b"secret"] {
        assert!(!raw.windows(secret.len()).any(|w| w == secret));
    }
    let again = Lan::open(a.file.clone(), config(), || {}).unwrap();
    again.read(|s| {
        assert_eq!(s.public, a.key());
        let chat = &s.person(b.key()).unwrap().chat;
        assert_eq!(chat.messages[0].text, "the-password-is-plum");
    });

    std::fs::write(&a.file, b"damaged").unwrap();
    assert!(Lan::open(a.file.clone(), config(), || {}).is_err());
    assert_eq!(std::fs::read(&a.file).unwrap(), b"damaged");
}

#[test]
fn rubbish_and_floods_do_no_harm() {
    let (a, b) = (node("Amal"), node("Bimal"));
    for rubbish in [&b""[..], b"\xff\xff", b"GET / HTTP/1.1\r\n\r\n", &[0; 500]] {
        let mut s = TcpStream::connect(a.at()).unwrap();
        let _ = s.write_all(rubbish);
    }
    a.sees(&b);
    let to_a = To::Person(a.key());
    for _ in 0..BURST + 5 {
        b.lan.send(to_a, "spam").unwrap();
    }
    until("all tried", || b.last(to_a).waiting.is_empty());
    assert_eq!(a.texts(To::Person(b.key())).len(), BURST);
}

#[test]
fn announcements_find_people() {
    use std::sync::OnceLock;
    static PORTS: OnceLock<[u16; 2]> = OnceLock::new();
    let free = || UdpSocket::bind("127.0.0.1:0").unwrap();
    let (x, y) = (free(), free());
    let ports = [x, y].map(|s| s.local_addr().unwrap().port());
    PORTS.set(ports).unwrap();
    let nodes = ports.map(|port| {
        let folder = tempfile::tempdir().unwrap();
        let config = Config {
            port,
            targets: || {
                let ports = PORTS.get().unwrap();
                ports.map(|p| (Ipv4Addr::LOCALHOST, p).into()).to_vec()
            },
            every: Duration::from_millis(200),
            ..config()
        };
        let lan = Lan::open(folder.path().join("chats.dat"), config, || {}).unwrap();
        lan.start(&format!("PC {port}"));
        (lan, folder)
    });
    let [(a, _a), (b, _b)] = &nodes;
    let online = |lan: &Lan| lan.read(|s| s.people.iter().filter(|p| p.online()).count());
    until("they find each other", || online(a) == 1 && online(b) == 1);
    b.stop();
    until("one leaves", || online(a) == 0);
}

#[test]
fn small_rules() {
    assert_eq!(clean("  Ni\u{202E}mal\n\t ", 32, false), "Nimal");
    assert_eq!(clean("one\ntwo\u{7}", 32, true), "one\ntwo");
    assert_eq!(clean("abcdef", 3, true), "abc");
    let ip = |s: &str| s.parse::<IpAddr>().unwrap();
    assert_eq!(
        broadcast(ip("192.168.1.20"), 24).unwrap().to_string(),
        "192.168.1.255"
    );
    assert_eq!(
        broadcast(ip("10.1.2.3"), 20).unwrap().to_string(),
        "10.1.15.255"
    );
    assert_eq!(broadcast(ip("8.8.8.8"), 24), None);
    assert!(!nearby(ip("8.8.8.8")) && nearby(ip("192.168.1.20")));
    let key = Key([7; 32]);
    assert_eq!(Key::try_from(String::from(key)).unwrap(), key);
    assert!(Key::try_from("zz".to_string()).is_err());
}
