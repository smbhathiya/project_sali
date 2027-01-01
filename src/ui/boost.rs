//! Boost memory: background programs give back what they aren't using.

use super::notice::{News, Target};
use super::theme::{self, icon, muted};
use crate::format::bytes;
use crate::windows;
use eframe::egui::{Context, Spinner, Ui};
use std::sync::{Arc, Mutex};

/// Less than this isn't worth calling a boost.
const LITTLE: u64 = 100_000_000;

#[derive(Default)]
struct Work {
    busy: bool,
    result: Option<String>,
    news: Option<News>,
}

#[derive(Default)]
pub struct Boost(Arc<Mutex<Work>>);

/// What came of it. `most` is the program that uses the most memory.
fn outcome(freed: u64, most: Option<&str>) -> (String, String) {
    if freed >= LITTLE {
        let text = "Nothing was closed. An app you haven't used for a while may need a moment.";
        return (format!("Freed {} of memory", bytes(freed)), text.into());
    }
    let text = match most {
        Some(app) => format!("Everything is in use. Closing {app} would help the most."),
        None => "Everything is in use. Closing an app would help.".into(),
    };
    ("There was little to free".into(), text)
}

impl Boost {
    /// `tell` shows the result below the pill too.
    pub fn start(&self, ctx: &Context, most: Option<String>, tell: bool) {
        let mut work = self.0.lock().unwrap();
        if work.busy {
            return;
        }
        work.busy = true;
        let (shared, ctx) = (self.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let (title, text) = outcome(windows::boost_memory(), most.as_deref());
            let mut work = shared.lock().unwrap();
            work.busy = false;
            work.result = Some(format!("{title}. {text}"));
            work.news = tell.then_some(News {
                title,
                text,
                target: Target::Monitor,
            });
            ctx.request_repaint();
        });
    }

    pub fn news(&self) -> Option<News> {
        self.0.lock().unwrap().news.take()
    }

    pub fn show(&self, ui: &mut Ui, most: Option<String>) {
        let (busy, result) = {
            let work = self.0.lock().unwrap();
            (work.busy, work.result.clone())
        };
        if busy {
            ui.horizontal(|ui| {
                ui.add(Spinner::new().size(16.0));
                ui.label(muted("Freeing memory…"));
            });
            return;
        }
        if theme::subtle_button(ui, icon::BOLT, "Boost memory")
            .on_hover_text("Background apps give back memory they aren't using. Nothing is closed.")
            .clicked()
        {
            self.start(ui.ctx(), most, false);
        }
        if let Some(result) = result {
            ui.label(muted(result));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_helps_when_there_was_little_to_free() {
        assert_eq!(
            outcome(2_000_000_000, None).0,
            format!("Freed {} of memory", bytes(2_000_000_000))
        );
        let (title, text) = outcome(5_000_000, Some("chrome"));
        assert_eq!(title, "There was little to free");
        assert!(text.contains("Closing chrome"));
    }
}
