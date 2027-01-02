//! What Sali needs to understand you: get it, choose your language, or remove it.

use super::Tail;
use super::glass::Glass;
use super::notice::hang;
use super::theme::{self, icon, muted, strong};
use crate::format::bytes;
use crate::whisper::{self, Speech};
use eframe::egui::{Context, Pos2, ProgressBar, Ui};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

struct Getting {
    done: Arc<AtomicU64>,
    size: u64,
    answer: Receiver<Result<(), String>>,
}

pub struct Ears {
    speech: Speech,
    /// You want the natural voice.
    natural: bool,
    /// How much is missing for `speech`. Unknown until it is looked up.
    missing: Option<u64>,
    getting: Option<Getting>,
    /// You pressed Remove, and haven't confirmed it yet.
    removing: bool,
    problem: Option<String>,
    /// You wanted to speak, so the question is on the screen.
    pub asking: bool,
    /// Until Sali starts again, the recognition of Windows is good enough for you.
    windows: bool,
    pub height: f32,
}

impl Default for Ears {
    fn default() -> Self {
        Self {
            speech: Speech::default(),
            natural: true,
            missing: None,
            getting: None,
            removing: false,
            problem: None,
            asking: false,
            windows: false,
            height: 190.0,
        }
    }
}

impl Ears {
    fn get(&mut self) {
        let done = Arc::new(AtomicU64::new(0));
        let (tx, answer) = channel();
        let (shared, speech, natural) = (done.clone(), self.speech, self.natural);
        std::thread::spawn(move || {
            let _ = tx.send(whisper::install(speech, natural, &shared).map_err(|e| e.to_string()));
        });
        self.problem = None;
        let size = self.missing.unwrap_or(0).max(1);
        self.getting = Some(Getting { done, size, answer });
    }

    /// Can you speak now? Otherwise Sali first has to ask.
    pub fn are_ready(&mut self, speech: Speech, natural: bool) -> bool {
        if let Some(getting) = &self.getting {
            match getting.answer.try_recv() {
                Err(TryRecvError::Empty) => {}
                answer => {
                    self.problem = answer.ok().and_then(Result::err);
                    (self.getting, self.missing) = (None, None);
                }
            }
        }
        if (self.speech, self.natural) != (speech, natural) {
            (self.speech, self.natural, self.missing) = (speech, natural, None);
        }
        let missing = *self.missing.get_or_insert_with(|| whisper::missing(speech, natural));
        self.windows || (missing == 0 && self.getting.is_none())
    }

    /// The question below the pill. True if the window changed.
    pub fn card(&mut self, ctx: &Context, glass: &Glass, at: Pos2, tail: Tail) -> bool {
        let mut height = self.height;
        let shown = hang(ctx, glass, "ears", at, Some(tail), &mut height, |ui| {
            self.question(ui)
        });
        self.height = height;
        shown.reshaped
    }

    /// The question in the panel.
    pub fn ask(&mut self, ui: &mut Ui) {
        if self.asking {
            theme::card(ui, |ui| self.question(ui));
            ui.add_space(6.0);
        }
    }

    fn question(&mut self, ui: &mut Ui) {
        let c = theme::colors(ui);
        if self.getting.is_some() {
            self.progress(ui);
            if theme::subtle_button(ui, icon::CLOSE, "Hide").clicked() {
                self.asking = false;
            }
        } else if self.missing == Some(0) {
            theme::icon_line(ui, icon::CHECK, c.good, strong("Now I understand you well"));
            ui.label(muted("Press the microphone and talk to me."));
            if theme::filled(ui, icon::CHECK, "OK", true).clicked() {
                self.asking = false;
            }
        } else {
            let only_voice = whisper::missing(self.speech, false) == 0;
            let title = if only_voice { "I have a new, natural voice" } else { "Let me understand you properly" };
            theme::heading(ui, icon::MIC, title);
            let languages = match self.speech {
                Speech::Both => "English and Sinhala",
                Speech::English => "English",
                Speech::Sinhala => "Sinhala",
            };
            let voice = if self.natural { " and to speak with a natural voice" } else { "" };
            ui.label(muted(if only_voice {
                "It needs one download, and then works without the internet.".into()
            } else {
                format!("I need one download to understand {languages}{voice}. After that your voice never leaves this PC. You can change this in Settings, under Voice.")
            }));
            self.offer(ui);
            if theme::subtle_button(ui, icon::MIC, "Not now, use Windows").clicked() {
                (self.windows, self.asking) = (true, false);
            }
            if !only_voice {
                ui.label(muted("Windows knows no Sinhala and gets many words wrong."));
            }
        }
    }

    fn offer(&mut self, ui: &mut Ui) {
        let c = theme::colors(ui);
        if let Some(why) = &self.problem {
            theme::icon_line(ui, icon::WARNING, c.warn, strong(format!("{why}.")));
        }
        let label = format!("Download ({})", bytes(self.missing.unwrap_or(0)));
        if theme::filled(ui, icon::DOWNLOAD, &label, true).clicked() {
            self.get();
        }
    }

    fn progress(&mut self, ui: &mut Ui) {
        let Some(getting) = &self.getting else { return };
        let done = getting.done.load(SeqCst);
        ui.label(strong(if done < getting.size {
            "Getting the speech files…"
        } else {
            "Trying it…"
        }));
        let part = done as f32 / getting.size as f32;
        let bar = ProgressBar::new(part).desired_height(6.0);
        ui.add(bar.fill(theme::colors(ui).accent));
        ui.label(muted(format!("{} of {}", bytes(done), bytes(getting.size))));
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }

    /// In the settings.
    pub fn show(&mut self, ui: &mut Ui, speech: &mut Speech) {
        let c = theme::colors(ui);
        ui.label(strong("I speak"));
        if self.getting.is_some() {
            return self.progress(ui);
        }
        if let Some(new) = theme::choices(ui, *speech, &Speech::ALL) {
            *speech = new;
            self.removing = false;
        }
        if self.missing != Some(0) {
            ui.label(muted(
                "Sali needs a download for this. Your voice stays on this PC.",
            ));
            return self.offer(ui);
        }
        let text = match self.speech {
            Speech::Both => "I find out myself which language you speak",
            _ => "I understand you well, and answer sooner",
        };
        theme::icon_line(ui, icon::CHECK, c.good, muted(text));
        if self.removing {
            let detail = "Sali then needs the download again before you can talk to her.";
            match theme::sure(ui, "Remove speech files?", detail, "Remove") {
                Some(true) => {
                    self.problem = whisper::remove().err().map(|e| e.to_string());
                    (self.missing, self.removing) = (None, false);
                }
                Some(false) => self.removing = false,
                None => {}
            }
        } else if theme::subtle_button(ui, icon::DELETE, "Remove speech files").clicked() {
            self.removing = true;
        }
    }
}
