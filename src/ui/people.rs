//! The People tab: encrypted chat and files between people on the same network.

use super::chat::{Foot, message_bubble};
use super::files::{self, Act};
use super::profile::{self, Editor};
use super::theme::{self, card, icon, muted, strong};
use crate::lan::{
    self, Chat, Config, Key, LONGEST_TEXT, Lan, MOST_FILES, Message, Person, State, To,
};
use crate::memo::{self, Player, Recording};
use crate::shell;
use eframe::egui::{
    self, Align, Button, Context, Frame, Label, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, pos2, vec2,
};
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex};

pub struct People {
    /// The reason when the saved chats can't be opened. They are left as they are.
    lan: Result<Lan, String>,
    open: Option<To>,
    profile: Editor,
    input: String,
    /// Chosen, but not sent yet.
    files: Vec<PathBuf>,
    /// Files that come from Windows' chooser.
    picked: Arc<Mutex<Vec<PathBuf>>>,
    /// Who gets the files, when several people do.
    ticked: Vec<Key>,
    safety: bool,
    /// You want to clear the chat (false) or delete it (true), and haven't confirmed it yet.
    clearing: Option<bool>,
    /// What you look for in the list.
    find: String,
    problem: Option<String>,
    player: Player,
    recording: Option<Recording>,
    /// Is there a microphone to record with?
    pub microphone: bool,
}

/// What was pressed while the chats were being drawn.
enum Pressed {
    Open(To),
    Back,
    Safety,
    /// Or delete the whole chat.
    Clear(bool),
    Checked(Key, bool),
    Blocked(Key, bool),
    Retry(To, String),
    Online(bool),
    Pick,
    File(To, Act),
}

impl People {
    pub fn new(ctx: &Context) -> Self {
        let ctx = ctx.clone();
        let lan = lan::saved_chats()
            .and_then(|file| Lan::open(file, Config::default(), move || ctx.request_repaint()))
            .map_err(|e| format!("{e:#}"));
        let saved = lan.as_ref().map_or_else(
            |_| Default::default(),
            |l| l.read(|s| (s.name.clone(), s.look.clone())),
        );
        let (mut name, look) = saved;
        if name.is_empty() {
            name = std::env::var("USERNAME").unwrap_or_default();
        }
        Self {
            lan,
            open: None,
            profile: Editor::new(name, look),
            input: String::new(),
            files: vec![],
            picked: Default::default(),
            ticked: vec![],
            safety: false,
            clearing: None,
            find: String::new(),
            problem: None,
            player: Player::default(),
            recording: None,
            microphone: false,
        }
    }

    /// Stops the microphone without sending anything.
    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    pub fn stop_recording(&mut self) {
        self.recording = None;
    }

