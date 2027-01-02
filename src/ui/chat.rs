//! The Claude tab: connection cards, prompt chips and modern message bubbles.

use super::theme::{self, icon, muted, strong};
use crate::bridge::Bridge;
use crate::claude::{self, Connection, Event, Running};
use crate::tools::Approvals;
use crate::whisper::{self, Speech};
use crate::voice::{self, Heard, Listening, Speaker, Voice};
use eframe::egui::{
    Align, Align2, Atom, Button, Context, CornerRadius, Frame, Key, Label, Layout, Margin, OpenUrl,
    Rect, RichText, Role, ScrollArea, Sense, Spinner, Stroke, TextEdit, TextStyle, Ui, UiBuilder,
    WidgetInfo, vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Sali stops listening when nobody has said anything for this long.
const SILENCE: Duration = Duration::from_secs(12);
/// How long Sali waits for your next question after an answer.
const WAIT: Duration = Duration::from_secs(8);
/// Her own voice has to fade before she listens again.
const FADE: Duration = Duration::from_millis(500);

#[derive(PartialEq)]
enum From {
    You,
    Sali,
    Note,
    Problem,
}

pub struct Chat {
    /// Who answers.
    name: &'static str,
    bridge: Bridge,
    helper: PathBuf,
    approvals: Approvals,
    connection: Arc<Mutex<Connection>>,
    messages: Vec<(From, String)>,
    input: String,
    session: Option<String>,
    running: Option<(Running, Receiver<Event>)>,
    stopped: bool,
    last_text: f64,
    /// You pressed Clear, and haven't confirmed it yet.
    clearing: bool,
    speaker: Speaker,
    microphone: Arc<AtomicBool>,
    /// Read every answer aloud, from the settings.
    pub aloud: bool,
    /// Listen for the next question after answering a spoken one, from the settings.
    pub keep_listening: bool,
    pub speech: Speech,
    /// False while the files to understand you well are missing.
    pub ears_ready: bool,
    /// You wanted to speak before they were there.
    pub needs_ears: bool,
    /// Listen for "Hey" and her name, from the settings. Only while you can see Sali.
    pub wake_word: bool,
    waiting: Option<Listening>,
    /// Somebody just said it.
    pub woke: bool,
    /// Claude, already started for the question that you are speaking.
    ready: Option<claude::Ready>,
    /// When that failed, so it isn't tried all the time.
    deaf: Option<Instant>,
    /// Listen again when this answer is over, and since when it is.
    again: bool,
    quiet: Option<Instant>,
    /// Read this answer aloud.
    answer_aloud: bool,
    /// The end of the answer, until its sentence is complete.
    unsaid: String,
    ear: Option<Ear>,
    /// The message in the box was spoken.
    spoken: bool,
    trouble: Option<String>,
    /// A talk through the pill, with what was in the box before it.
    talk: Option<String>,
}

/// Where a talk through the pill stands.
#[derive(Debug, PartialEq)]
pub enum Talk {
    Listening(String),
    /// Sali answered, and listens for more.
    Again(String),
    Thinking(String),
    /// The answer, and whether it is complete and was read.
    Answer(String, bool),
    Trouble(String),
}

/// The microphone is on.
struct Ear {
    listening: Listening,
    /// What was in the box before, with the words that are certain.
    text: String,
    /// All words in the box are certain.
    sure: bool,
    /// Nobody pressed the microphone for this: it follows an answer.
    again: bool,
    last: Instant,
}

impl Chat {
    pub fn new(ctx: &Context, bridge: Bridge, helper: PathBuf, approvals: Approvals) -> Self {
        let (wake, plugged) = (ctx.clone(), ctx.clone());
        let chat = Self {
            name: "Sali",
            bridge,
            helper,
            approvals,
            connection: Arc::new(Mutex::new(Connection::Checking)),
            messages: vec![],
            input: String::new(),
            session: None,
            running: None,
            stopped: false,
            last_text: f64::NEG_INFINITY,
            clearing: false,
            speaker: Speaker::new(move || wake.request_repaint()),
            microphone: crate::microphone::watch(move || plugged.request_repaint()),
            aloud: false,
            keep_listening: true,
            speech: Speech::default(),
            ears_ready: true,
            needs_ears: false,
            wake_word: false,
            waiting: None,
            woke: false,
            ready: None,
            deaf: None,
            again: false,
            quiet: None,
            answer_aloud: false,
            unsaid: String::new(),
            ear: None,
            spoken: false,
            trouble: None,
            talk: None,
        };
        chat.check(ctx, false);
        chat
    }

    fn check(&self, ctx: &Context, sign_in_first: bool) {
        *self.connection.lock().unwrap() = Connection::Checking;
        let (shared, ctx) = (self.connection.clone(), ctx.clone());
        std::thread::spawn(move || {
            if sign_in_first {
                let _ = claude::sign_in();
            }
            let now = claude::check();
            *shared.lock().unwrap() = now;
            ctx.request_repaint();
        });
    }

    pub fn thinking(&self) -> bool {
        self.running.is_some()
    }

    pub fn talking(&self, now: f64) -> bool {
        now - self.last_text < 1.2 || self.speaker.busy()
    }

    fn start_listening(&mut self, ctx: &Context) {
        self.speaker.hush();
        self.trouble = None;
        let wake = ctx.clone();
        let listening = voice::listen(self.speech, None, move || wake.request_repaint());
        self.listen_to(listening);
    }

    fn listen_to(&mut self, listening: Listening) {
        self.get_ready();
        self.ear = Some(Ear {
            listening,
            text: self.input.clone(),
            sure: true,
            again: std::mem::take(&mut self.again),
            last: Instant::now(),
        });
    }

    /// Does now what would take time when you have finished speaking.
    fn get_ready(&mut self) {
        self.speaker.get_ready();
        let session = self.session.as_deref();
        let connected = *self.connection.lock().unwrap() == Connection::Connected;
        if connected && !self.ready.as_ref().is_some_and(|r| r.fits(session)) {
            self.ready = claude::prepare(self.name, session, &self.bridge, &self.helper).ok();
        }
    }

    pub fn set_voice(&mut self, voice: Voice) {
        self.speaker.voice = voice;
    }

    pub fn set_name(&mut self, name: &'static str) {
        if self.name != name {
            self.name = name;
            // The Claude that waits already knows the other name.
            self.ready = None;
            // And so do the ears that wait.
            self.waiting = None;
        }
    }

    /// Lets you hear the chosen voice.
    pub fn try_voice(&self) {
        self.speaker.hush();
        self.speaker.say(&format!("Hi, I'm {}. This is how I sound.", self.name));
    }

    /// How loud you are, from 0 to 1.
    pub fn level(&self) -> f32 {
        let level = self.ear.as_ref().map_or(0, |e| e.listening.level.load(SeqCst));
        // Ears are like this too: twice as loud is only one step more.
        ((level as f32 / 60.0).max(1.0).log2() / 6.5).min(1.0)
    }

    /// Turns the microphone off. The words so far stay in the box.
    pub fn stop_listening(&mut self) {
        self.ear = None;
        self.again = false;
    }

    fn hear(&mut self, ctx: &Context) {
        let Some(ear) = &mut self.ear else { return };
        let mut ended = false;
        let mut goodbye = false;
        while let Ok(heard) = ear.listening.heard.try_recv() {
            if heard == Heard::Speaking {
                (ear.last, ear.sure) = (Instant::now(), false);
                continue;
            }
            if matches!(&heard, Heard::Sure(text) if text.is_empty()) {
                // It was only a noise.
                ear.sure = true;
                continue;
            }
            if let (true, Heard::Maybe(text) | Heard::Sure(text)) = (ear.again, &heard)
                && ear.text.trim().is_empty()
            {
                goodbye |= matches!(heard, Heard::Sure(_)) && is_goodbye(text);
                if is_noise(text) {
                    self.input.clone_from(&ear.text);
                    continue;
                }
            }
            ear.last = Instant::now();
            match heard {
                Heard::Speaking | Heard::Called => {}
                Heard::Maybe(text) => {
                    ear.sure = false;
                    self.input = joined(&ear.text, &text);
                }
                Heard::Sure(text) => {
                    ear.sure = true;
                    ear.text = joined(&ear.text, &text);
                    self.input.clone_from(&ear.text);
                }
                Heard::Ended(problem) => {
                    self.trouble = problem;
                    ended = true;
                    continue;
                }
            }
            self.spoken = true;
        }
        if goodbye {
            self.input.clear();
            self.spoken = false;
            self.ear = None;
            return;
        }
        let patience = if ear.again { WAIT } else { SILENCE };
        if !ended && ear.last.elapsed() > patience {
            if !self.spoken && !ear.again {
                self.trouble =
                    Some("I didn't hear anything. Check that your microphone is on.".into());
            }
            ended = true;
        }
        let paused = ear.sure && ear.last.elapsed() > ear.listening.pause;
        let said = !self.input.trim().is_empty();
        if self.talk.is_some() && said && self.trouble.is_none() && (paused || ended) {
            self.send_talk(ctx);
        } else if ended {
            self.ear = None;
        }
    }

    /// After a spoken question and its answer, the microphone turns on again by itself.
    fn go_on(&mut self, ctx: &Context) {
        if !self.again || self.thinking() || self.speaker.busy() || self.ear.is_some() {
            self.quiet = None;
            return;
        }
        if !self.can_listen() {
            self.again = false;
        } else if self.quiet.get_or_insert_with(Instant::now).elapsed() > FADE {
            self.spoken = false;
            self.start_listening(ctx);
        } else {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Waits for "Hey" and her name while nothing else needs the microphone or the speakers.
    fn wait_for_name(&mut self, ctx: &Context) {
        let busy = self.ear.is_some() || self.talk.is_some() || self.thinking() || self.speaker.busy();
        let tired = self.deaf.is_some_and(|t| t.elapsed() < Duration::from_secs(30));
        if !self.wake_word || busy || tired || !self.can_listen() {
            self.waiting = None;
            return;
        }
        let Some(waiting) = &self.waiting else {
            if whisper::can_wait() {
                let ctx = ctx.clone();
                let wake = move || ctx.request_repaint();
                self.waiting = Some(voice::listen(self.speech, Some(self.name), wake));
            } else {
                self.deaf = Some(Instant::now());
            }
            return;
        };
        match waiting.heard.try_recv() {
            Ok(Heard::Called) => {
                // The microphone stays on, so you can go on speaking at once.
                let waiting = self.waiting.take();
                self.woke = true;
                if self.can_talk() && let Some(listening) = waiting {
                    self.speaker.hush();
                    self.begin_talk();
                    self.listen_to(listening);
                }
            }
            Ok(Heard::Ended(Some(_))) => (self.waiting, self.deaf) = (None, Some(Instant::now())),
            Ok(_) | Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.waiting = None,
        }
    }

    fn can_talk(&self) -> bool {
        *self.connection.lock().unwrap() == Connection::Connected
    }

    /// Puts what was in the box aside, for a talk through the pill.
    fn begin_talk(&mut self) {
        self.unsaid.clear();
        self.trouble = None;
        let before = std::mem::take(&mut self.input);
        self.talk.get_or_insert_with(String::new).push_str(&before);
        self.spoken = false;
    }

    /// Is the microphone on for her name?
    pub fn waits_for_name(&self) -> bool {
        self.waiting.is_some()
    }

    fn send_talk(&mut self, ctx: &Context) {
        let text = std::mem::take(&mut self.input);
        self.send(ctx, text.trim().into());
    }

    /// The microphone on the pill. False when Claude isn't connected yet.
    pub fn press_microphone(&mut self, ctx: &Context) -> bool {
        if !self.can_talk() {
            return false;
        }
        if self.ear.is_none() && !self.ears_ready {
            self.needs_ears = true;
            return true;
        }
        if let Some(ear) = &self.ear {
            // You are done. The last words may still be on their way.
            if !ear.sure && ear.listening.finish() {
                return true;
            }
            if self.input.trim().is_empty() {
                self.end_talk();
            } else {
                self.send_talk(ctx);
            }
            return true;
        }
        if self.running.take().is_some() {
            self.approvals.close();
            self.messages.push((From::Note, "Stopped".into()));
        }
        self.begin_talk();
        self.start_listening(ctx);
        true
    }

    /// Goes back to the chat in the panel. What you were writing there returns.
    pub fn end_talk(&mut self) {
        let Some(before) = self.talk.take() else {
            return;
        };
        self.stop_listening();
        self.trouble = None;
        self.input = joined(&before, &self.input);
    }

    /// The panel gives way to the pill. Words already spoken in the panel stay in its box.
    pub fn end_talk_in_panel(&mut self) {
        if self.talk.is_none() {
            self.stop_listening();
        }
    }

    /// Closes the talk, and stops an answer that is still coming.
    pub fn dismiss_talk(&mut self) {
        if self.running.take().is_some() {
            self.approvals.close();
            self.messages.push((From::Note, "Stopped".into()));
        }
        self.input.clear();
        self.unsaid.clear();
        self.speaker.hush();
        self.end_talk();
    }

    /// Without a microphone, nothing offers to listen.
    pub fn can_listen(&self) -> bool {
        self.microphone.load(SeqCst)
    }

    pub fn listening(&self) -> bool {
        self.ear.is_some()
    }

    pub fn talk(&self) -> Option<Talk> {
        self.talk.as_ref()?;
        if let Some(ear) = &self.ear
            && (!ear.again || !self.input.is_empty())
        {
            return Some(Talk::Listening(self.input.clone()));
        }
        if let Some(trouble) = &self.trouble {
            return Some(Talk::Trouble(trouble.clone()));
        }
        let asked = self
            .messages
            .iter()
            .rposition(|(from, _)| *from == From::You)?;
        let after = &self.messages[asked + 1..];
        if let Some((_, problem)) = after.iter().find(|(from, _)| *from == From::Problem) {
            return Some(Talk::Trouble(problem.clone()));
        }
        let answer = after
            .iter()
            .filter(|(from, text)| *from == From::Sali && !text.is_empty());
        let answer: Vec<_> = answer.map(|(_, text)| text.trim()).collect();
        if answer.is_empty() && self.thinking() {
            return Some(Talk::Thinking(self.messages[asked].1.clone()));
        }
        if self.ear.is_some() {
            return Some(Talk::Again(answer.join("\n\n")));
        }
        let done = !self.thinking() && !self.speaker.busy();
        Some(Talk::Answer(answer.join("\n\n"), done))
    }

    fn say(&mut self, more: &str) {
        if self.answer_aloud {
            self.unsaid.push_str(more);
            if let Some(text) = voice::finished(&mut self.unsaid) {
                self.speaker.say(&text);
            }
        }
    }

    fn say_rest(&mut self) {
        let rest = std::mem::take(&mut self.unsaid);
        self.speaker.say(&rest);
    }

    fn clear(&mut self) {
        self.messages.clear();
        self.session = None;
        self.clearing = false;
        self.unsaid.clear();
        self.speaker.hush();
        self.again = false;
    }

    pub fn poll(&mut self, ctx: &Context, now: f64) {
        self.hear(ctx);
        self.go_on(ctx);
        self.wait_for_name(ctx);
        // You didn't ask anything after all. The Claude that waits needs a lot of memory.
        let session = self.session.as_deref();
        if self.ear.is_none() && self.ready.as_ref().is_some_and(|r| !r.fits(session)) {
            self.ready = None;
        }
        let Some((_, events)) = &self.running else {
            return;
        };
        let events: Vec<_> = events.try_iter().collect();
        for event in events {
            match event {
                Event::Session(id) => self.session = Some(id),
                Event::Break => {
                    self.say_rest();
                    self.messages.push((From::Sali, String::new()));
                }
                Event::Text(text) => {
                    self.last_text = now;
                    self.say(&text);
                    match self.messages.last_mut() {
                        Some((From::Sali, last)) => last.push_str(&text),
                        _ => self.messages.push((From::Sali, text)),
                    }
                }
                Event::Tool(name) => self.messages.push((From::Note, describe(&name).into())),
                Event::Done(problem) => {
                    self.running = None;
                    self.approvals.close();
                    self.say_rest();
                    self.again &= !self.stopped && problem.is_none();
                    if self.stopped {
                        self.messages.push((From::Note, "Stopped".into()));
                    } else if let Some(problem) = problem {
                        self.messages.push((From::Problem, problem));
                    }
                }
            }
        }
    }

    fn install(&self, ctx: &Context) {
        *self.connection.lock().unwrap() = Connection::Installing;
        let (shared, ctx) = (self.connection.clone(), ctx.clone());
        std::thread::spawn(move || {
            let now = claude::install();
            *shared.lock().unwrap() = now;
            ctx.request_repaint();
        });
    }

    fn send(&mut self, ctx: &Context, text: String) {
        self.messages.push((From::You, text.clone()));
        self.stopped = false;
        self.stop_listening();
        self.speaker.hush();
        self.unsaid.clear();
        self.trouble = None;
        let by_voice = std::mem::take(&mut self.spoken);
        self.answer_aloud = self.aloud || by_voice;
        self.again = by_voice && self.keep_listening;
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        self.approvals.open();
        let session = self.session.as_deref();
        let ready = self.ready.take().filter(|r| r.fits(session));
        let ready = ready.map_or_else(|| claude::prepare(self.name, session, &self.bridge, &self.helper), Ok);
        let started = ready.and_then(|ready| {
            claude::send(&text, ready, move |event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            })
        });
        match started {
            Ok(running) => self.running = Some((running, rx)),
            Err(e) => {
                self.approvals.close();
                self.messages.push((From::Problem, e.to_string()));
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let connection = *self.connection.lock().unwrap();
        let c = theme::colors(ui);
        match connection {
            Connection::Connected => self.conversation(ui),
            Connection::Checking => {
                theme::says_status(ui, c.warn, "Checking your Claude connection…");
                theme::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new().size(18.0));
                        ui.label(muted("If a sign-in window opened, finish there."));
                    });
                });
            }
            Connection::Installing => {
                theme::says_status(ui, c.warn, "Installing Claude Code…");
                theme::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new().size(18.0));
                        ui.label("This can take a few minutes.");
                    });
                    ui.label(muted("You can close this panel. Next, you sign in."));
                });
            }
            Connection::NotInstalled | Connection::InstallFailed => {
                let failed = connection == Connection::InstallFailed;
                let (says, text, button) = if failed {
                    (
                        "Claude Code wasn't installed.",
                        "Check your internet connection and free disk space, then try again. The setup page has other ways to install it.",
                        "Try again",
                    )
                } else {
                    (
                        "Install Claude Code to chat with me.",
                        "I get it from Anthropic and install it for you. Then you sign in with your paid Claude plan or Console account.",
                        "Install",
                    )
                };
                theme::says_status(ui, c.warn, says);
                theme::card(ui, |ui| {
                    ui.label(text);
                    ui.label(muted(
                        "The download is over 300 MB. Monitor and Clean work without it.",
                    ));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if theme::filled(ui, icon::DOWNLOAD, button, true).clicked() {
                            self.install(ui.ctx());
                        }
                        if theme::subtle_button(ui, icon::GLOBE, "Setup page").clicked() {
                            ui.ctx().open_url(OpenUrl::new_tab(claude::SETUP_PAGE));
                        }
                        if theme::subtle_button(ui, icon::REFRESH, "Check again").clicked() {
                            self.check(ui.ctx(), false);
                        }
                    });
                });
            }
            Connection::SignedOut => {
                theme::says_status(ui, c.warn, "Sign in to Claude to start chatting.");
                theme::card(ui, |ui| {
                    ui.label("Claude opens its own sign-in window. Sali never sees your password or token.");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if theme::filled(ui, icon::PERSON, "Sign in", true).clicked() {
                            self.check(ui.ctx(), true);
                        }
                        if theme::subtle_button(ui, icon::REFRESH, "Check again").clicked() {
                            self.check(ui.ctx(), false);
                        }
                    });
                });
            }
        }
    }

    fn conversation(&mut self, ui: &mut Ui) {
        let c = theme::colors(ui);
        if self.clearing {
            let detail = "This deletes the conversation you see here. It can't be undone.";
            match theme::sure(ui, "Clear this chat?", detail, "Clear chat") {
                Some(true) => self.clear(),
                Some(false) => self.clearing = false,
                None => {}
            }
        }
        let listening = self.ear.is_some();
        let note = if listening || self.trouble.is_some() {
            40.0
        } else {
            0.0
        };
        let height = (ui.available_height() - 92.0 - note).max(90.0);
        let mut read_aloud = None;
        ScrollArea::vertical()
            .id_salt("chat")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if self.messages.is_empty() {
                    self.welcome(ui);
                }
                let speaking = self.speaker.busy();
                for (i, (from, text)) in self.messages.iter().enumerate() {
                    match from {
                        _ if text.is_empty() => {}
                        From::Note => {
                            theme::icon_line(ui, icon::CHECK, c.good, muted(text.as_str()));
                            ui.add_space(4.0);
                        }
                        From::Problem => {
                            Frame::new()
                                .fill(c.card)
                                .stroke(Stroke::new(1.0, c.danger))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.label(strong(text.clone()).color(c.danger));
                                });
                            ui.add_space(4.0);
                        }
                        From::You => message_bubble(ui, true, true, text, None),
                        From::Sali => {
                            let next = self.messages[i + 1..].iter().find(|(_, t)| !t.is_empty());
                            let last = next.is_none_or(|(from, _)| *from != From::Sali);
                            message_bubble(ui, false, last, text, None);
                            if next.is_some() || self.thinking() {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if theme::tiny_button(ui, icon::COPY, "Copy").clicked() {
                                    ui.ctx().copy_text(text.clone());
                                }
                                let (picture, tip) = if speaking {
                                    (icon::STOP, "Stop reading")
                                } else {
                                    (icon::SPEAKER, "Read aloud")
                                };
                                if theme::tiny_button(ui, picture, tip).clicked() {
                                    read_aloud = Some(text.clone());
                                }
                            });
                        }
                    }
                }
                if self.thinking() {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new().size(15.0));
                        ui.label(muted("Sali is thinking…"));
                    });
                }
            });

        if let Some(text) = read_aloud {
            let speaking = self.speaker.busy();
            self.speaker.hush();
            if !speaking {
                self.speaker.say(&text);
            }
        }

        ui.add_space(6.0);
        if let Some(trouble) = &self.trouble {
            theme::icon_line(ui, icon::WARNING, c.warn, muted(trouble));
        } else if listening {
            let text = muted("I'm listening. Your voice stays on this PC.");
            theme::icon_line(ui, icon::MIC, c.accent, text);
        }
        let line = if listening {
            Stroke::new(1.6, c.accent)
        } else {
            Stroke::new(1.0, c.line)
        };
        Frame::new()
            .fill(c.card)
            .stroke(line)
            .corner_radius(18)
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                let hint = if listening {
                    "Speak now…"
                } else {
                    "Ask Sali anything about your PC…"
                };
                let input = ui.add(
                    TextEdit::singleline(&mut self.input)
                        .hint_text(hint)
                        .frame(Frame::NONE)
                        .margin(Margin::symmetric(4, 4))
                        .desired_width(f32::INFINITY),
                );
                if input.changed() {
                    // Typing takes over from speaking.
                    self.stop_listening();
                }
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.horizontal(|ui| {
                    if !self.messages.is_empty()
                        && !self.thinking()
                        && theme::subtle_button(ui, icon::DELETE, "Clear chat").clicked()
                    {
                        self.clearing = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.thinking() {
                            if theme::subtle_button(ui, icon::STOP, "Stop").clicked() {
                                self.stopped = true;
                                self.speaker.hush();
                                self.answer_aloud = false;
                                self.unsaid.clear();
                                self.approvals.close();
                                if let Some((running, _)) = &self.running {
                                    running.stop();
                                }
                            }
                        } else {
                            let text = self.input.trim().to_string();
                            let clicked =
                                theme::filled(ui, icon::SEND, "Send", !text.is_empty()).clicked();
                            if (clicked || enter) && !text.is_empty() {
                                self.input.clear();
                                self.send(ui.ctx(), text);
                                input.request_focus();
                            }
                            if listening {
                                if theme::subtle_button(ui, icon::STOP, "Done").clicked() {
                                    let coming = self.ear.as_ref();
                                    if !coming.is_some_and(|e| !e.sure && e.listening.finish()) {
                                        self.stop_listening();
                                    }
                                }
                            } else if self.can_listen()
                                && theme::icon_button(ui, icon::MIC, "Speak").clicked()
                            {
                                if self.ears_ready {
                                    self.start_listening(ui.ctx());
                                } else {
                                    self.needs_ears = true;
                                }
                            }
                        }
                    });
                });
            });
    }

    fn welcome(&mut self, ui: &mut Ui) {
        let c = theme::colors(ui);
        theme::says_status(ui, c.good, "What would you like to check together?");
        ui.label(theme::quiet(
            "I can inspect your PC's load, running apps and cache folders, and I always ask before closing or deleting anything.",
        ));
        ui.add_space(8.0);
        for (picture, idea) in [
            (icon::MONITOR, "Why is my PC slow?"),
            (icon::BROOM, "What can I safely clean?"),
            (icon::MEMORY, "Which apps use the most memory?"),
            (icon::MUSIC, "Do a little dance for me!"),
        ] {
            let picture = theme::symbol(picture, 15.0).color(c.accent);
            let btn = Button::new((picture, RichText::new(idea).color(c.ink), Atom::grow()))
                .fill(c.card)
                .stroke(Stroke::new(1.0, c.line))
                .corner_radius(10)
                .min_size(vec2(ui.available_width(), 34.0));
            if ui.add(btn).clicked() {
                self.send(ui.ctx(), idea.into());
            }
        }
    }
}

