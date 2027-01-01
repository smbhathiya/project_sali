//! The People tab: encrypted chat with others on the same network.

use super::chat::message_bubble;
use super::theme::{self, card, muted, strong};
use crate::lan::{
    self, Chat, Config, Key, LONGEST_NAME, LONGEST_TEXT, Lan, Message, Person, State, To,
};
use eframe::egui::{
    self, Align, Button, Context, Frame, Label, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, pos2, vec2,
};

pub struct People {
    /// The reason when the saved chats can't be opened. They are left as they are.
    lan: Result<Lan, String>,
    open: Option<To>,
    name: String,
    input: String,
    safety: bool,
    problem: Option<String>,
}

/// What was pressed while the chats were being drawn.
enum Pressed {
    Open(To),
    Back,
    Safety,
    Checked(Key, bool),
    Blocked(Key, bool),
    Retry(To, String),
    TurnOff,
}

impl People {
    pub fn new(ctx: &Context) -> Self {
        let ctx = ctx.clone();
        let lan = lan::saved_chats()
            .and_then(|file| Lan::open(file, Config::default(), move || ctx.request_repaint()))
            .map_err(|e| format!("{e:#}"));
        let saved = lan.as_ref().map(|l| l.read(|s| s.name.clone()));
        let name = saved.ok().filter(|n| !n.is_empty());
        Self {
            lan,
            open: None,
            name: name.unwrap_or_else(|| std::env::var("USERNAME").unwrap_or_default()),
            input: String::new(),
            safety: false,
            problem: None,
        }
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
        if !lan.read(|s| s.on) {
            self.turn_on(ui, &lan);
            return;
        }
        let mut pressed = None;
        match self.open {
            None => lan.read(|s| list(ui, s, &mut pressed)),
            Some(to) => {
                lan.mark_read(to);
                self.conversation(ui, &lan, to, &mut pressed);
            }
        }
        match pressed {
            None => {}
            Some(Pressed::Open(to)) => {
                self.open = Some(to);
                self.safety = false;
                self.problem = None;
                self.input.clear();
            }
            Some(Pressed::Back) if self.safety => self.safety = false,
            Some(Pressed::Back) => self.open = None,
            Some(Pressed::Safety) => self.safety = true,
            Some(Pressed::Checked(key, on)) => lan.set_checked(key, on),
            Some(Pressed::Blocked(key, on)) => lan.set_blocked(key, on),
            Some(Pressed::Retry(to, id)) => lan.retry(to, &id),
            Some(Pressed::TurnOff) => lan.stop(),
        }
    }

    fn turn_on(&mut self, ui: &mut Ui, lan: &Lan) {
        theme::says(ui, "Chat with people on this network.");
        card(ui, |ui| {
            ui.label(strong("Your name"));
            ui.add(
                TextEdit::singleline(&mut self.name)
                    .char_limit(LONGEST_NAME)
                    .desired_width(f32::INFINITY),
            );
            ui.label(muted(
                "People on this network who use Sali will see this name.",
            ));
            ui.add_space(6.0);
            if theme::filled(ui, "Turn on chat", !self.name.trim().is_empty()).clicked() {
                lan.start(&self.name);
            }
        });
        if let Some(problem) = lan.read(|s| s.problem.clone()) {
            ui.label(strong(problem));
        }
        ui.add_space(4.0);
        ui.label(theme::quiet(
            "Messages go straight from your PC to theirs, encrypted. They don't use the internet, and Claude can't read them.",
        ));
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
        let height = (ui.available_height() - 62.0).max(90.0);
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
                        messages(ui, s, chat, to, pressed);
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
                "You blocked this person. Unblock them under Safety.",
            ));
            return;
        }
        let c = theme::colors(ui);
        Frame::new()
            .fill(c.card)
            .stroke(Stroke::new(1.0, c.line))
            .corner_radius(13)
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ready = !self.input.trim().is_empty();
                    let clicked = theme::filled(ui, "Send", ready).clicked();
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
                        self.problem = match lan.send(to, &self.input) {
                            Ok(()) => {
                                self.input.clear();
                                None
                            }
                            Err(e) => Some(e.to_string()),
                        };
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

