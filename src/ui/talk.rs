//! A talk through the pill: what Sali hears and answers hangs below it, without the panel.

use super::below_or_above;
use super::chat::Talk;
use super::ears::Ears;
use super::glass::Glass;
use super::notice::{WIDTH, hang};
use super::theme::{self, icon, muted, strong};
use eframe::egui::{Align, Context, Label, Layout, Rect, ScrollArea, Spinner, Ui, vec2};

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
}

impl Default for Card {
    fn default() -> Self {
        Self {
            height: 130.0,
            left: STAY,
        }
    }
}

impl Card {
    /// Gives what was pressed, and whether the window changed.
    pub fn show(
        &mut self,
        ctx: &Context,
        glass: &Glass,
        screen: Rect,
        pill: Rect,
        talk: &Talk,
        microphone: bool,
        ears: &mut Ears,
    ) -> (Option<Pressed>, bool) {
        let (at, tail) = below_or_above(pill, vec2(WIDTH, self.height), screen);
        let shown = hang(ctx, glass, "talk", at, Some(tail), &mut self.height, |ui| {
            content(ui, talk, microphone, ears)
        });
        let over = matches!(talk, Talk::Answer(_, true) | Talk::Trouble(_));
        if over && !ears.getting() {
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

fn content(ui: &mut Ui, talk: &Talk, microphone: bool, ears: &mut Ears) -> Option<Pressed> {
    let c = theme::colors(ui);
    let mut pressed = None;
    let (picture, color, title) = match talk {
        Talk::Listening(_) => (icon::MIC, c.danger, "I'm listening"),
        Talk::Thinking(_) => (icon::CHAT, c.accent, "Let me think"),
        Talk::Answer(..) | Talk::Again(_) => (icon::CHAT, c.accent, "Sali"),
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
                ui.label(theme::symbol(picture, 16.0).color(color));
                ui.add(Label::new(strong(title).size(15.0).color(c.ink)).truncate());
            });
        });
    });
    match talk {
        Talk::Listening(words) if words.is_empty() => {
            ui.label(theme::quiet("Ask me something about your PC."));
        }
        Talk::Listening(words) => {
            ui.label(words);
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
        theme::icon_line(ui, icon::MIC, c.danger, text);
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
    if microphone {
        ui.add_space(4.0);
        ears.offer(ui);
    }
    pressed
}