    /// Shows a voice message that is being recorded, and sends it.
    fn record(&mut self, ui: &mut Ui, lan: &Lan, to: To) {
        let Some(recording) = &self.recording else {
            return;
        };
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        match recording.file.try_recv() {
            Ok(result) => {
                let sent = result.and_then(|f| lan.send_files(to, &[f]).map_err(|e| e.to_string()));
                self.problem = sent.err();
                self.recording = None;
                return;
            }
            Err(TryRecvError::Disconnected) => self.recording = None,
            Err(TryRecvError::Empty) => {}
        }
        let Some(recording) = &self.recording else {
            return;
        };
        let c = theme::colors(ui);
        let time = memo::length(recording.seconds());
        let mut cancel = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::filled(ui, icon::SEND, "Send", true).clicked() {
                recording.finish();
            }
            cancel = theme::icon_button(ui, icon::DELETE, "Don't send it").clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(theme::symbol(icon::MIC, 15.0).color(c.danger));
                ui.label(strong(format!("Recording {time}")));
            });
        });
        if cancel {
            self.recording = None;
        }
    }

    /// The text you copied goes into the box, so that you see it before you send it.
    fn paste_copied(&mut self) {
        self.problem = match crate::clipboard::text() {
            None => Some("There is no text to send. Passwords that are marked as private aren't used.".into()),
            Some(text) if text.chars().count() > LONGEST_TEXT => {
                Some("The copied text is too long for a message. Send it as a file.".into())
            }
            Some(text) => {
                self.input = text;
                None
            }
        };
    }

    /// Adds a picture of the screen to the files you are about to send.
    fn take_picture(&self, ctx: &Context) {
        let (picked, ctx) = (self.picked.clone(), ctx.clone());
        std::thread::spawn(move || {
            let file = crate::control::screenshot().and_then(|picture| {
                let file = memo::outgoing("Screenshot", "png")?;
                picture.save(&file)?;
                Ok(file)
            });
            if let Ok(file) = file {
                picked.lock().unwrap().push(file);
            }
            ctx.request_repaint();
        });
    }

    /// Nobody has introduced themselves on this PC yet.
    pub fn is_new(&self) -> bool {
        let lan = self.lan.as_ref();
        lan.is_ok_and(|l| l.read(|s| s.name.is_empty()))
    }

    /// The first page anybody sees.
    pub fn welcome(&mut self, ui: &mut Ui) {
        let Ok(lan) = self.lan.clone() else { return };
        theme::says(ui, "Hello, I'm Sali. What's your name?");
        ScrollArea::vertical().id_salt("welcome").show(ui, |ui| {
            card(ui, |ui| {
                let key = lan.read(|s| s.public);
                self.profile.show(ui, key);
            });
            ui.add_space(4.0);
            card(ui, |ui| {
                ui.checkbox(
                    &mut self.profile.share,
                    "Chat and share files on this network",
                );
                ui.label(muted(
                    "People on this network who use Sali will see your name and icon. Everything you send is encrypted. You can go offline at any time under People.",
                ));
            });
            ui.add_space(6.0);
            if theme::filled(ui, None, "Start", self.profile.ready()).clicked() {
                lan.set_profile(&self.profile.name, self.profile.look.clone());
                if self.profile.share {
                    lan.start(&self.profile.name);
                }
            }
        });
    }

    /// Your name and icon, for the Settings page.
    pub fn settings(&mut self, ui: &mut Ui) {
        let Ok(lan) = self.lan.clone() else { return };
        card(ui, |ui| {
            theme::heading(ui, icon::PERSON, "You");
            let (key, name) = lan.read(|s| (s.public, s.name.clone()));
            if self.profile.show(ui, key) {
                lan.set_profile(&name, self.profile.look.clone());
            }
            let new = self.profile.name.trim() != name;
            if new && theme::filled(ui, icon::CHECK, "Save name", self.profile.ready()).clicked() {
                lan.set_profile(&self.profile.name, self.profile.look.clone());
                self.profile.name = lan.read(|s| s.name.clone());
            }
        });
        ui.add_space(4.0);
    }

    /// Goes straight to a chat.
    pub fn go_to(&mut self, to: To) {
        self.open = Some(to);
        self.safety = false;
        self.clearing = None;
        self.problem = None;
        self.input.clear();
        self.files.clear();
        self.recording = None;
    }

    /// The newest message nobody has read: its chat, who wrote it, and the text.
    pub fn newest_unread(&self) -> Option<(To, String, String)> {
        self.lan.as_ref().ok()?.read(|s| {
            let people = s.people.iter().filter(|p| !p.blocked);
            let chats = people.map(|p| (To::Person(p.key), &p.chat));
            let (to, m) = chats
                .chain([(To::Everyone, &s.everyone)])
                .filter(|(_, chat)| chat.unread > 0)
                .filter_map(|(to, chat)| Some((to, chat.messages.back()?)))
                .max_by(|(_, a), (_, b)| a.when.cmp(&b.when))?;
            let writer = m.from.and_then(|key| s.person(key));
            let name = writer.map_or(m.name.clone(), |p| shown_name(s, p));
            let title = match to {
                To::Everyone => format!("{name} to everyone"),
                To::Person(_) => name,
            };
            Some((to, title, preview(m)))
        })
    }

    /// Is there nothing new in this chat?
    pub fn is_read(&self, to: To) -> bool {
        self.lan.as_ref().is_ok_and(|l| {
            l.read(|s| match to {
                To::Everyone => s.everyone.unread == 0,
                To::Person(key) => s.person(key).is_none_or(|p| p.blocked || p.chat.unread == 0),
            })
        })
    }

    pub fn unread(&self) -> usize {
        self.lan.as_ref().map_or(0, |l| l.read(State::unread))
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let lan = match &self.lan {
            Ok(lan) => lan.clone(),
            Err(e) => {
                theme::says(ui, "I can't open your saved chats.");
                ui.label(e);
                ui.label(muted(
                    "They are encrypted for the Windows account that made them. Nothing was changed.",
                ));
                return;
            }
        };
        if lan.read(State::is_new) {
            self.turn_on(ui, &lan);
            return;
        }
        let online = lan.read(|s| s.on);
        if online {
            self.collect(ui);
        }
        let mut pressed = None;
        match self.open {
            None if !self.files.is_empty() => self.send_to_several(ui, &lan),
            None => lan.read(|s| list(ui, s, &mut self.find, &mut pressed)),
            Some(to) => {
                lan.mark_read(to);
                self.conversation(ui, &lan, to, &mut pressed);
            }
        }
        match pressed {
            None => {}
            Some(Pressed::Open(to)) => self.go_to(to),
            Some(Pressed::Back) if self.safety => self.safety = false,
            Some(Pressed::Back) => (self.open, self.recording) = (None, None),
            Some(Pressed::Safety) => (self.safety, self.clearing) = (true, None),
            Some(Pressed::Clear(whole)) => self.clearing = Some(whole),
            Some(Pressed::Checked(key, on)) => lan.set_checked(key, on),
            Some(Pressed::Blocked(key, on)) => lan.set_blocked(key, on),
            Some(Pressed::Retry(to, id)) => lan.retry(to, &id),
            Some(Pressed::Online(true)) => lan.start(&lan.read(|s| s.name.clone())),
            Some(Pressed::Online(false)) => {
                lan.stop();
                self.files.clear();
                self.problem = None;
            }
            Some(Pressed::Pick) => {
                let (picked, ctx) = (self.picked.clone(), ui.ctx().clone());
                shell::pick(false, move |files| {
                    picked.lock().unwrap().extend(files);
                    ctx.request_repaint();
                });
            }
            Some(Pressed::File(to, act)) => match act {
                Act::Accept(from, id) => lan.accept(to, from, &id),
                Act::Decline(from, id) => lan.decline(to, from, &id),
                Act::Stop(from, id) => lan.stop_file(&id, from),
                Act::StopSharing(id) => lan.stop_sharing(to, &id),
                Act::Show(path) => shell::show_in_folder(&path),
                Act::Quiet => self.player.stop(),
                Act::Play(path) => {
                    let ctx = ui.ctx().clone();
                    let played = self.player.play(&path, move || ctx.request_repaint());
                    self.problem = played.err().map(|e| e.to_string());
                }
            },
        }
        let over = online && ui.input(|i| !i.raw.hovered_files.is_empty());
        if over {
            let c = theme::colors(ui);
            let (rect, p) = (ui.max_rect(), ui.painter());
            p.rect_filled(rect, 18, c.paper);
            let line = Stroke::new(2.0, c.accent);
            p.rect_stroke(rect, 18, line, egui::StrokeKind::Inside);
            let (middle, center) = (rect.center(), egui::Align2::CENTER_CENTER);
            let font = theme::icon_font(34.0);
            p.text(
                middle - vec2(0.0, 24.0),
                center,
                icon::UPLOAD,
                font,
                c.accent,
            );
            let font = egui::FontId::new(16.0, theme::bold());
            p.text(
                middle + vec2(0.0, 16.0),
                center,
                "Drop files to send them",
                font,
                c.ink,
            );
        }
    }

    /// Takes in files from the chooser, and files dropped on the panel.
    fn collect(&mut self, ui: &Ui) {
        let mut new = std::mem::take(&mut *self.picked.lock().unwrap());
        ui.input(|i| {
            let dropped = i.raw.dropped_files.iter();
            new.extend(dropped.map(|f| f.path().to_path_buf()));
        });
        for file in new {
            if self.files.len() == MOST_FILES {
                self.problem = Some(format!("You can send {MOST_FILES} files at once."));
            } else if !self.files.contains(&file) {
                self.files.push(file);
            }
        }
    }

    fn chosen(&mut self, ui: &mut Ui) {
        let list = ScrollArea::vertical().id_salt("files").max_height(118.0);
        let out = list.show(ui, |ui| files::chosen(ui, &self.files)).inner;
        if let Some(i) = out {
            self.files.remove(i);
            self.problem = None;
        }
    }

    fn send_to_several(&mut self, ui: &mut Ui, lan: &Lan) {
        theme::says(ui, "Who should get this?");
        card(ui, |ui| self.chosen(ui));
        ui.add_space(4.0);
        let list = ScrollArea::vertical().id_salt("who").auto_shrink(false);
        list.max_height((ui.available_height() - 64.0).max(80.0))
            .show(ui, |ui| {
                lan.read(|s| {
                    let online = s.people.iter().filter(|p| p.online() && !p.blocked);
                    let online: Vec<_> = online.collect();
                    self.ticked.retain(|k| online.iter().any(|p| p.key == *k));
                    if online.is_empty() {
                        ui.label(theme::quiet("Nobody else is online."));
                    }
                    if online.len() > 1 {
                        let mut all = self.ticked.len() == online.len();
                        if ui.checkbox(&mut all, strong("Everyone online")).changed() {
                            self.ticked.clear();
                            if all {
                                self.ticked.extend(online.iter().map(|p| p.key));
                            }
                        }
                    }
                    for p in online {
                        ui.horizontal(|ui| {
                            let mut on = self.ticked.contains(&p.key);
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(30.0, 30.0), Sense::empty());
                            profile::face(ui, rect.center(), 14.0, &p.name, p.key, &p.look);
                            if ui.checkbox(&mut on, shown_name(s, p)).changed() {
                                self.ticked.retain(|k| *k != p.key);
                                if on {
                                    self.ticked.push(p.key);
                                }
                            }
                        });
                    }
                });
            });
        if let Some(problem) = &self.problem {
            ui.label(strong(problem));
        }
        ui.horizontal(|ui| {
            let text = match self.ticked.len() {
                0 => "Choose people".to_string(),
                1 => "Send to 1 person".into(),
                n => format!("Send to {n} people"),
            };
            if theme::filled(ui, icon::SEND, &text, !self.ticked.is_empty()).clicked() {
                let mut sent = Ok(());
                self.ticked.retain(|key| {
                    if sent.is_ok() {
                        sent = lan.send_files(To::Person(*key), &self.files);
                    }
                    sent.is_err()
                });
                self.problem = sent.err().map(|e| e.to_string());
                if self.problem.is_none() {
                    self.files.clear();
                }
            }
            if theme::subtle_button(ui, icon::CLOSE, "Cancel").clicked() {
                self.files.clear();
                self.problem = None;
            }
        });
    }

    fn turn_on(&mut self, ui: &mut Ui, lan: &Lan) {
        theme::says(ui, "Chat and share files on this network.");
        card(ui, |ui| {
            let name = lan.read(|s| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::empty());
                    profile::face(ui, rect.center(), 21.0, &s.name, s.public, &s.look);
                    ui.vertical(|ui| {
                        ui.add_space(4.0);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(Label::new(strong(&s.name).size(15.0)).truncate());
                        ui.label(muted("Others will see this name and icon."));
                    });
                });
                s.name.clone()
            });
            ui.add_space(4.0);
            if theme::filled(ui, icon::POWER, "Turn on", true).clicked() {
                lan.start(&name);
            }
        });
        if let Some(problem) = lan.read(|s| s.problem.clone()) {
            ui.label(strong(problem));
        }
        ui.add_space(4.0);
        let c = theme::colors(ui);
        theme::icon_line(
            ui,
            icon::LOCK,
            c.good,
            theme::quiet(
                "Messages and files go straight from your PC to theirs, encrypted. They don't use the internet, and Claude can't read them.",
            ),
        );
        ui.label(theme::quiet(
            "If Windows asks about network access, allow private networks.",
        ));
    }

    fn conversation(&mut self, ui: &mut Ui, lan: &Lan, to: To, pressed: &mut Option<Pressed>) {
        lan.read(|s| header(ui, s, to, self.safety, pressed));
        ui.add_space(4.0);
        if let (true, To::Person(key)) = (self.safety, to) {
            lan.read(|s| safety(ui, s, key, pressed));
            return;
        }
        if let Some(whole) = self.clearing {
            let (question, yes) = if whole {
                ("Delete this chat?", "Delete chat")
            } else {
                ("Clear this chat?", "Clear chat")
            };
            let rest = "Files you received stay, and files that aren't finished stop. It can't be undone.";
            let detail = if whole {
                format!("The person and all messages leave your PC, but not theirs. They come back to the list when they are online. {rest}")
            } else {
                format!("This deletes the messages from your PC only. {rest}")
            };
            let answer = theme::sure(ui, question, &detail, yes);
            if answer.is_some() {
                self.clearing = None;
            }
            match (answer, to) {
                (Some(true), To::Person(key)) if whole => {
                    lan.delete(key);
                    (self.open, self.recording) = (None, None);
                    self.input.clear();
                    self.files.clear();
                    return;
                }
                (Some(true), _) => lan.clear(to),
                _ => {}
            }
        }
        let staged = (self.files.len() as f32 * 36.0).min(118.0);
        let height = (ui.available_height() - 62.0 - staged).max(90.0);
        ScrollArea::vertical()
            .id_salt("people chat")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                lan.read(|s| {
                    let (chat, twin) = match to {
                        To::Everyone => (Some(&s.everyone), false),
                        To::Person(key) => {
                            let person = s.person(key);
                            (person.map(|p| &p.chat), person.is_some_and(|p| unsure(s, p)))
                        }
                    };
                    if twin {
                        ui.label(strong(
                            "You know someone else with this name. Compare the safety code before you share anything private.",
                        ));
                    }
                    if let Some(chat) = chat {
                        messages(ui, (lan, &self.player), s, chat, to, pressed);
                    }
                });
            });
        ui.add_space(4.0);
        let blocked = match to {
            To::Everyone => false,
            To::Person(key) => lan.read(|s| s.person(key).is_some_and(|p| p.blocked)),
        };
        if blocked {
            ui.label(theme::quiet(
                "You blocked this person. Unblock them under Safety, the shield above.",
            ));
            return;
        }
        if !lan.read(|s| s.on) {
            ui.horizontal(|ui| {
                if theme::filled(ui, icon::POWER, "Go online", true).clicked() {
                    *pressed = Some(Pressed::Online(true));
                }
                ui.label(theme::quiet("You're offline."));
            });
            if let Some(problem) = lan.read(|s| s.problem.clone()) {
                ui.label(strong(problem));
            }
            return;
        }
        let c = theme::colors(ui);
        Frame::new()
            .fill(c.card)
            .stroke(Stroke::new(1.0, c.line))
            .corner_radius(18)
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                self.chosen(ui);
                if self.recording.is_some() {
                    return self.record(ui, lan, to);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = !self.input.trim().is_empty();
                    let ready = text || !self.files.is_empty();
                    let clicked = theme::filled(ui, icon::SEND, "Send", ready).clicked();
                    let add = theme::icon_button(ui, icon::ATTACH, "Add something");
                    egui::Popup::menu(&add).show(|ui| {
                        ui.set_width(190.0);
                        if item(ui, icon::PAGE, "Files") {
                            *pressed = Some(Pressed::Pick);
                        }
                        if item(ui, icon::CAMERA, "Picture of my screen") {
                            self.take_picture(ui.ctx());
                        }
                        if item(ui, icon::PASTE, "Text I copied") {
                            self.paste_copied();
                        }
                    });
                    if self.microphone
                        && theme::icon_button(ui, icon::MIC, "Record a voice message").clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.player.stop();
                        self.recording = Some(Recording::start(move || ctx.request_repaint()));
                    }
                    let hint = match to {
                        To::Everyone => "Message everyone online",
                        To::Person(_) => "Write a message",
                    };
                    let input = ui.add(
                        TextEdit::singleline(&mut self.input)
                            .hint_text(hint)
                            .char_limit(LONGEST_TEXT)
                            .frame(Frame::NONE)
                            .desired_width(f32::INFINITY),
                    );
                    let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (clicked || enter) && ready {
                        let mut sent = Ok(());
                        if !self.files.is_empty() {
                            sent = lan.send_files(to, &self.files);
                            if sent.is_ok() {
                                self.files.clear();
                            }
                        }
                        if text && sent.is_ok() {
                            sent = lan.send(to, &self.input);
                            if sent.is_ok() {
                                self.input.clear();
                            }
                        }
                        self.problem = sent.err().map(|e| e.to_string());
                        input.request_focus();
                    }
                });
            });
        let saving = lan.read(|s| s.problem.clone());
        if let Some(problem) = self.problem.as_ref().or(saving.as_ref()) {
            ui.label(strong(problem));
        }
    }
}