fn describe(tool: &str) -> &'static str {
    match tool {
        "device_status" => "Checked device status",
        "list_apps" => "Inspected running apps",
        "scan_caches" => "Scanned cache folders",
        "clean_caches" => "Requested cache cleanup",
        "close_app" => "Requested to close an app",
        "perform" => "Performed an animation",
        "add_note" => "Saved a note",
        "list_notes" => "Looked at your notes",
        "set_sound" => "Changed the sound",
        "set_brightness" => "Changed the brightness",
        "open_app" => "Opened an app",
        "power" => "Requested lock, sleep or power off",
        "start_focus" => "Started the focus timer",
        "look_at_screen" => "Asked to see your screen",
        _ => "Used a helper tool",
    }
}

/// A small line inside a bubble: the time, and what became of the message.
pub(super) struct Foot {
    pub text: String,
    pub icon: Option<char>,
    /// In words, for the mouse pointer and screen readers.
    pub about: String,
}

/// One message. Messages of the same person in a row belong together, and only the last one has
/// the pointed corner.
pub(super) fn message_bubble(ui: &mut Ui, mine: bool, last: bool, text: &str, foot: Option<&Foot>) {
    const WIDEST: f32 = 262.0;
    let c = theme::colors(ui);
    let (fill, ink, quiet) = if mine {
        (c.accent, c.accent_ink, c.accent_ink.gamma_multiply(0.8))
    } else {
        (c.card, c.ink, c.muted)
    };
    let mut corners = CornerRadius::same(16);
    if last && mine {
        corners.se = 4;
    } else if last {
        corners.sw = 4;
    }
    let side = if mine { Align::Max } else { Align::Min };
    ui.with_layout(Layout::top_down(side), |ui| {
        let widest = WIDEST.min(ui.available_width() - 40.0);
        let font = TextStyle::Body.resolve(ui.style());
        let words = ui.painter().layout(text.into(), font, ink, widest);
        let small = TextStyle::Small.resolve(ui.style());
        let below = foot.map(|f| ui.painter().layout_no_wrap(f.text.clone(), small, quiet));
        let icon = foot.and_then(|f| f.icon);
        let extra = if icon.is_some() { 17.0 } else { 0.0 };
        let needed = below.as_ref().map_or(0.0, |b| b.size().x + extra);
        let width = words.size().x.max(needed).ceil() + 1.0;
        let bubble = Frame::new()
            .fill(fill)
            .stroke(if mine {
                Stroke::NONE
            } else {
                Stroke::new(1.0, c.line)
            })
            .corner_radius(corners)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.add(
                        Label::new(RichText::new(text).color(ink))
                            .wrap()
                            .selectable(true),
                    );
                });
                let (Some(below), Some(foot)) = (below, foot) else {
                    return;
                };
                let (rect, response) =
                    ui.allocate_exact_size(vec2(width, below.size().y), Sense::hover());
                let p = ui.painter();
                if let Some(icon) = icon {
                    let at = rect.right_center();
                    p.text(
                        at,
                        Align2::RIGHT_CENTER,
                        icon,
                        theme::icon_font(11.0),
                        quiet,
                    );
                }
                let at = rect.right_top() - vec2(below.size().x + extra, 0.0);
                p.galley(at, below, quiet);
                response.widget_info(|| {
                    let text = format!("{} {}", foot.text, foot.about);
                    WidgetInfo::labeled(Role::Label, true, text)
                });
                if !foot.about.is_empty() {
                    response.on_hover_text(&foot.about);
                }
            });
        // Text from somebody else can go straight to your clipboard.
        let bubble = bubble.response.rect;
        let near = bubble.with_max_x(bubble.right() + 34.0);
        if !mine && foot.is_some() && ui.rect_contains_pointer(near) {
            let size = vec2(24.0, 24.0);
            let at = bubble.right_center() + vec2(18.0, 0.0);
            let place = UiBuilder::new().max_rect(Rect::from_center_size(at, size));
            let copy = |ui: &mut Ui| theme::tiny_button(ui, icon::COPY, "Copy").clicked();
            if ui.new_child(place).scope(copy).inner {
                ui.ctx().copy_text(text.into());
            }
        }
    });
    ui.add_space(if last { 6.0 } else { 3.0 });
}

