//! A talk without the panel: what Sali hears and answers hangs below the pill, or is the speech
//! bubble of the girl.

use super::Speaker;
use super::chat::Talk;
use super::glass::Glass;
use super::notice::{WIDTH, hang};
use super::theme::{self, icon, muted, strong};
use eframe::egui::{Align, Context, Label, Layout, Rect, ScrollArea, Sense, Spinner, Ui, vec2};

/// How long a finished answer stays, in seconds.
const STAY: f32 = 12.0;
const TALLEST: f32 = 240.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pressed {
    Close,
    /// Speak again, or finish speaking.
    Microphone,
    OpenChat,
}

pub struct Card {
    height: f32,
    left: f32,
    /// Who answers.
    pub name: &'static str,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            height: 130.0,
            left: STAY,
            name: "Sali",
        }
    }
}

impl Card {
    /// Gives what was pressed, and whether the window changed.
    pub(super) fn show(
        &mut self,
        ctx: &Context,
        glass: &Glass,
        screen: Rect,
        speaker: Speaker,
        talk: &Talk,
        microphone: bool,
        level: f32,
    ) -> (Option<Pressed>, bool) {
        let (at, tail) = speaker.place(vec2(WIDTH, self.height), screen);
        let name = self.name;
        let shown = hang(ctx, glass, "talk", at, Some(tail), &mut self.height, |ui| {
            content(ui, name, talk, microphone, level)
        });
        let over = matches!(talk, Talk::Answer(_, true) | Talk::Trouble(_));
        if over {
            self.left -= shown.alone;
        } else {
            self.left = STAY;
        }
        let over = (self.left <= 0.0).then_some(Pressed::Close);
        let pressed = shown.inner.or(over);
        if pressed.is_some() {
            self.left = STAY;
        }
        (pressed, shown.reshaped)
    }
}

fn content(ui: &mut Ui, name: &str, talk: &Talk, microphone: bool, level: f32) -> Option<Pressed> {
    let c = theme::colors(ui);
    let mut pressed = None;
    let (picture, color, title) = match talk {
        Talk::Listening(_) => (icon::MIC, c.accent, "I'm listening"),
        Talk::Thinking(_) => (icon::CHAT, c.accent, "Let me think"),
        Talk::Answer(..) | Talk::Again(_) => (icon::CHAT, c.accent, name),
        Talk::Trouble(_) => (icon::WARNING, c.warn, "That didn't work"),
    };
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let tip = match talk {
                Talk::Answer(_, true) | Talk::Trouble(_) => "Close",
                _ => "Stop",
            };
            if theme::icon_button(ui, icon::CLOSE, tip).clicked() {
                pressed = Some(Pressed::Close);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if matches!(talk, Talk::Listening(_) | Talk::Again(_)) {
                    bars(ui, level);
                } else {
                    ui.label(theme::symbol(picture, 16.0).color(color));
                }
                ui.add(Label::new(strong(title).size(15.0).color(c.ink)).truncate());
            });
        });
    });
    match talk {
        Talk::Listening(words) if words.is_empty() => {
            ui.label(theme::quiet("Ask me something about your PC."));
        }
        Talk::Listening(words) => {
            // What you say appears while you say it.
            ScrollArea::vertical()
                .max_height(TALLEST)
                .min_scrolled_height(TALLEST)
                .stick_to_bottom(true)
                .show(ui, |ui| ui.label(strong(words).size(16.0).color(c.ink)));
            ui.label(muted("Pause when you're done, and I'll answer."));
        }
        Talk::Thinking(question) => {
            ui.horizontal(|ui| {
                ui.add(Spinner::new().size(15.0));
                ui.add(Label::new(theme::quiet(question)).truncate());
            });
        }
        Talk::Answer(text, _) | Talk::Again(text) | Talk::Trouble(text) => {
            ScrollArea::vertical()
                .max_height(TALLEST)
                .min_scrolled_height(TALLEST)
                .show(ui, |ui| ui.label(text));
        }
    }
    if matches!(talk, Talk::Again(_)) {
        let text = muted("I'm still listening. Ask more, or say \"stop\".");
        ui.label(text);
    }
    if matches!(talk, Talk::Answer(..) | Talk::Trouble(_)) {
        ui.horizontal(|ui| {
            if microphone && theme::filled(ui, icon::MIC, "Ask again", true).clicked() {
                pressed = Some(Pressed::Microphone);
            }
            if theme::subtle_button(ui, icon::CHAT, "Open chat").clicked() {
                pressed = Some(Pressed::OpenChat);
            }
        });
    }
    pressed
}

fn bars(ui: &mut Ui, level: f32) {
    let (place, _) = ui.allocate_exact_size(vec2(22.0, 18.0), Sense::hover());
    let now = ui.input(|i| i.time);
    let color = theme::colors(ui).accent;
    theme::wave(ui.painter(), place.center(), place.size(), level, now, color);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
}