/// One line of a small menu.
fn item(ui: &mut Ui, picture: char, text: &str) -> bool {
    let c = theme::colors(ui);
    let words = RichText::new(text).color(c.ink);
    let button = Button::new((theme::symbol(picture, 14.0).color(c.accent), words));
    let size = vec2(ui.available_width(), 30.0);
    ui.add(button.frame_when_inactive(false).min_size(size)).clicked()
}

/// Does a name or a message have these words? They are in small letters.
fn has(name: &str, chat: &Chat, words: &str) -> bool {
    let in_it = |text: &str| text.to_lowercase().contains(words);
    in_it(name) || chat.messages.iter().any(|m| in_it(&m.text))
}

fn list(ui: &mut Ui, s: &State, find: &mut String, pressed: &mut Option<Pressed>) {
    let online = s.people.iter().filter(|p| p.online()).count();
    let text = match online {
        _ if !s.on => "You're offline.".to_string(),
        0 if s.people.is_empty() => "Nobody else is here yet.".into(),
        0 => "Nobody else is online.".into(),
        1 => "1 person is online.".into(),
        n => format!("{n} people are online."),
    };
    theme::says(ui, &text);
    me(ui, s, pressed);
    ui.add_space(6.0);
    let mut people: Vec<_> = s.people.iter().filter(|p| p.is_shown()).collect();
    if people.is_empty() && s.everyone.messages.is_empty() {
        find.clear();
    } else {
        ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            let c = theme::colors(ui);
            ui.label(theme::symbol(icon::SEARCH, 15.0).color(c.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !find.is_empty() && theme::icon_button(ui, icon::CLOSE, "Show everybody").clicked() {
                    find.clear();
                }
                let input = TextEdit::singleline(find).hint_text("Search people and messages");
                ui.add(input.char_limit(64).desired_width(f32::INFINITY));
            });
        });
        ui.add_space(4.0);
    }
    let words = find.trim().to_lowercase();
    ScrollArea::vertical()
        .id_salt("people")
        .auto_shrink(false)
        .max_height(ui.available_height() - 40.0)
        .show(ui, |ui| {
            if s.people.is_empty() && s.on {
                ui.label(theme::quiet(
                    "Open Sali on another PC on this network and turn on chat there. Guest Wi-Fi often keeps PCs apart.",
                ));
                ui.add_space(6.0);
            }
            people.retain(|p| has(&p.name, &p.chat, &words));
            let everyone = has("Everyone", &s.everyone, &words);
            if !everyone && people.is_empty() {
                ui.label(theme::quiet("Nothing found."));
            }
            if everyone && row(ui, "Everyone", None, &s.everyone, "Sends to everybody online") {
                *pressed = Some(Pressed::Open(To::Everyone));
            }
            // Online people first, then by name.
            ui.add_space(4.0);
            people.sort_by_key(|p| (p.blocked, !p.online(), p.name.to_lowercase()));
            for p in people {
                let empty = match (p.blocked, p.online()) {
                    (true, _) => "Blocked",
                    _ if !s.on => "No messages yet",
                    (_, true) => "Online",
                    _ => "Offline",
                };
                if row(ui, &shown_name(s, p), Some((p, s.on)), &p.chat, empty) {
                    *pressed = Some(Pressed::Open(To::Person(p.key)));
                }
                ui.add_space(4.0);
            }
        });
    ui.horizontal(|ui| {
        if theme::filled(ui, icon::UPLOAD, "Send files", online > 0).clicked() {
            *pressed = Some(Pressed::Pick);
        }
        let c = theme::colors(ui);
        theme::icon_line(ui, icon::LOCK, c.good, theme::quiet("Always encrypted"));
    });
}

