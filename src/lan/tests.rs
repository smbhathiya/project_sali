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
        downloads: PathBuf::new(),
        shut: false,
    }
}

fn node(name: &str) -> Node {
    node_with(name, false)
}

fn node_with(name: &str, shut: bool) -> Node {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("chats.dat");
    let config = Config {
        downloads: folder.path().join("got"),
        shut,
        ..config()
    };
    let lan = Lan::open(file.clone(), config, || {}).unwrap();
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
        file: None,
    };
    a.lan
        .call(&a.session(), b.key(), b.at(), Some(message))
        .unwrap();
    assert_eq!(b.texts(to_a).len(), 1);
}

#[test]
fn clearing_a_chat_deletes_it_here_only() {
    let (a, b) = (node("Ann"), node("Bob"));
    a.sees(&b);
    let (to_b, to_a) = (To::Person(b.key()), To::Person(a.key()));
    a.lan.send(to_b, "keep").unwrap();
    until("it arrives", || b.texts(to_a) == ["keep"]);
    until("it is delivered", || a.last(to_b).waiting.is_empty());
    b.lan.clear(to_a);
    assert!(b.texts(to_a).is_empty());
    assert_eq!(b.lan.read(State::unread), 0);
    assert_eq!(a.texts(to_b), ["keep"]);
    a.lan.send(to_b, "again").unwrap();
    until("new ones still arrive", || b.texts(to_a) == ["again"]);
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

impl Node {
    /// A file of this person with `size` changing bytes.
    fn file(&self, name: &str, size: usize) -> PathBuf {
        let path = self._folder.path().join(name);
        let bytes: Vec<u8> = (0..size).map(|i| (i * 31 + i / 251) as u8).collect();
        std::fs::write(&path, bytes).unwrap();
        path
    }
    fn shared(&self, to: To) -> Shared {
        self.last(to).file.unwrap()
    }
    /// Waits for an offer from `from` and accepts it.
    fn accepts(&self, to: To, from: &Node) {
        until("the offer arrives", || {
            self.lan
                .state()
                .chat_mut(to)
                .is_some_and(|c| !c.messages.is_empty())
        });
        self.lan.accept(to, from.key(), &self.last(to).id);
    }
    fn finishes(&self, to: To) -> Shared {
        until("the transfer ends", || {
            !matches!(
                self.shared(to).state,
                Progressing::Getting | Progressing::Offered
            )
        });
        self.shared(to)
    }
}

#[test]
fn a_file_goes_to_one_person_who_accepts_it() {
    let (a, b) = (node("Amal"), node("Bimal"));
    a.sees(&b);
    let (to_a, to_b) = (To::Person(a.key()), To::Person(b.key()));
    let file = a.file("trip photo.jpg", 3_500_001);
    a.lan.send_files(to_b, std::slice::from_ref(&file)).unwrap();
    until("the offer arrives", || b.texts(to_a).len() == 1);
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        !b._folder.path().join("got").exists(),
        "nothing before Accept"
    );
    b.accepts(to_a, &a);
    let got = b.finishes(to_a);
    assert_eq!(got.state, Progressing::Saved);
    let path = got.path.unwrap();
    assert!(path.ends_with("got/trip photo.jpg"));
    assert!(std::fs::read(&path).unwrap() == std::fs::read(&file).unwrap());
    until("the sender knows", || a.shared(to_b).got == [b.key()]);
    // Windows will warn before it runs a received program.
    let mark = std::fs::read_to_string(format!("{}:Zone.Identifier", path.display()));
    assert!(mark.unwrap().contains("ZoneId=3"));

    // The same name again doesn't replace the first file. Empty files work too.
    let empty = a.file("sub.txt", 0);
    std::fs::rename(&empty, a._folder.path().join("trip photo.jpg")).unwrap();
    a.lan.send_files(to_b, &[file]).unwrap();
    until("the offer arrives", || b.texts(to_a).len() == 2);
    b.accepts(to_a, &a);
    let second = b.finishes(to_a).path.unwrap();
    assert!(second.ends_with("got/trip photo (2).jpg"));
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 3_500_001);
}

