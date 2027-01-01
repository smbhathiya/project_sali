//! The Claude tab: connection cards, prompt chips and modern message bubbles.

use super::theme::{self, icon, muted, strong};
use crate::bridge::Bridge;
use crate::claude::{self, Connection, Event, Running};
use crate::tools::Approvals;
use eframe::egui::{
    Align, Atom, Button, Context, Frame, Key, Label, Layout, Margin, OpenUrl, RichText, ScrollArea,
    Spinner, Stroke, TextEdit, Ui, vec2,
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

    pub fn talking(&self, now: f64) -> bool {
        now - self.last_text < 1.2
    }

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
                    ui.label(muted("The download is over 300 MB. Monitor and Clean work without it."));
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
        let height = (ui.available_height() - 88.0).max(90.0);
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
                        _ => message_bubble(ui, *from == From::You, text),
                    }
                }
                if self.thinking() {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new().size(15.0));
                        ui.label(muted("Sali is thinking…"));
                    });
                }
            });

        ui.add_space(6.0);
        Frame::new()
            .fill(c.card)
            .stroke(Stroke::new(1.0, c.line))
            .corner_radius(13)
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                let input = ui.add(
                    TextEdit::singleline(&mut self.input)
                        .hint_text("Ask Sali anything about your PC…")
                        .frame(Frame::NONE)
                        .margin(Margin::symmetric(4, 4))
                        .desired_width(f32::INFINITY),
                );
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.horizontal(|ui| {
                    if !self.messages.is_empty() && !self.thinking() {
                        if theme::subtle_button(ui, icon::ADD, "New chat").clicked() {
                            self.messages.clear();
                            self.session = None;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.thinking() {
                            if theme::subtle_button(ui, icon::STOP, "Stop").clicked() {
                                self.stopped = true;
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
        _ => "Used a helper tool",
    }
}

pub(super) fn message_bubble(ui: &mut Ui, mine: bool, text: &str) {
    let c = theme::colors(ui);
    if !mine {
        Frame::new()
            .fill(c.card)
            .stroke(Stroke::new(1.0, c.line))
            .corner_radius(13)
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 24.0);
                ui.add(
                    Label::new(RichText::new(text).color(c.ink))
                        .wrap()
                        .selectable(true),
                );
            });
        ui.add_space(6.0);
        return;
    }
    ui.with_layout(Layout::top_down(Align::Max), |ui| {
        ui.set_max_width(ui.available_width() - 8.0);
        Frame::new()
            .fill(c.accent)
            .corner_radius(13)
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_max_width(256.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    let msg = RichText::new(text).color(c.accent_ink);
                    ui.add(Label::new(msg).wrap().selectable(true));
                });
            });
    });
    ui.add_space(6.0);
}