/// You, and the switch between online and offline.
fn me(ui: &mut Ui, s: &State, pressed: &mut Option<Pressed>) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::empty());
        profile::face(ui, rect.center(), 18.0, &s.name, s.public, &s.look);
        profile::presence(ui, rect.center(), 18.0, s.on);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let tip = if s.on { "Go offline" } else { "Go online" };
            let switch = theme::switch(ui, s.on, "Online");
            if switch.on_hover_text(tip).clicked() {
                *pressed = Some(Pressed::Online(!s.on));
            }
            ui.label(strong(if s.on { "Online" } else { "Offline" }));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(strong(&s.name).size(15.0)).truncate());
            });
        });
    });
    if !s.on {
        ui.label(muted(
            "Others see you as offline and can't send you anything. You can still read your chats.",
        ));
        if let Some(problem) = &s.problem {
            ui.label(strong(problem));
        }
    }
}

/// Someone else has this name too, and you never compared this person's safety code.
fn unsure(s: &State, p: &Person) -> bool {
    !p.checked && s.name_is_taken(p)
}

/// Tells people with the same name apart by the start of their key.
fn mark(name: &str, key: Key) -> String {
    let key = String::from(key);
    format!("{name} (not checked, {})", &key[..4])
}

fn shown_name(s: &State, p: &Person) -> String {
    if unsure(s, p) {
        mark(&p.name, p.key)
    } else {
        p.name.clone()
    }
}

