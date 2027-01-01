//! Pop-up notifications: a small piece of the same glass, which hangs below the pill like the panel.
//! Without the pill, or while the panel is open, it is in the corner of the screen.
//! A reminder stays until you answer it. Anything else leaves by itself.

use super::glass::Glass;
use super::theme::{self, icon, strong};
use super::{TAIL, Tail, below_or_above};
use crate::clock;
use crate::format::bytes;
use crate::lan::To;
use crate::monitor::{Snapshot, percent};
use crate::notes::Note;
use eframe::egui::{
    self, Align, CentralPanel, Context, Frame, Label, Layout, Margin, Pos2, Rect, Ui,
    ViewportBuilder, ViewportId, pos2, vec2,
};
use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

pub const WIDTH: f32 = 364.0;
/// How long news stays, in seconds.
const STAY: f32 = 9.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Monitor,
    Clean,
    Chat(To),
    Update,
}

#[derive(Clone, PartialEq, Debug)]
pub struct News {
    pub title: String,
    pub text: String,
    pub target: Target,
}

pub enum Pressed {
    Done(u64),
    Snooze(u64),
    Open(Target),
}

/// What the pop-up shows, to notice when that changes.
#[derive(Clone, PartialEq)]
enum Showing {
    Reminder(u64, i64),
    News(News),
}

pub struct Notices {
    news: VecDeque<News>,
    showing: Option<Showing>,
    left: f32,
    height: f32,
}

impl Default for Notices {
    fn default() -> Self {
        Self {
            news: VecDeque::new(),
            showing: None,
            left: STAY,
            height: 130.0,
        }
    }
}

#[derive(Default)]
pub struct Outcome {
    pub pressed: Option<Pressed>,
    /// Something new came up.
    pub appeared: bool,
    /// The window was made or changed its size.
    pub reshaped: bool,
}

impl Notices {
    /// News about the same thing replaces what is already waiting.
    pub fn push(&mut self, news: News) {
        match self.news.iter_mut().find(|n| n.target == news.target) {
            Some(old) => *old = news,
            None => self.news.push_back(news),
        }
    }

    /// You are already looking at it.
    pub fn forget_chats(&mut self) {
        self.news.retain(|n| !matches!(n.target, Target::Chat(_)));
    }

    /// Takes the pop-up away for now. It comes back with its sound.
    pub fn hold(&mut self) {
        self.showing = None;
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        glass: &Glass,
        screen: Rect,
        pill: Option<Rect>,
        due: &[&Note],
        now: i64,
    ) -> Outcome {
        let mut out = Outcome::default();
        let next = match (due.first(), self.news.front()) {
            (Some(n), _) => Some(Showing::Reminder(n.id, n.reminder.map_or(0, |r| r.next))),
            (None, Some(news)) => Some(Showing::News(news.clone())),
            (None, None) => None,
        };
        if next != self.showing {
            out.appeared = next.is_some();
            out.reshaped = true;
            self.left = STAY;
            self.showing = next;
        }
        if self.showing.is_none() {
            return out;
        }
        let waiting = due.len() + self.news.len() - 1;
        let size = vec2(WIDTH, self.height);
        let (at, tail) = match pill {
            Some(pill) => {
                let (at, tail) = below_or_above(pill, size, screen);
                (at, Some(tail))
            }
            None => (pos2(screen.right() - WIDTH, screen.top()), None),
        };
        let height = &mut self.height;
        let shown = hang(ctx, glass, "notice", at, tail, height, |ui| {
            let found = match due.first() {
                Some(note) => (reminder(ui, note, now), false),
                None => self.news.front().map_or((None, false), |n| news(ui, n)),
            };
            if waiting > 0 {
                ui.label(theme::muted(format!("{waiting} more")));
            }
            found
        });
        let (pressed, dismissed) = shown.inner;
        out.pressed = pressed;
        out.reshaped |= shown.reshaped;
        if due.is_empty() {
            self.left -= shown.alone;
            if dismissed || self.left <= 0.0 || out.pressed.is_some() {
                self.news.pop_front();
            }
        }
        out
    }
}

pub struct Shown<R> {
    pub inner: R,
    /// The window changed its size.
    pub reshaped: bool,
    /// Seconds since the last time, or 0 while the mouse pointer is on it.
    pub alone: f32,
}

/// A small window of glass that is as high as what is in it.
pub fn hang<R>(
    ctx: &Context,
    glass: &Glass,
    id: &str,
    at: Pos2,
    tail: Option<Tail>,
    height: &mut f32,
    mut add: impl FnMut(&mut Ui) -> R,
) -> Shown<R> {
    let builder = ViewportBuilder::default()
        .with_title("Sali notification")
        .with_inner_size(vec2(WIDTH, *height))
        .with_position(at)
        .with_decorations(false)
        .with_transparent(true)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(false)
        .with_always_on_top();
    ctx.show_viewport_immediate(ViewportId::from_hash_of(id), builder, |ui, _| {
        glass.paint(ui, TAIL, tail.map(|t| t.ends(ui.max_rect())), 0.0);
        let frame = Frame::new().inner_margin(Margin::symmetric(30, 27));
        let used = CentralPanel::default().frame(frame).show(ui, |ui| {
            let inner = add(ui);
            let end = ui.cursor().top() - ui.spacing().item_spacing.y;
            (end - ui.max_rect().top(), inner)
        });
        let (needed, inner) = used.inner;
        let needed = (needed + 54.0).ceil();
        let reshaped = (needed - *height).abs() > 1.0;
        if reshaped {
            *height = needed;
        }
        let (time, over) = ui.input(|i| (i.stable_dt.min(0.2), i.pointer.has_pointer()));
        ui.ctx().request_repaint_after(Duration::from_millis(50));
        Shown {
            inner,
            reshaped,
            alone: if over { 0.0 } else { time },
        }
    })
}