#[test]
fn a_file_for_everyone_goes_to_many_at_once() {
    let a = node("Amal");
    let others: Vec<_> = (0..4).map(|i| node(&format!("Person {i}"))).collect();
    others.iter().for_each(|o| a.sees(o));
    let file = a.file("slides.pdf", 2_000_000);
    a.lan
        .send_files(To::Everyone, std::slice::from_ref(&file))
        .unwrap();
    let (last, rest) = others.split_last().unwrap();
    rest.iter().for_each(|o| o.accepts(To::Everyone, &a));
    until("the offer arrives", || last.texts(To::Everyone).len() == 1);
    last.lan
        .decline(To::Everyone, a.key(), &last.last(To::Everyone).id);
    for o in rest {
        let got = o.finishes(To::Everyone);
        assert_eq!(got.state, Progressing::Saved);
        assert!(std::fs::read(got.path.unwrap()).unwrap() == std::fs::read(&file).unwrap());
    }
    until("the sender knows", || {
        let f = a.shared(To::Everyone);
        f.got.len() == 3 && f.declined == [last.key()]
    });
}

#[test]
fn only_invited_people_can_fetch_and_only_while_shared() {
    let (a, b, c) = (node("Amal"), node("Bimal"), node("Chamari"));
    a.sees(&b);
    a.sees(&c);
    let (to_a, to_b) = (To::Person(a.key()), To::Person(b.key()));
    a.lan
        .send_files(to_b, &[a.file("private.txt", 1000)])
        .unwrap();
    until("the offer arrives", || b.texts(to_a).len() == 1);
    let id = a.last(to_b).id;
    let ask = |who: &Node, id: &str| {
        let mut wire = who.lan.wire(&who.session(), false);
        wire.fetch = Some(Fetch {
            id: id.into(),
            from: 0,
        });
        let talk = who.lan.talk(&who.session(), a.key(), a.at(), &wire);
        talk.unwrap().1.ready.unwrap()
    };
    assert!(ask(&c, &id) == Ready::Gone, "a stranger to this file");
    assert!(ask(&b, "private.txt") == Ready::Gone);
    assert!(ask(&b, &id) == Ready::Now);

    a.lan.stop_sharing(to_b, &id);
    b.accepts(to_a, &a);
    assert!(matches!(b.finishes(to_a).state, Progressing::Failed(_)));
}

#[test]
fn a_broken_transfer_goes_on_and_a_changed_file_is_refused() {
    let (a, b) = (node("Amal"), node("Bimal"));
    a.sees(&b);
    let (to_a, to_b) = (To::Person(a.key()), To::Person(b.key()));
    let file = a.file("film.mp4", 3_000_000);
    let bytes = std::fs::read(&file).unwrap();
    a.lan.send_files(to_b, std::slice::from_ref(&file)).unwrap();
    until("the offer arrives", || b.texts(to_a).len() == 1);
    // As if it had stopped in the middle.
    let part = b.lan.part(a.key(), &b.last(to_a).id);
    std::fs::create_dir_all(part.parent().unwrap()).unwrap();
    std::fs::write(&part, &bytes[..1_234_567]).unwrap();
    b.accepts(to_a, &a);
    let got = b.finishes(to_a);
    assert_eq!(got.state, Progressing::Saved);
    assert!(std::fs::read(got.path.unwrap()).unwrap() == bytes);
    assert!(!part.exists());

    a.lan.send_files(to_b, std::slice::from_ref(&file)).unwrap();
    until("the offer arrives", || b.texts(to_a).len() == 2);
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&file, vec![7; 3_000_000]).unwrap();
    b.accepts(to_a, &a);
    assert!(matches!(b.finishes(to_a).state, Progressing::Failed(_)));
}

#[test]
fn names_from_others_are_safe() {
    let safe = files::safe_name;
    assert_eq!(safe("../../Windows/evil.exe"), "evil.exe");
    assert_eq!(safe("C:\\Users\\x\\a.txt"), "a.txt");
    assert_eq!(safe("a.txt:hidden"), "a.txt_hidden");
    assert_eq!(safe("photo\u{202E}gpj.exe"), "photogpj.exe");
    assert_eq!(safe("con.txt"), "_con.txt");
    assert_eq!(safe("COM1"), "_COM1");
    assert_eq!(safe("compute.txt"), "compute.txt");
    assert_eq!(safe(" .. "), "file");
    assert_eq!(safe("end. . ."), "end");
    assert_eq!(safe("ශ්‍රී ලංකා.pdf"), safe(&safe("ශ්‍රී ලංකා.pdf")));
    let long = safe(&format!("{}.pdf", "x".repeat(500)));
    assert!(long.len() == 150 && long.ends_with(".pdf"));
}