/// One line of the list. `empty` shows until there are messages. While you are offline
/// (`false` beside the person), nobody knows who else is online.
fn row(
    ui: &mut Ui,
    name: &str,
    person: Option<(&Person, bool)>,
    chat: &Chat,
    empty: &str,
) -> bool {
    let known = person.is_some_and(|(_, known)| known);
    let person = person.map(|(p, _)| p);
    let c = theme::colors(ui);
    let button = Button::new("")
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(12)
        .min_size(vec2(ui.available_width(), 54.0));
    let response = ui.add(button);
    response.widget_info(|| {
        let text = format!("{name}, {} unread", chat.unread);
        egui::WidgetInfo::labeled(egui::Role::Button, true, text)
    });
    let rect = response.rect.shrink2(vec2(12.0, 7.0));
    let at = pos2(rect.left() + 18.0, rect.center().y);
    match person {
        Some(p) => {
            profile::face(ui, at, 18.0, &p.name, p.key, &p.look);
            if known {
                profile::presence(ui, at, 18.0, p.online());
            }
        }
        None => profile::group(ui, at, 18.0),
    }
    let mut text = rect;
    text.min.x += 48.0;
    if chat.unread > 0 {
        text.max.x -= 34.0;
        let at = pos2(rect.right() - 11.0, rect.center().y);
        ui.painter().circle_filled(at, 11.0, c.accent);
        let count = if chat.unread > 99 {
            "99+".into()
        } else {
            chat.unread.to_string()
        };
        let font = egui::FontId::new(11.5, theme::bold());
        ui.painter()
            .text(at, egui::Align2::CENTER_CENTER, count, font, c.accent_ink);
    }
    let last = chat.messages.back().map(|m| {
        let who = match (m.from, person) {
            (None, _) => "You: ".into(),
            (Some(_), None) => format!("{}: ", m.name),
            _ => String::new(),
        };
        format!("{who}{}", preview(m).replace('\n', " "))
    });
    ui.scope_builder(egui::UiBuilder::new().max_rect(text), |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let plain = |text: RichText| {
            Label::new(text)
                .truncate()
                .selectable(false)
                .sense(Sense::empty())
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if person.is_some_and(|p| p.checked) {
                let c = theme::colors(ui);
                ui.add(plain(theme::symbol(icon::SHIELD, 12.0).color(c.good)));
            }
            ui.add(plain(strong(name)));
        });
        ui.add(plain(muted(last.unwrap_or_else(|| empty.into()))));
    });
    response.clicked()
}