fn body(ui: &mut Ui, text: &str) {
    let c = theme::colors(ui);
    let mut job = egui::text::LayoutJob::simple(
        text.into(),
        egui::FontId::proportional(13.5),
        c.ink,
        ui.available_width(),
    );
    job.wrap.max_rows = 4;
    ui.add(Label::new(job).selectable(false));
}

fn reminder(ui: &mut Ui, note: &Note, now: i64) -> Option<Pressed> {
    let c = theme::colors(ui);
    let mut pressed = None;
    ui.horizontal(|ui| {
        ui.label(theme::symbol(icon::BELL, 16.0).color(c.accent));
        ui.label(strong("Reminder").size(15.0).color(c.accent));
        if let Some(r) = note.reminder {
            ui.label(theme::muted(clock::label(r.at, now)));
        }
    });
    body(ui, &note.text);
    ui.horizontal(|ui| {
        if theme::filled(ui, icon::CHECK, "Done", true).clicked() {
            pressed = Some(Pressed::Done(note.id));
        }
        if theme::subtle_button(ui, icon::CLOCK, "In 10 minutes").clicked() {
            pressed = Some(Pressed::Snooze(note.id));
        }
    });
    pressed
}

fn news(ui: &mut Ui, news: &News) -> (Option<Pressed>, bool) {
    let c = theme::colors(ui);
    let mut dismissed = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            dismissed = theme::icon_button(ui, icon::CLOSE, "Dismiss").clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let picture = match news.target {
                    Target::Monitor => icon::MEMORY,
                    Target::Clean => icon::DISK,
                    Target::Chat(To::Everyone) => icon::GROUP,
                    Target::Chat(_) => icon::CHAT,
                    Target::Update => icon::DOWNLOAD,
                };
                ui.label(theme::symbol(picture, 16.0).color(c.accent));
                let title = strong(&news.title).size(15.0).color(c.accent);
                ui.add(Label::new(title).truncate());
            });
        });
    });
    body(ui, &news.text);
    let (picture, name) = match news.target {
        Target::Chat(_) => (icon::CHAT, "Reply"),
        _ => (icon::NEXT, "Open"),
    };
    let open = theme::filled(ui, picture, name, true).clicked();
    (open.then_some(Pressed::Open(news.target)), dismissed)
}

/// Notices when the PC runs out of memory or disk space, and says so once each time.
#[derive(Default)]
pub struct Watch {
    /// When memory got nearly full, in app seconds.
    full_since: Option<f64>,
    memory_told: bool,
    disks_told: BTreeSet<String>,
}

impl Watch {
    pub fn check(&mut self, s: &Snapshot, time: f64) -> Vec<News> {
        let mut found = vec![];
        if !s.ready {
            return found;
        }
        let memory = s.memory_percent();
        if memory < 85.0 {
            self.memory_told = false;
        }
        if memory < 92.0 {
            self.full_since = None;
        } else if time - *self.full_since.get_or_insert(time) >= 60.0 && !self.memory_told {
            self.memory_told = true;
            let most = s.apps.first().map(|a| a.name.as_str());
            found.push(News {
                title: "Memory is almost full".into(),
                text: match most {
                    Some(app) => format!("{app} uses the most. Closing it would help."),
                    None => "Closing an app would help.".into(),
                },
                target: Target::Monitor,
            });
        }
        for disk in &s.disks {
            let used = percent(disk.used, disk.total);
            if used < 93.0 {
                self.disks_told.remove(&disk.name);
            } else if used >= 95.0 && self.disks_told.insert(disk.name.clone()) {
                let free = disk.total.saturating_sub(disk.used);
                found.push(News {
                    title: format!("Disk {} is almost full", disk.name),
                    text: format!("{} left. I can look for files to clean.", bytes(free)),
                    target: Target::Clean,
                });
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::DiskUse;

    fn pc(memory: u64, disk: u64) -> Snapshot {
        Snapshot {
            ready: true,
            memory_used: memory,
            memory_total: 100,
            disks: vec![DiskUse {
                name: "C:".into(),
                used: disk,
                total: 100,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn warns_once_until_it_gets_better() {
        let mut w = Watch::default();
        assert!(w.check(&pc(95, 50), 0.0).is_empty());
        assert!(w.check(&pc(80, 50), 30.0).is_empty(), "a short peak");
        assert!(w.check(&pc(95, 50), 40.0).is_empty());
        assert_eq!(w.check(&pc(95, 50), 101.0)[0].target, Target::Monitor);
        assert!(w.check(&pc(95, 50), 300.0).is_empty());
        w.check(&pc(50, 50), 301.0);
        w.check(&pc(95, 50), 302.0);
        assert_eq!(w.check(&pc(95, 50), 363.0).len(), 1);

        assert_eq!(w.check(&pc(50, 96), 400.0)[0].target, Target::Clean);
        assert!(w.check(&pc(50, 94), 401.0).is_empty());
        assert!(w.check(&pc(50, 96), 402.0).is_empty(), "still nearly full");
        w.check(&pc(50, 80), 403.0);
        assert_eq!(w.check(&pc(50, 96), 404.0).len(), 1);
    }

    #[test]
    fn newer_news_about_the_same_thing_replaces_the_old() {
        let mut n = Notices::default();
        let news = |text: &str, target| News {
            title: String::new(),
            text: text.into(),
            target,
        };
        n.push(news("one", Target::Chat(To::Everyone)));
        n.push(news("disk", Target::Clean));
        n.push(news("two", Target::Chat(To::Everyone)));
        let texts: Vec<_> = n.news.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, ["two", "disk"]);
        n.forget_chats();
        assert_eq!(n.news.len(), 1);
    }
}