#[test]
fn a_profile_reaches_everyone_online() {
    let (a, b) = (node("Amal"), node("Bimal"));
    a.sees(&b);
    let photo = Photo::try_from(vec![9; (PHOTO * PHOTO * 3) as usize]).unwrap();
    let look = Look {
        color: Some(3),
        symbol: None,
        photo: Some(photo),
    };
    a.lan.set_profile("Amal Silva", look.clone());
    until("the change arrives", || {
        b.lan.read(|s| {
            let p = s.person(a.key()).unwrap();
            p.name == "Amal Silva" && p.look == look
        })
    });
    // An ordinary message leaves it as it is.
    a.lan.send(To::Person(b.key()), "hi").unwrap();
    until("it arrives", || b.texts(To::Person(a.key())).len() == 1);
    assert!(b.lan.read(|s| s.person(a.key()).unwrap().look == look));
    assert_eq!(initials("amal de silva"), "AS");
    assert_eq!(initials(" "), "?");
    assert!(Photo::try_from("00".to_string()).is_err());
}

/// Run with `cargo test --release file_speed -- --ignored --nocapture`.
#[test]
#[ignore = "only measures"]
fn file_speed() {
    const SIZE: usize = 1 << 29;
    let a = node("Amal");
    let others: Vec<_> = (0..3).map(|i| node(&format!("P{i}"))).collect();
    others.iter().for_each(|o| a.sees(o));
    let file = a.file("big.bin", SIZE);
    for to_all in [false, true] {
        let to = match to_all {
            true => To::Everyone,
            false => To::Person(others[0].key()),
        };
        let back = if to_all { to } else { To::Person(a.key()) };
        let who = if to_all { &others[..] } else { &others[..1] };
        a.lan.send_files(to, std::slice::from_ref(&file)).unwrap();
        who.iter().for_each(|o| {
            until("the offer arrives", || !o.texts(back).is_empty());
        });
        let start = Instant::now();
        who.iter().for_each(|o| o.accepts(back, &a));
        who.iter().for_each(|o| {
            while o.shared(back).state == Progressing::Getting {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(o.shared(back).state, Progressing::Saved);
        });
        let speed = (SIZE * who.len()) as f64 / start.elapsed().as_secs_f64() / 1e6;
        println!("{} at once: {speed:.0} MB/s in total", who.len());
    }
}

/// Where the time goes: the connection alone, and the disk alone.
#[test]
#[ignore = "only measures"]
fn part_speed() {
    use std::io::Write;
    const SIZE: usize = 1 << 28;
    const BLOCK: usize = 1 << 20;
    let block: Vec<u8> = (0..BLOCK).map(|i| (i * 31 + i / 251) as u8).collect();
    let speed = |what: &str, start: Instant| {
        let speed = SIZE as f64 / start.elapsed().as_secs_f64() / 1e6;
        println!("{what}: {speed:.0} MB/s");
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let at = listener.local_addr().unwrap();
    let sent = block.clone();
    let sender = std::thread::spawn(move || {
        let stream = listener.accept().unwrap().0;
        let secret = link::new_keys().unwrap().0;
        let mut link = Link::open(stream, &secret, false).unwrap();
        (0..SIZE / BLOCK).for_each(|_| link.send_all(&sent).unwrap());
    });
    let secret = link::new_keys().unwrap().0;
    let mut link = Link::open(TcpStream::connect(at).unwrap(), &secret, true).unwrap();
    let start = Instant::now();
    let (mut got, mut part) = (0, vec![]);
    while got < SIZE {
        link.receive_into(&mut part).unwrap();
        got += part.len();
    }
    speed("encrypted connection", start);
    sender.join().unwrap();

    let folder = tempfile::tempdir().unwrap();
    for sync in [false, true] {
        let path = folder.path().join("x.bin");
        let mut file = std::fs::File::create(path).unwrap();
        let start = Instant::now();
        (0..SIZE / BLOCK).for_each(|_| file.write_all(&block).unwrap());
        if sync {
            file.sync_all().unwrap();
        }
        speed(if sync { "disk, flushed" } else { "disk" }, start);
    }
}

#[test]
fn going_offline_is_seen_at_once_and_keeps_the_chats() {
    let (a, b) = (node("Amal"), node("Bimal"));
    assert!(!a.lan.read(State::is_new));
    a.sees(&b);
    let (to_a, to_b) = (To::Person(a.key()), To::Person(b.key()));
    a.lan.send(to_b, "before").unwrap();
    until("it arrives", || b.texts(to_a) == ["before"]);
    let old = b.session().port;
    b.lan.stop();
    // These test PCs never forget each other by silence, so only the farewell can do this.
    until("Amal sees it", || !a.online(b.key()));
    assert!(!b.online(a.key()));
    assert!(b.lan.read(|s| !s.on && !s.is_new()));
    assert_eq!(b.texts(to_a), ["before"]);
    a.lan.send(to_b, "while away").unwrap();
    until("it fails", || a.last(to_b).missing.len() == 1);

    // Offline stays offline after a restart.
    let again = Lan::open(b.file.clone(), config(), || {}).unwrap();
    assert!(again.read(|s| !s.on && !s.is_new()));

    b.lan.start("Bimal");
    a.sees(&b);
    a.lan.left(&a.session(), b.key(), old);
    assert!(a.online(b.key()), "a late farewell changes nothing");
}

#[test]
fn chat_that_was_never_on_is_new() {
    let folder = tempfile::tempdir().unwrap();
    let lan = Lan::open(folder.path().join("chats.dat"), config(), || {}).unwrap();
    assert!(lan.read(State::is_new));
}

/// The firewall of one PC refuses every call, but that PC can call the others.
#[test]
fn a_pc_that_refuses_calls_gets_replies_and_files() {
    let (a, b) = (node("Amal"), node_with("Bimal", true));
    let (to_a, to_b) = (To::Person(a.key()), To::Person(b.key()));
    // Amal can't reach Bimal, and so doesn't see him.
    a.lan.noticed(&a.session(), b.key(), b.at());
    std::thread::sleep(Duration::from_millis(200));
    assert!(!a.online(b.key()));
    b.sees(&a);
    b.lan.send(to_a, "do you get this?").unwrap();
    until("it arrives", || a.texts(to_b).len() == 1);
    // At once, while his line isn't open yet.
    a.lan.send(to_b, "yes, and you?").unwrap();
    until("the reply arrives", || b.texts(to_a).len() == 2);
    until("Amal knows", || a.last(to_b).waiting.is_empty());
    assert!(a.last(to_b).missing.is_empty() && a.online(b.key()));

    assert!(a.session().doors.has_line(b.key()));
    for i in 0..10 {
        a.lan.send(to_b, &format!("number {i}")).unwrap();
    }
    until("all arrive", || b.texts(to_a).len() == 12);
    assert_eq!(b.texts(to_a), a.texts(to_b));
    // Only the line, without saving messages: how long that takes depends on the disk.
    let began = Instant::now();
    for _ in 0..10 {
        let link = a.lan.dial(&a.session(), b.key(), b.at(), false).unwrap();
        assert_eq!(link.peer, b.key());
    }
    let took = began.elapsed();
    println!("ten rings: {took:?}");
    assert!(took < Duration::from_secs(3), "the line is fast: {took:?}");

    // Files both ways.
    let file = a.file("to-bimal.bin", 2_000_000);
    a.lan.send_files(to_b, std::slice::from_ref(&file)).unwrap();
    until("the offer arrives", || b.texts(to_a).len() == 13);
    b.accepts(to_a, &a);
    assert_eq!(b.finishes(to_a).state, Progressing::Saved);
    let file = b.file("to-amal.bin", 2_000_000);
    b.lan.send_files(to_a, std::slice::from_ref(&file)).unwrap();
    until("the offer arrives", || a.texts(to_b).len() == 14);
    a.accepts(to_b, &b);
    let got = a.finishes(to_b);
    assert_eq!(got.state, Progressing::Saved);
    assert!(std::fs::read(got.path.unwrap()).unwrap() == std::fs::read(&file).unwrap());

    // Going offline is seen at once, in both directions.
    a.lan.stop();
    until("Bimal sees it", || !b.online(a.key()));
    a.lan.start("Amal");
    b.sees(&a);
    b.lan.stop();
    until("Amal sees it", || !a.online(b.key()));
}

#[test]
fn a_line_is_only_kept_when_needed_and_ends_when_blocked() {
    let (a, b, shut) = (node("Amal"), node("Bimal"), node_with("Shan", true));
    a.sees(&b);
    shut.sees(&a);
    until("the line opens", || a.session().doors.has_line(shut.key()));
    assert!(!a.session().doors.has_line(b.key()) && !b.session().doors.has_line(a.key()));
    assert_eq!(a.session().calls.load(SeqCst), 0, "a line takes no place");
    a.lan.set_blocked(shut.key(), true);
    until("the line ends", || !a.session().doors.has_line(shut.key()));
    assert!(!a.online(shut.key()));
    shut.lan.send(To::Person(a.key()), "hello?").unwrap();
    until("it fails", || shut.last(To::Person(a.key())).missing.len() == 1);
}

#[test]
fn nobody_can_answer_for_somebody_else() {
    let (a, shut, liar) = (node("Amal"), node_with("Shan", true), node("Liar"));
    shut.sees(&a);
    let session = a.session();
    until("the line opens", || session.doors.has_line(shut.key()));
    let mut wire = liar.lan.wire(&liar.session(), false);
    wire.answers = Some("00".into());
    assert!(liar.lan.talk(&liar.session(), a.key(), a.at(), &wire).is_err());
    a.lan.send(To::Person(shut.key()), "still works").unwrap();
    until("it arrives", || shut.texts(To::Person(a.key())).len() == 1);
}

#[test]
fn lost_announcements_alone_make_nobody_offline() {
    let quick = |name: &str| {
        let folder = tempfile::tempdir().unwrap();
        let config = Config {
            every: Duration::from_millis(500),
            ..config()
        };
        let file = folder.path().join("chats.dat");
        let lan = Lan::open(file.clone(), config, || {}).unwrap();
        lan.start(name);
        Node { lan, _folder: folder, file }
    };
    // Nothing is announced here at all.
    let (a, b) = (quick("Amal"), quick("Bimal"));
    a.sees(&b);
    // Longer than it takes to forget somebody.
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(100));
        assert!(a.online(b.key()) && b.online(a.key()));
    }
    // But a PC that is really gone is noticed.
    b.lan.end_session();
    until("Amal notices", || !a.online(b.key()));
}

