//! The Claude tab: connection status and the conversation.

use super::theme::{self, muted, strong};
use crate::bridge::Bridge;
use crate::claude::{self, Connection, Event, Running};
use crate::tools::Approvals;
use eframe::egui::{
    Align, Context, Frame, Key, Label, Layout, Margin, OpenUrl, RichText, ScrollArea, Spinner,
    TextEdit, Ui,
};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

#[derive(PartialEq)]
enum From {
    You,
    Sali,
    Note,
    Problem,
}

pub struct Chat {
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
}

impl Chat {
    pub fn new(ctx: &Context, bridge: Bridge, helper: PathBuf, approvals: Approvals) -> Self {
        let chat = Self {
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

    /// True while words are arriving, and for a moment after.
    pub fn talking(&self, now: f64) -> bool {
        now - self.last_text < 1.2
    }

    /// Take in whatever Claude has sent since the last frame.
    pub fn poll(&mut self, now: f64) {
        let Some((_, events)) = &self.running else {
            return;
        };
        let events: Vec<_> = events.try_iter().collect();
        for event in events {
            match event {
                Event::Session(id) => self.session = Some(id),
                Event::Break => self.messages.push((From::Sali, String::new())),
                Event::Text(text) => {
                    self.last_text = now;
                    match self.messages.last_mut() {
                        Some((From::Sali, last)) => last.push_str(&text),
                        _ => self.messages.push((From::Sali, text)),
                    }
                }
                Event::Tool(name) => self.messages.push((From::Note, describe(&name).into())),
                Event::Done(problem) => {
                    self.running = None;
                    self.approvals.close();
                    if self.stopped {
                        self.messages.push((From::Note, "Stopped".into()));
                    } else if let Some(problem) = problem {
                        self.messages.push((From::Problem, problem));
                    }
                }
            }
        }
    }

    fn send(&mut self, ctx: &Context, text: String) {
        self.messages.push((From::You, text.clone()));
        self.stopped = false;
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        self.approvals.open();
        let started = claude::send(
            &text,
            self.session.as_deref(),
            &self.bridge,
            &self.helper,
            move |event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            },
        );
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
        match connection {
            Connection::Connected => self.conversation(ui),
            Connection::Checking => {
                theme::says(ui, "Checking the Claude connection…");
                ui.add(Spinner::new().size(20.0));
                ui.label(muted("If a sign-in window is open, finish there."));
            }
            Connection::NotInstalled => {
                theme::says(ui, "Install the Claude CLI to chat with me here.");
                ui.label("Then check again. Monitor and Clean work without it.");
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if theme::filled(ui, "How to install", true).clicked() {
                        ui.ctx().open_url(OpenUrl::new_tab(claude::SETUP_PAGE));
                    }
                    if ui.button("Check again").clicked() {
                        self.check(ui.ctx(), false);
                    }
                });
            }
            Connection::SignedOut => {
                theme::says(ui, "Sign in to Claude to chat with me here.");
                ui.label("Claude's own sign-in opens in a new window. Sali never sees your login.");
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if theme::filled(ui, "Sign in", true).clicked() {
                        self.check(ui.ctx(), true);
                    }
                    if ui.button("Check again").clicked() {
                        self.check(ui.ctx(), false);
                    }
                });
            }
        }
    }

    fn conversation(&mut self, ui: &mut Ui) {
        let height = (ui.available_height() - 84.0).max(80.0);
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
                for (from, text) in &self.messages {
                    match from {
                        _ if text.is_empty() => {}
                        From::Note => drop(ui.label(muted(text.clone()))),
                        From::Problem => drop(ui.label(strong(text.clone()))),
                        _ => bubble(ui, *from == From::You, text),
                    }
                }
                if self.thinking() {
                    ui.add(Spinner::new().size(16.0));
                }
            });
        ui.add_space(4.0);
        let input = ui.add(
            TextEdit::singleline(&mut self.input)
                .hint_text("Ask Sali about this PC")
                .margin(Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY),
        );
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            if self.thinking() {
                if ui.button("Stop").clicked() {
                    self.stopped = true;
                    self.approvals.close();
                    if let Some((running, _)) = &self.running {
                        running.stop();
                    }
                }
            } else {
                let text = self.input.trim().to_string();
                let clicked = theme::filled(ui, "Send", !text.is_empty()).clicked();
                if (clicked || enter) && !text.is_empty() {
                    self.input.clear();
                    self.send(ui.ctx(), text);
                    input.request_focus();
                }
                if !self.messages.is_empty() && ui.button("New chat").clicked() {
                    self.messages.clear();
                    self.session = None;
                }
            }
        });
    }

    fn welcome(&mut self, ui: &mut Ui) {
        theme::says(ui, "What would you like to know about this PC?");
        ui.label(theme::quiet(
            "Claude can read this PC's status and app names. It asks you before it deletes or closes anything.",
        ));
        ui.add_space(4.0);
        for idea in [
            "Why is my PC slow?",
            "What can I safely clean?",
            "Which apps use the most memory?",
        ] {
            if ui.button(idea).clicked() {
                self.send(ui.ctx(), idea.into());
            }
        }
    }
}

fn describe(tool: &str) -> &'static str {
    match tool {
        "device_status" => "Checked this PC",
        "list_apps" => "Looked at running apps",
        "scan_caches" => "Measured the caches",
        "clean_caches" => "Asked to clean caches",
        "close_app" => "Asked to close an app",
        "perform" => "Did a move",
        _ => "Used a tool",
    }
}

/// Your words sit in a black bubble; Sali's are plain text, since the panel is her bubble.
fn bubble(ui: &mut Ui, mine: bool, text: &str) {
    if !mine {
        ui.add(Label::new(text).wrap().selectable(true));
        ui.add_space(6.0);
        return;
    }
    ui.with_layout(Layout::top_down(Align::Max), |ui| {
        ui.set_max_width(ui.available_width() - 12.0);
        Frame::new()
            .fill(theme::colors(ui).ink)
            .corner_radius(12)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_max_width(260.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    let text = RichText::new(text).color(theme::colors(ui).paper);
                    ui.add(Label::new(text).wrap().selectable(true));
                });
            });
    });
    ui.add_space(6.0);
}
