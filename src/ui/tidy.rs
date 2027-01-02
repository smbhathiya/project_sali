//! The automatic clean-up. It waits until something really helps: emptying memory or caches
//! that the PC is using would only make it slower.

use super::theme::{self, icon, muted};
use crate::cleaner::{self, Cleaner};
use crate::format::bytes;
use crate::monitor::{Load, Snapshot};
use crate::{clock, windows};
use eframe::egui::{Context, Ui};
use std::sync::{Arc, Mutex};

/// Memory is freed once it has been this full, in percent, for this long, in seconds. That is a
/// little before Sali warns that it is almost full.
const FULL: f32 = 80.0;
const FOR: f64 = 20.0;
/// How long to wait before the next time, in seconds. Longer if it hardly helped.
const AGAIN: f64 = 30.0 * 60.0;
const AGAIN_LITTLE: f64 = 2.0 * 60.0 * 60.0;
const LITTLE: u64 = 300_000_000;
/// Old files go once a day, in minutes.
const DAY: i64 = 24 * 60;
/// Only files that nobody touched for so many days.
const OLD: u32 = 7;
/// What may go by itself. Browser and graphics caches stay: without them pages and games are slow.
const FILES: [&str; 2] = ["temp", "crashes"];

#[derive(Default)]
struct Work {
    busy: bool,
    /// How much memory came free, until somebody looks.
    memory: Option<u64>,
    /// How many bytes of files were deleted, until somebody counts them.
    files: u64,
    last: Option<String>,
}

#[derive(Default)]
pub struct Tidy {
    full_since: Option<f64>,
    next: f64,
    work: Arc<Mutex<Work>>,
}

impl Tidy {
    fn wants_memory(&mut self, s: &Snapshot, time: f64) -> bool {
        if !s.ready || s.memory_percent() < FULL {
            self.full_since = None;
            return false;
        }
        time - *self.full_since.get_or_insert(time) >= FOR && time >= self.next
    }

    fn wants_files(s: &Snapshot, now: i64, tidied: i64) -> bool {
        // A clock that was set back must not stop it for long.
        let due = now - tidied >= DAY || tidied > now;
        let plugged = s.battery.is_none_or(|(_, charging)| charging);
        s.ready && due && plugged && s.cpu < 30.0 && s.load() == Load::Calm
    }

    /// Call this often while it is turned on. `tidied` is when files were deleted last. Gives how
    /// many bytes of files have gone since the last call.
    pub fn look(&mut self, ctx: &Context, s: &Snapshot, time: f64, tidied: &mut i64) -> u64 {
        let (busy, freed, gone) = {
            let mut work = self.work.lock().unwrap();
            (work.busy, work.memory.take(), std::mem::take(&mut work.files))
        };
        if let Some(freed) = freed {
            self.next = time + if freed < LITTLE { AGAIN_LITTLE } else { AGAIN };
        }
        if busy {
            return gone;
        }
        if self.wants_memory(s, time) {
            self.full_since = None;
            self.next = time + AGAIN;
            self.start(ctx, || {
                let freed = windows::boost_memory();
                (Some(freed), 0, format!("freed {} of memory", bytes(freed)))
            });
        } else if Self::wants_files(s, clock::now(), *tidied) && windows::can_interrupt() {
            *tidied = clock::now();
            self.start(ctx, || {
                let gone = Cleaner::for_user().map_or(0, |cleaner| {
                    let old = FILES.iter().filter_map(|id| cleaner::category(id));
                    old.map(|c| cleaner.clean_older(c, OLD).bytes).sum()
                });
                let text = match gone {
                    0 => "no old files to delete".into(),
                    _ => format!("deleted {} of old temporary files", bytes(gone)),
                };
                (None, gone, text)
            });
        }
        gone
    }

    fn start(&self, ctx: &Context, job: impl FnOnce() -> (Option<u64>, u64, String) + Send + 'static) {
        self.work.lock().unwrap().busy = true;
        let (shared, ctx) = (self.work.clone(), ctx.clone());
        std::thread::spawn(move || {
            let (memory, files, text) = job();
            let now = clock::now();
            let mut work = shared.lock().unwrap();
            work.busy = false;
            work.memory = memory;
            work.files += files;
            work.last = Some(format!("{}: {text}.", clock::label(now, now)));
            ctx.request_repaint();
        });
    }

    /// The card in the settings.
    pub fn show(&self, ui: &mut Ui, on: &mut bool) {
        theme::card(ui, |ui| {
            theme::heading(ui, icon::BROOM, "Automatic clean-up");
            ui.checkbox(on, "Keep my PC tidy by itself");
            for (picture, text) in [
                (icon::MEMORY, "When memory is over 80% full, background apps give back what they aren't using. Nothing is closed."),
                (icon::CLOCK, "Once a day, while the PC is calm, temporary files and crash reports older than 7 days are deleted for good."),
                (icon::SHIELD, "Your own files stay, and so do the caches that keep browsers and games fast."),
            ] {
                theme::icon_line(ui, picture, theme::colors(ui).muted, muted(text));
            }
            let work = self.work.lock().unwrap();
            if *on {
                let text = match (&work.last, work.busy) {
                    (_, true) => "Tidying up now…",
                    (Some(last), _) => last,
                    _ => "Sali is watching. Nothing needed cleaning yet.",
                };
                ui.label(theme::quiet(text));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(memory: u64, cpu: f32) -> Snapshot {
        Snapshot {
            ready: true,
            cpu,
            memory_used: memory,
            memory_total: 100,
            ..Default::default()
        }
    }

    #[test]
    fn frees_memory_only_when_it_stays_full() {
        let mut t = Tidy::default();
        assert!(!t.wants_memory(&pc(79, 5.0), 0.0));
        assert!(!t.wants_memory(&pc(90, 5.0), 10.0));
        assert!(!t.wants_memory(&pc(60, 5.0), 25.0), "a short peak");
        assert!(!t.wants_memory(&pc(90, 5.0), 40.0));
        assert!(t.wants_memory(&pc(90, 5.0), 61.0));
        t.next = 61.0 + AGAIN;
        assert!(!t.wants_memory(&pc(90, 5.0), 600.0), "not again so soon");
        assert!(t.wants_memory(&pc(90, 5.0), 62.0 + AGAIN));
    }

    #[test]
    fn deletes_files_once_a_day_while_the_pc_is_calm() {
        let now = 1_000_000;
        let wants = |s: &Snapshot, tidied| Tidy::wants_files(s, now, tidied);
        assert!(wants(&pc(50, 5.0), 0) && wants(&pc(50, 5.0), now - DAY));
        assert!(!wants(&pc(50, 5.0), now - DAY + 1), "already today");
        assert!(wants(&pc(50, 5.0), now + 5), "the clock was set back");
        assert!(!wants(&pc(50, 60.0), 0), "busy");
        assert!(!wants(&Snapshot::default(), 0), "nothing known yet");
        let on_battery = Snapshot { battery: Some((80, false)), ..pc(50, 5.0) };
        assert!(!wants(&on_battery, 0));
    }

    #[test]
    fn what_goes_by_itself_needs_no_program_closed() {
        for id in FILES {
            assert!(cleaner::category(id).is_some_and(|c| c.program.is_none()), "{id}");
        }
    }
}