#[test]
fn old_profiles_leave_and_chats_can_be_deleted() {
    let (a, old, friend, bad) = (node("Amal"), node("Nimal"), node("Bimal"), node("Mal"));
    for other in [&old, &friend, &bad] {
        a.sees(other);
    }
    let to_friend = To::Person(friend.key());
    a.lan.send(to_friend, "hello").unwrap();
    until("it arrives", || friend.texts(To::Person(a.key())).len() == 1);
    until("it is delivered", || a.last(to_friend).waiting.is_empty());
    a.lan.set_blocked(bad.key(), true);
    let shown = |lan: &Lan| {
        lan.read(|s| {
            let all = s.people.iter().filter(|p| p.is_shown());
            let mut names: Vec<_> = all.map(|p| p.name.clone()).collect();
            names.sort();
            names
        })
    };
    assert_eq!(shown(&a.lan), ["Bimal", "Mal", "Nimal"]);
    // Nimal removes Sali, and nobody ever wrote to him.
    old.lan.stop();
    until("he leaves", || !a.online(old.key()));
    assert_eq!(shown(&a.lan), ["Bimal", "Mal"]);
    a.lan.stop();
    let again = Lan::open(a.file.clone(), config(), || {}).unwrap();
    assert!(again.read(|s| s.person(old.key()).is_none()));
    assert!(again.read(|s| s.person(bad.key()).unwrap().blocked));

    again.delete(friend.key());
    assert_eq!(shown(&again), ["Mal"]);
    // A block stays, or it would end without a word.
    again.delete(bad.key());
    assert!(again.read(|s| s.person(bad.key()).unwrap().blocked));
    assert_eq!(friend.texts(To::Person(a.key())), ["hello"], "their copy stays");
}