fn header(ui: &mut Ui, s: &State, to: To, safety: bool, pressed: &mut Option<Pressed>) {
    ui.horizontal(|ui| {
        if theme::icon_button(ui, icon::BACK, "Back").clicked() {
            *pressed = Some(Pressed::Back);
        }
        let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::empty());
        match to {
            To::Everyone => profile::group(ui, rect.center(), 16.0),
            To::Person(key) => {
                if let Some(p) = s.person(key) {
                    profile::face(ui, rect.center(), 16.0, &p.name, key, &p.look);
                }
            }
        }
        let (name, about) = match to {
            To::Everyone if !s.on => ("Everyone", String::new()),
            To::Everyone => {
                let n = s.people.iter().filter(|p| p.online() && !p.blocked).count();
                ("Everyone", format!("{n} online"))
            }
            To::Person(key) => match s.person(key) {
                Some(p) if !s.on => (p.name.as_str(), String::new()),
                Some(p) => {
                    let state = if p.online() { "online" } else { "offline" };
                    (p.name.as_str(), state.into())
                }
                None => ("", String::new()),
            },
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !safety {
                let tip = if s.on { "You are online. Go offline" } else { "You are offline. Go online" };
                if theme::switch(ui, s.on, "You are online").on_hover_text(tip).clicked() {
                    *pressed = Some(Pressed::Online(!s.on));
                }
                ui.label(muted("You"));
            }
            if matches!(to, To::Person(_))
                && !safety
                && theme::icon_button(ui, icon::SHIELD, "Safety").clicked()
            {
                *pressed = Some(Pressed::Safety);
            }
            let chat = match to {
                To::Everyone => Some(&s.everyone),
                To::Person(key) => s.person(key).map(|p| &p.chat),
            };
            let full = chat.is_some_and(|c| !c.messages.is_empty());
            // Somebody you blocked stays in the list, so you can unblock them.
            let person = match to {
                To::Everyone => false,
                To::Person(key) => s.person(key).is_some_and(|p| !p.blocked),
            };
            if !safety && (full || person) {
                let delete = theme::icon_button(ui, icon::DELETE, "Clear or delete");
                egui::Popup::menu(&delete).show(|ui| {
                    ui.set_width(190.0);
                    if full && item(ui, icon::CLOSE, "Clear messages") {
                        *pressed = Some(Pressed::Clear(false));
                    }
                    if person && item(ui, icon::DELETE, "Delete chat") {
                        *pressed = Some(Pressed::Clear(true));
                    }
                });
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // Without the second line, the name is in the middle.
                ui.add_space(if about.is_empty() { 8.0 } else { 0.0 });
                ui.add(Label::new(strong(name).size(15.0)).truncate());
                if !about.is_empty() {
                    ui.label(muted(about));
                }
            });
        });
    });
}

