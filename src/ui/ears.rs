//! Whisper in the settings: get it, see that it is on, or remove it.

use super::theme::{self, icon, muted, strong};
use crate::format::bytes;
use crate::whisper;
use eframe::egui::{ProgressBar, Ui};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

#[derive(Default)]
enum State {
    #[default]
    Unknown,
    Missing,
    Getting(Arc<AtomicU64>, Receiver<Result<(), String>>),
    Ready,
    /// You pressed Remove, and haven't confirmed it yet.
    Removing,
}

#[derive(Default)]
pub struct Ears {
    state: State,
    problem: Option<String>,
}

impl Ears {
    fn get(&mut self) {
        let done = Arc::new(AtomicU64::new(0));
        let (tx, rx) = channel();
        let shared = done.clone();
        std::thread::spawn(move || {
            let _ = tx.send(whisper::install(&shared).map_err(|e| e.to_string()));
        });
        self.problem = None;
        self.state = State::Getting(done, rx);
    }

    fn poll(&mut self) {
        if let State::Getting(_, answer) = &self.state {
            match answer.try_recv() {
                Ok(Ok(())) => self.state = State::Ready,
                Ok(Err(why)) => (self.problem, self.state) = (Some(why), State::Missing),
                Err(TryRecvError::Disconnected) => self.state = State::Unknown,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let State::Unknown = self.state {
            let ready = whisper::ready().is_some();
            self.state = if ready { State::Ready } else { State::Missing };
        }
    }

    pub fn getting(&self) -> bool {
        matches!(self.state, State::Getting(..))
    }

    /// Offers Whisper where you talk, until you have it.
    pub fn offer(&mut self, ui: &mut Ui) {
        self.poll();
        if !matches!(self.state, State::Ready | State::Removing) {
            self.content(ui);
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        self.content(ui);
    }

    fn content(&mut self, ui: &mut Ui) {
        let c = theme::colors(ui);
        if let Some(why) = &self.problem {
            theme::icon_line(ui, icon::WARNING, c.warn, strong(format!("{why}.")));
        }
        match &self.state {
            State::Unknown => {}
            State::Missing => {
                ui.label(muted(
                    "Do I get words wrong? With Whisper I understand English much better. It runs on this PC too.",
                ));
                let label = format!("Get Whisper ({})", bytes(whisper::SIZE));
                if theme::filled(ui, icon::DOWNLOAD, &label, true).clicked() {
                    self.get();
                }
            }
            State::Getting(done, _) => {
                let done = done.load(SeqCst);
                ui.label(strong(if done < whisper::SIZE {
                    "Getting Whisper…"
                } else {
                    "Trying it…"
                }));
                let part = done as f32 / whisper::SIZE as f32;
                ui.add(ProgressBar::new(part).desired_height(6.0).fill(c.accent));
                ui.label(muted(format!(
                    "{} of {}",
                    bytes(done),
                    bytes(whisper::SIZE)
                )));
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
            State::Ready => {
                theme::icon_line(ui, icon::CHECK, c.good, strong("Whisper listens to you"));
                if theme::subtle_button(ui, icon::DELETE, "Remove Whisper").clicked() {
                    self.state = State::Removing;
                }
            }
            State::Removing => {
                let detail =
                    "Sali then uses the speech recognition of Windows. You can get Whisper again.";
                match theme::sure(ui, "Remove Whisper?", detail, "Remove") {
                    Some(true) => {
                        self.problem = whisper::remove().err().map(|e| e.to_string());
                        self.state = State::Unknown;
                    }
                    Some(false) => self.state = State::Ready,
                    None => {}
                }
            }
        }
    }
}