fn list(ui: &mut Ui, s: &State, pressed: &mut Option<Pressed>) {
    let online = s.people.iter().filter(|p| p.online()).count();
    let text = match online {
        0 => "Nobody else is here yet.".to_string(),
        1 => "1 person is online.".into(),
        n => format!("{n} people are online."),
    };
    theme::says(ui, &text);
    ScrollArea::vertical()
        .id_salt("people")
        .auto_shrink(false)
        .max_height(ui.available_height() - 40.0)
        .show(ui, |ui| {
            if s.people.is_empty() {
                ui.label(theme::quiet(
                    "Open Sali on another PC on this network and turn on chat there. Guest Wi-Fi often keeps PCs apart.",
                ));
                ui.add_space(6.0);
            }
            if row(ui, "Everyone", None, &s.everyone, "Sends to everybody online") {
                *pressed = Some(Pressed::Open(To::Everyone));
            }
            // Online people first, then by name.
            let mut people: Vec<_> = s.people.iter().collect();
            ui.add_space(4.0);
            people.sort_by_key(|p| (p.blocked, !p.online(), p.name.to_lowercase()));
            for p in people {
                let empty = match (p.blocked, p.online()) {
                    (true, _) => "Blocked",
                    (_, true) => "Online",
                    _ => "Offline",
                };
                if row(ui, &shown_name(s, p), Some(p), &p.chat, empty) {
                    *pressed = Some(Pressed::Open(To::Person(p.key)));
                }
                ui.add_space(4.0);
            }
        });
    ui.horizontal(|ui| {
        if theme::subtle_button(ui, "Turn off chat").clicked() {
            *pressed = Some(Pressed::TurnOff);
        }
        ui.add(Label::new(muted(format!("You are {}", s.name))).truncate());
    });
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

/// One line of the list. `empty` shows until there are messages.
fn row(ui: &mut Ui, name: &str, person: Option<&Person>, chat: &Chat, empty: &str) -> bool {
    let c = theme::colors(ui);
    let button = Button::new("")
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(12)
        .min_size(vec2(ui.available_width(), 50.0));
    let response = ui.add(button);
    response.widget_info(|| {
        let text = format!("{name}, {} unread", chat.unread);
        egui::WidgetInfo::labeled(egui::Role::Button, true, text)
    });
    let rect = response.rect.shrink2(vec2(12.0, 7.0));
    let dot = pos2(rect.left() + 4.0, rect.center().y);
    match person {
        Some(p) if p.online() => drop(ui.painter().circle_filled(dot, 4.0, c.good)),
        Some(_) => drop(
            ui.painter()
                .circle_stroke(dot, 3.5, Stroke::new(1.5, c.muted)),
        ),
        None => {}
    }
    let mut text = rect;
    text.min.x += if person.is_some() { 18.0 } else { 0.0 };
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
        format!("{who}{}", m.text.replace('\n', " "))
    });
    ui.scope_builder(egui::UiBuilder::new().max_rect(text), |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let plain = |text: RichText| {
            Label::new(text)
                .truncate()
                .selectable(false)
                .sense(Sense::empty())
        };
        let checked = if person.is_some_and(|p| p.checked) {
            "  ✔"
        } else {
            ""
        };
        ui.add(plain(strong(format!("{name}{checked}"))));
        ui.add(plain(muted(last.unwrap_or_else(|| empty.into()))));
    });
    response.clicked()
}