fn plain(text: &str) -> String {
    let keep = |c: &char| c.is_alphanumeric() || *c == ' ' || *c == '\'';
    text.to_lowercase()
        .chars()
        .filter(keep)
        .collect::<String>()
        .trim()
        .into()
}

/// Ends a talk that goes on by itself.
fn is_goodbye(text: &str) -> bool {
    [
        "stop",
        "stop listening",
        "bye",
        "goodbye",
        "good bye",
        "bye bye",
        "thanks",
        "thank you",
        "that's all",
        "that is all",
        "never mind",
        "නවත්වන්න",
        "නවතින්න",
        "ස්තූතියි",
        "ස්තුතියි",
    ]
    .iter()
    .any(|word| plain(word) == plain(text))
}

/// Speech recognition makes such words out of coughs, steps and music. Nobody pressed the
/// microphone, so they must not become a question.
fn is_noise(text: &str) -> bool {
    plain(text).split(' ').all(|word| {
        [
            "", "a", "ah", "you", "an", "and", "at", "but", "eh", "er", "hm", "him", "huh", "i", "if",
            "in", "it", "mm", "of", "oh", "on", "that", "the", "to", "uh", "um",
        ]
        .contains(&word)
    })
}

/// Joins what was written before with what was just said.
fn joined(before: &str, said: &str) -> String {
    match (before.trim_end(), said.trim()) {
        ("", said) => said.into(),
        (before, "") => before.into(),
        (before, said) => format!("{before} {said}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat() -> (Chat, Context) {
        let approvals = Approvals::default();
        let tools = crate::tools::Tools {
            monitor: crate::monitor::Monitor::start(),
            approvals: approvals.clone(),
            jobs: Default::default(),
            act: Default::default(),
            wake: Arc::new(|| {}),
        };
        let bridge = crate::bridge::start(tools).unwrap();
        let helper = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/sali.exe");
        let ctx = Context::default();
        let mut chat = Chat::new(&ctx, bridge, helper, approvals);
        chat.connection = Arc::new(Mutex::new(Connection::Connected));
        (chat, ctx)
    }

    /// Presses the pill's microphone, and gives Sali pretended ears.
    fn press(chat: &mut Chat, ctx: &Context) -> std::sync::mpsc::Sender<Heard> {
        assert!(chat.press_microphone(ctx));
        let (say, ears) = voice::pretend();
        chat.ear.as_mut().unwrap().listening = ears;
        say
    }

    #[test]
    fn a_talk_through_the_pill_keeps_what_you_were_writing() {
        let (mut chat, ctx) = chat();
        *chat.connection.lock().unwrap() = Connection::SignedOut;
        assert!(!chat.press_microphone(&ctx), "sign in first");
        *chat.connection.lock().unwrap() = Connection::Connected;

        chat.input = "half a thought".into();
        let say = press(&mut chat, &ctx);
        assert_eq!(chat.talk(), Some(Talk::Listening(String::new())));
        say.send(Heard::Maybe("what is".into())).unwrap();
        chat.poll(&ctx, 0.0);
        assert_eq!(chat.talk(), Some(Talk::Listening("what is".into())));
        chat.ear.as_mut().unwrap().last -= Duration::from_secs(3);
        chat.poll(&ctx, 0.0);
        assert!(chat.listening(), "these words can still change");
        chat.dismiss_talk();
        assert!(chat.talk().is_none() && !chat.listening() && chat.messages.is_empty());
        assert_eq!(chat.input, "half a thought");

        let say = press(&mut chat, &ctx);
        let why = Some("no microphone".to_string());
        say.send(Heard::Ended(why)).unwrap();
        chat.poll(&ctx, 0.0);
        assert_eq!(chat.talk(), Some(Talk::Trouble("no microphone".into())));
        chat.end_talk();
        assert_eq!(chat.input, "half a thought");
    }

    #[test]
    fn a_question_waits_for_words_that_are_still_coming() {
        let (mut chat, ctx) = chat();
        chat.start_listening(&ctx);
        chat.talk = Some(String::new());
        let (say, ears) = voice::pretend();
        chat.ear.as_mut().unwrap().listening = ears;
        say.send(Heard::Sure("Close".into())).unwrap();
        say.send(Heard::Speaking).unwrap();
        chat.poll(&ctx, 0.0);
        chat.ear.as_mut().unwrap().last -= Duration::from_secs(3);
        chat.poll(&ctx, 0.0);
        assert!(chat.listening() && chat.messages.is_empty(), "more is coming");
        say.send(Heard::Sure(String::new())).unwrap();
        chat.poll(&ctx, 0.0);
        assert!(!chat.messages.is_empty(), "that was only a noise");
    }

    #[test]
    fn listens_again_after_an_answer() {
        let (mut chat, ctx) = chat();
        chat.talk = Some(String::new());
        chat.messages = vec![(From::You, "Hi".into()), (From::Sali, "Hello!".into())];
        let listens_again = |chat: &mut Chat| {
            chat.microphone.store(true, SeqCst);
            chat.again = true;
            chat.poll(&ctx, 0.0);
            assert!(!chat.listening(), "her voice fades first");
            chat.quiet = Some(Instant::now() - FADE * 2);
            chat.microphone.store(true, SeqCst);
            chat.poll(&ctx, 0.0);
            let (say, ears) = voice::pretend();
            chat.ear.as_mut().unwrap().listening = ears;
            say
        };
        let say = listens_again(&mut chat);
        assert_eq!(chat.talk(), Some(Talk::Again("Hello!".into())));
        say.send(Heard::Sure("The".into())).unwrap();
        chat.poll(&ctx, 0.0);
        assert!(chat.input.is_empty(), "a cough is no question");
        say.send(Heard::Maybe("the disk".into())).unwrap();
        chat.poll(&ctx, 0.0);
        assert_eq!(chat.talk(), Some(Talk::Listening("the disk".into())));
        chat.stop_listening();
        chat.input.clear();

        let say = listens_again(&mut chat);
        say.send(Heard::Sure("Thank you.".into())).unwrap();
        chat.poll(&ctx, 0.0);
        assert!(!chat.listening() && !chat.again, "goodbye");
        assert_eq!(chat.talk(), Some(Talk::Answer("Hello!".into(), true)));

        let _say = listens_again(&mut chat);
        chat.ear.as_mut().unwrap().last -= WAIT * 2;
        chat.poll(&ctx, 0.0);
        assert_eq!(
            chat.talk(),
            Some(Talk::Answer("Hello!".into(), true)),
            "no complaint"
        );
        assert_eq!(chat.messages.len(), 2);
    }

    #[test]
    #[ignore = "needs a signed-in Claude CLI, and makes a sound"]
    fn live_talk_from_question_to_spoken_answer() {
        let (mut chat, ctx) = chat();
        let say = press(&mut chat, &ctx);
        let question = "Please answer with just these two words, hello there";
        say.send(Heard::Sure(question.into())).unwrap();
        let (mut seen, mut spoke) = (vec![], false);
        let start = Instant::now();
        loop {
            chat.poll(&ctx, start.elapsed().as_secs_f64());
            spoke |= chat.speaker.busy();
            let talk = chat.talk().unwrap();
            if seen.last() != Some(&talk) {
                seen.push(talk);
            }
            if matches!(seen.last(), Some(Talk::Answer(_, true) | Talk::Trouble(_))) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(50), "{seen:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("{:?} {seen:?}", start.elapsed());
        assert!(seen.contains(&Talk::Listening(question.into())));
        assert!(seen.contains(&Talk::Thinking(question.into())));
        let Some(Talk::Answer(text, true)) = seen.last() else {
            panic!("{seen:?}");
        };
        assert!(text.to_lowercase().contains("hello there") && spoke);
    }

    #[test]
    fn spoken_words_follow_written_ones() {
        assert_eq!(joined("", " hello "), "hello");
        assert_eq!(joined("Say ", "hello"), "Say hello");
        assert_eq!(joined("Say", ""), "Say");
    }
}