#[test]
fn a_deleted_person_can_write_again() {
    let (a, b) = (node("Amal"), node("Bimal"));
    a.sees(&b);
    let (to_a, to_b) = (To::Person(a.key()), To::Person(b.key()));
    b.lan.send(to_a, "one").unwrap();
    until("it arrives", || a.texts(to_b) == ["one"]);
    a.lan.delete(b.key());
    // He is online, so he may be in the list again, as somebody new.
    assert!(a.texts(to_b).is_empty() && a.lan.read(|s| s.unread() == 0));
    b.lan.send(to_a, "two").unwrap();
    until("it arrives", || a.texts(to_b) == ["two"]);
}

#[test]
fn a_slow_disk_keeps_nobody_from_reading() {
    let (a, b) = (node("Amal"), node("Bimal"));
    a.sees(&b);
    let disk = a.lan.0.saved.lock().unwrap();
    let changes: Vec<_> = (0..5)
        .map(|i| {
            let lan = a.lan.clone();
            std::thread::spawn(move || lan.send(To::Everyone, &format!("number {i}")).unwrap())
        })
        .collect();
    // All five wait for the disk, and can be seen already.
    until("they show", || a.texts(To::Everyone).len() == 5);
    assert!(changes.iter().all(|c| !c.is_finished()));
    drop(disk);
    changes.into_iter().for_each(|c| c.join().unwrap());
    let shown = a.texts(To::Everyone);
    a.lan.stop();
    let again = Lan::open(a.file.clone(), config(), || {}).unwrap();
    let saved = again.read(|s| s.everyone.messages.iter().map(|m| m.text.clone()).collect::<Vec<_>>());
    assert_eq!(saved, shown, "nothing is lost, whoever writes last");
}