fn header(ui: &mut Ui, s: &State, to: To, safety: bool, pressed: &mut Option<Pressed>) {
    ui.horizontal(|ui| {
        if theme::subtle_button(ui, "Back").clicked() {
            *pressed = Some(Pressed::Back);
        }
        let (name, about) = match to {
            To::Everyone => {
                let n = s.people.iter().filter(|p| p.online() && !p.blocked).count();
                ("Everyone", format!("{n} online"))
            }
            To::Person(key) => match s.person(key) {
                Some(p) => {
                    let state = if p.online() { "online" } else { "offline" };
                    (p.name.as_str(), state.into())
                }
                None => ("", String::new()),
            },
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if matches!(to, To::Person(_))
                && !safety
                && theme::subtle_button(ui, "Safety").clicked()
            {
                *pressed = Some(Pressed::Safety);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.scope(|ui| {
                    ui.set_max_width(ui.available_width() - 60.0);
                    ui.add(Label::new(strong(name).size(15.0)).truncate());
                });
                ui.label(muted(about));
            });
        });
    });
}

fn safety(ui: &mut Ui, s: &State, key: Key, pressed: &mut Option<Pressed>) {
    let Some(p) = s.person(key) else { return };
    card(ui, |ui| {
        ui.label(strong("Safety code"));
        ui.label(format!(
            "{} sees the same numbers under your name. Compare them in person or on a call. If they match, nobody is pretending to be either of you.",
            p.name
        ));
        ui.add_space(4.0);
        ui.label(RichText::new(s.safety_code(key)).monospace().size(15.0));
        ui.add_space(4.0);
        if p.checked {
            ui.label(strong("✔  You compared this code"));
            if theme::subtle_button(ui, "Undo").clicked() {
                *pressed = Some(Pressed::Checked(key, false));
            }
        } else if theme::filled(ui, "The numbers match", true).clicked() {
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
        if theme::subtle_button(ui, button).clicked() {
            *pressed = Some(Pressed::Blocked(key, !p.blocked));
        }
    });
}

fn messages(ui: &mut Ui, s: &State, chat: &Chat, to: To, pressed: &mut Option<Pressed>) {
    if chat.messages.is_empty() {
        ui.label(theme::quiet(match to {
            To::Everyone => "Write something to everybody who is online. Each person gets their own encrypted copy, and answers here go to everyone too.",
            To::Person(_) => "No messages yet. Only the two of you can read this chat.",
        }));
    }
    let today = lan::local_time();
    for m in &chat.messages {
        let when = time(&m.when, &today);
        if let Some(key) = m.from {
            if to == To::Everyone {
                let same = s.person(key).is_some_and(|p| unsure(s, p));
                let name = if same {
                    mark(&m.name, key)
                } else {
                    m.name.clone()
                };
                ui.label(strong(name).size(12.5));
            }
            message_bubble(ui, false, &m.text);
            ui.label(muted(when));
        } else {
            message_bubble(ui, true, &m.text);
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.label(muted(format!("{}  {when}", delivery(m, to))));
                let failed = m.waiting.is_empty() && !m.missing.is_empty();
                if failed && theme::subtle_button(ui, "Send again").clicked() {
                    *pressed = Some(Pressed::Retry(to, m.id.clone()));
                }
            });
        }
        ui.add_space(6.0);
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

/// Today's messages show only the time.
fn time<'a>(when: &'a str, now: &str) -> &'a str {
    match when.split_once(' ') {
        Some((day, time)) if now.starts_with(day) => time,
        _ => when,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_delivery_read_well() {
        let now = "2027-01-02 10:00";
        assert_eq!(time("2027-01-02 09:05", now), "09:05");
        assert_eq!(time("2027-01-01 09:05", now), "2027-01-01 09:05");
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
        };
        assert_eq!(delivery(&m, To::Everyone), "Sending…");
        m.missing = std::mem::take(&mut m.waiting);
        assert_eq!(delivery(&m, To::Everyone), "Delivered to 2 of 3");
        assert_eq!(delivery(&m, To::Person(key)), "Not delivered");
        m.missing.clear();
        assert_eq!(delivery(&m, To::Person(key)), "Delivered");
    }
}