fn safety(ui: &mut Ui, s: &State, key: Key, pressed: &mut Option<Pressed>) {
    let Some(p) = s.person(key) else { return };
    card(ui, |ui| {
        theme::heading(ui, icon::SHIELD, "Safety code");
        ui.label(format!(
            "{} sees the same numbers under your name. Compare them in person or on a call. If they match, nobody is pretending to be either of you.",
            p.name
        ));
        ui.add_space(4.0);
        ui.label(RichText::new(s.safety_code(key)).monospace().size(15.0));
        ui.add_space(4.0);
        if p.checked {
            let c = theme::colors(ui);
            theme::icon_line(ui, icon::CHECK, c.good, strong("You compared this code"));
            if theme::subtle_button(ui, icon::UNDO, "Undo").clicked() {
                *pressed = Some(Pressed::Checked(key, false));
            }
        } else if theme::filled(ui, icon::CHECK, "The numbers match", true).clicked() {
            *pressed = Some(Pressed::Checked(key, true));
        }
    });
    ui.add_space(8.0);
    card(ui, |ui| {
        let (text, button) = if p.blocked {
            ("You don't get messages from this person.", "Unblock")
        } else {
            ("Blocking stops their messages, and yours to them.", "Block")
        };
        ui.label(text);
        if theme::subtle_button(ui, icon::BLOCK, button).clicked() {
            *pressed = Some(Pressed::Blocked(key, !p.blocked));
        }
    });
}

fn messages(
    ui: &mut Ui,
    (lan, sound): (&Lan, &Player),
    s: &State,
    chat: &Chat,
    to: To,
    pressed: &mut Option<Pressed>,
) {
    if chat.messages.is_empty() {
        ui.label(theme::quiet(match to {
            To::Everyone => "Write something to everybody who is online. Each person gets their own encrypted copy, and answers here go to everyone too.",
            To::Person(_) => "No messages yet. Only the two of you can read this chat.",
        }));
    }
    let today = crate::clock::day_of(&crate::clock::local_time());
    let mut act_on = None;
    let mut before: Option<&Message> = None;
    let mut all = chat.messages.iter().peekable();
    while let Some(m) = all.next() {
        let together =
            |other: &Message| other.from == m.from && other.when.get(..10) == m.when.get(..10);
        let first = !before.is_some_and(together);
        let last = !all.peek().is_some_and(|next| together(next));
        if before.is_none_or(|b| b.when.get(..10) != m.when.get(..10)) {
            day(ui, &m.when, today);
        }
        before = Some(m);
        let foot = foot(m, to);
        let person = m.from.filter(|_| to == To::Everyone);
        if let (Some(key), true) = (person, first) {
            let same = s.person(key).is_some_and(|p| unsure(s, p));
            let name = if same {
                mark(&m.name, key)
            } else {
                m.name.clone()
            };
            ui.horizontal(|ui| {
                ui.add_space(34.0);
                ui.label(strong(name).size(12.5));
            });
        }
        let mut draw = |ui: &mut Ui| match &m.file {
            None => message_bubble(ui, m.from.is_none(), last, &m.text, Some(&foot)),
            Some(file) => {
                if let Some(act) = files::show(ui, lan, m, file, to, &m.name, sound) {
                    act_on = Some(act);
                }
                let side = if m.from.is_none() {
                    Align::Max
                } else {
                    Align::Min
                };
                ui.with_layout(Layout::top_down(side), |ui| {
                    ui.label(muted(format!("{} {}", foot.text, foot.about)));
                });
                ui.add_space(6.0);
            }
        };
        let Some(key) = person else {
            draw(ui);
            let failed = m.from.is_none() && m.waiting.is_empty() && !m.missing.is_empty();
            if failed {
                ui.with_layout(Layout::top_down(Align::Max), |ui| {
                    let again = format!("{}. Send again", delivery(m, to));
                    if theme::subtle_button(ui, icon::REFRESH, &again).clicked() {
                        *pressed = Some(Pressed::Retry(to, m.id.clone()));
                    }
                });
                ui.add_space(6.0);
            }
            continue;
        };
        // In the group chat, the writer's picture stands beside their last message.
        let space = ui.available_rect_before_wrap();
        let inside = egui::Rect::from_min_max(space.min + vec2(34.0, 0.0), space.max);
        let drawn = ui.scope_builder(egui::UiBuilder::new().max_rect(inside), |ui| draw(ui));
        if let (Some(p), true) = (s.person(key), last) {
            let at = pos2(space.left() + 13.0, drawn.response.rect.bottom() - 20.0);
            profile::face(ui, at, 12.0, &p.name, key, &p.look);
        }
    }
    if let Some(act) = act_on {
        *pressed = Some(Pressed::File(to, act));
    }
}

/// A message in one line.
fn preview(m: &Message) -> String {
    match &m.file {
        Some(file) => format!("File: {}", file.name),
        None => m.text.clone(),
    }
}

fn delivery(m: &Message, to: To) -> String {
    let reached = m.sent_to.saturating_sub(m.missing.len());
    match (to, m.waiting.is_empty(), m.missing.is_empty()) {
        (_, false, _) => "Sending…".into(),
        (To::Person(_), _, true) => "Delivered".into(),
        (To::Person(_), _, false) => "Not delivered".into(),
        (To::Everyone, ..) => format!("Delivered to {reached} of {}", m.sent_to),
    }
}

/// The time, and for your own messages what became of them.
fn foot(m: &Message, to: To) -> Foot {
    let time = m.when.split_once(' ').map_or("", |(_, time)| time);
    let reached = m.sent_to.saturating_sub(m.missing.len());
    let (text, icon) = match (m.from, m.waiting.is_empty(), m.missing.is_empty()) {
        (Some(_), ..) => {
            return Foot {
                text: time.into(),
                icon: None,
                about: String::new(),
            };
        }
        (_, false, _) => (time.into(), icon::CLOCK),
        (_, _, true) => (time.into(), icon::CHECK),
        _ if reached > 0 => (format!("{reached} of {}  {time}", m.sent_to), icon::CHECK),
        _ => (time.into(), icon::WARNING),
    };
    Foot {
        text,
        icon: Some(icon),
        about: delivery(m, to),
    }
}

/// A line between two days.
fn day(ui: &mut Ui, when: &str, today: Option<i64>) {
    let text = match (crate::clock::day_of(when), today) {
        (Some(day), Some(today)) => crate::clock::day_label(day, today),
        _ => when.into(),
    };
    ui.vertical_centered(|ui| theme::badge(ui, text));
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_delivery_read_well() {
        let now = "2027-01-02 10:00";
        let key = Key::try_from(&[1u8; 32][..]).unwrap();
        let mut m = Message {
            id: String::new(),
            from: None,
            name: String::new(),
            text: String::new(),
            when: now.into(),
            sent_to: 3,
            waiting: vec![key],
            missing: vec![],
            file: None,
        };
        assert_eq!(delivery(&m, To::Everyone), "Sending…");
        m.missing = std::mem::take(&mut m.waiting);
        assert_eq!(delivery(&m, To::Everyone), "Delivered to 2 of 3");
        assert_eq!(foot(&m, To::Everyone).text, "2 of 3  10:00");
        assert_eq!(delivery(&m, To::Person(key)), "Not delivered");
        m.missing.clear();
        assert_eq!(delivery(&m, To::Person(key)), "Delivered");
        assert_eq!(foot(&m, To::Person(key)).text, "10:00");
    }
}
