//! The Tools tab: everything that looks after the PC or helps you work, one tile for each.

use super::clean::Clean;
use super::theme::{self, icon, muted, strong};
use crate::care::{self, Big, Installed, Startup};
use crate::clipboard::{self, History};
use crate::focus::{self, Focus, Part};
use crate::format::bytes;
use crate::speed::{self, Speed};
use crate::tools::Tools;
use crate::week::Week;
use eframe::egui::{
    self, Align, Align2, Context, FontId, Label, Layout, ScrollArea, Sense, Spinner, Stroke,
    StrokeKind, TextEdit, Ui, pos2, vec2,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Clean,
    Startup,
    Big,
    Uninstall,
    Speed,
    Clipboard,
    Focus,
    Week,
}

const TOOLS: [(Tool, char, &str, &str); 8] = [
    (Tool::Clean, icon::BROOM, "Clean", "Delete cache files"),
    (Tool::Big, icon::DISK, "Big files", "See what fills the disk"),
    (Tool::Uninstall, icon::APP, "Uninstall", "Remove apps"),
    (Tool::Startup, icon::POWER, "Startup apps", "Start Windows faster"),
    (Tool::Speed, icon::NETWORK, "Speed test", "Check your internet"),
    (Tool::Clipboard, icon::PASTE, "Clipboard", "What you copied"),
    (Tool::Focus, icon::TIMER, "Focus timer", "Work without news"),
    (Tool::Week, icon::CALENDAR, "Weekly report", "How your PC did"),
];

impl Tool {
    pub fn picture(self) -> char {
        let tile = TOOLS.iter().find(|t| t.0 == self);
        tile.map_or(icon::TOOLS, |t| t.1)
    }
}

/// Work on another thread, and what came of it.
struct Task<T>(Arc<Mutex<(bool, Option<T>)>>);

impl<T> Default for Task<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new((false, None))))
    }
}

impl<T: Clone + Send + 'static> Task<T> {
    fn start(&self, ctx: &Context, work: impl FnOnce() -> T + Send + 'static) {
        let mut state = self.0.lock().unwrap();
        if std::mem::replace(&mut state.0, true) {
            return;
        }
        let (shared, ctx) = (self.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = work();
            *shared.lock().unwrap() = (false, Some(result));
            ctx.request_repaint();
        });
    }

    fn busy(&self) -> bool {
        self.0.lock().unwrap().0
    }

    fn get(&self) -> Option<T> {
        self.0.lock().unwrap().1.clone()
    }

    fn change(&self, how: impl FnOnce(&mut T)) {
        if let Some(value) = &mut self.0.lock().unwrap().1 {
            how(value);
        }
    }
}

#[derive(Default)]
pub struct Toolbox {
    pub open: Option<Tool>,
    pub clean: Clean,
    pub focus: Focus,
    pub week: Week,
    pub history: History,
    minutes: Option<u32>,
    startup: Task<Vec<Startup>>,
    big: Task<Vec<Big>>,
    /// Ends the search for big files, and counts the files it saw.
    search: (Arc<AtomicBool>, Arc<AtomicU64>),
    apps: Task<Vec<Installed>>,
    filter: String,
    /// What you are asked about, by its name or path.
    sure: Option<String>,
    /// What came of the last thing you did here.
    said: Option<String>,
    speed: Task<Option<String>>,
    measured: Arc<Mutex<Speed>>,
}

fn waiting(ui: &mut Ui, text: &str) {
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(Spinner::new().size(18.0));
            ui.label(muted(text));
        });
    });
}

fn tile(ui: &mut Ui, width: f32, picture: char, name: &str, hint: &str, live: bool) -> bool {
    let c = theme::colors(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 92.0), Sense::click());
    let on = response.hovered() || response.has_focus();
    let p = ui.painter();
    p.rect_filled(rect, 18, if on { c.card_alt } else { c.card });
    let line = if on { c.accent } else { c.line };
    p.rect_stroke(rect, 18, Stroke::new(1.0, line), StrokeKind::Inside);
    let middle = rect.min + vec2(25.0, 24.0);
    p.text(middle, Align2::CENTER_CENTER, picture, theme::icon_font(20.0), c.accent);
    let at = pos2(rect.left() + 14.0, rect.bottom() - 41.0);
    p.text(at, Align2::LEFT_TOP, name, FontId::new(14.0, theme::bold()), c.ink);
    let at = pos2(at.x, rect.bottom() - 23.0);
    let ink = if live { c.accent } else { c.muted };
    p.text(at, Align2::LEFT_TOP, hint, FontId::proportional(12.0), ink);
    response.widget_info(|| {
        let text = format!("{name}. {hint}");
        egui::WidgetInfo::labeled(egui::Role::Button, true, text)
    });
    response.clicked()
}

/// A name with a line below it, and room for buttons on the right.
fn row(ui: &mut Ui, name: &str, about: &str, buttons: impl FnOnce(&mut Ui)) {
    theme::card(ui, |ui| {
        let size = vec2(ui.available_width(), 34.0);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            buttons(ui);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(Label::new(strong(name)).truncate()).on_hover_text(name);
                ui.add(Label::new(muted(about)).truncate());
            });
        });
    });
    ui.add_space(4.0);
}

fn list(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    let list = ScrollArea::vertical().id_salt(id).auto_shrink(false);
    list.show(ui, add);
}

/// "3 months ago"
fn ago(days: i64) -> String {
    match days {
        ..=0 => "today".into(),
        1 => "yesterday".into(),
        2..=59 => format!("{days} days ago"),
        60..=729 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

impl Toolbox {
    pub fn new(week: Week) -> Self {
        Self {
            week,
            ..Default::default()
        }
    }

    pub fn go_to(&mut self, tool: Option<Tool>) {
        self.open = tool;
        (self.sure, self.said) = (None, None);
    }

    /// `remember` is whether the clipboard history is on.
    pub fn show(&mut self, ui: &mut Ui, tools: &Tools, remember: &mut bool) {
        let now = ui.input(|i| i.time);
        let Some(open) = self.open else {
            return self.tiles(ui, *remember, now);
        };
        let (_, picture, name, _) = TOOLS.iter().find(|t| t.0 == open).expect("all are listed");
        ui.horizontal(|ui| {
            if theme::icon_button(ui, icon::BACK, "All tools").clicked() {
                self.go_to(None);
            }
            ui.add_space(2.0);
            theme::heading(ui, *picture, name);
        });
        ui.add_space(6.0);
        if let Some(said) = &self.said {
            ui.label(strong(said));
            ui.add_space(4.0);
        }
        match open {
            Tool::Clean => self.clean.show(ui, tools),
            Tool::Startup => self.startup(ui),
            Tool::Big => self.big(ui),
            Tool::Uninstall => self.uninstall(ui),
            Tool::Speed => self.speed(ui),
            Tool::Clipboard => self.clipboard(ui, remember),
            Tool::Focus => self.focus(ui, now),
            Tool::Week => self.week(ui),
        }
    }

    fn tiles(&mut self, ui: &mut Ui, remember: bool, now: f64) {
        theme::says(ui, "What can I do for you?");
        list(ui, "tools", |ui| {
            let gap = 6.0;
            let width = (ui.available_width() - gap) / 2.0;
            for pair in TOOLS.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (tool, picture, name, hint) in pair {
                        let live = match tool {
                            Tool::Focus => self.focus.left(now).map(|(part, left)| match part {
                                Part::Work => format!("{left} left"),
                                Part::Break => format!("Break, {left} left"),
                            }),
                            Tool::Clipboard if remember => Some("On".into()),
                            _ => None,
                        };
                        let text = live.as_deref().unwrap_or(hint);
                        if tile(ui, width, *picture, name, text, live.is_some()) {
                            self.go_to(Some(*tool));
                        }
                    }
                });
                ui.add_space(gap - ui.spacing().item_spacing.y.min(gap));
            }
        });
        if self.focus.left(now).is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn startup(&mut self, ui: &mut Ui) {
        let Some(apps) = self.startup.get() else {
            self.startup.start(ui.ctx(), care::startup_apps);
            return waiting(ui, "Looking at what starts with Windows…");
        };
        ui.label(theme::quiet(
            "These start with Windows. Turning one off doesn't remove it: you can still open it yourself.",
        ));
        ui.add_space(4.0);
        list(ui, "startup", |ui| {
            if apps.is_empty() {
                ui.label(muted("Nothing starts with Windows."));
            }
            for (i, app) in apps.iter().enumerate() {
                let about = match (app.everyone, app.on) {
                    (true, true) => "On for everybody. Change it in the Task Manager.",
                    (true, false) => "Off for everybody",
                    (false, _) => &app.program,
                };
                row(ui, &app.name, about, |ui| {
                    let (mut on, can) = (app.on, !app.everyone);
                    let tick = egui::Checkbox::without_text(&mut on);
                    let tick = ui.add_enabled(can, tick);
                    tick.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::CheckBox, can, app.on, &app.name)
                    });
                    if tick.changed() {
                        match care::set_startup(app, on) {
                            Ok(()) => {
                                self.startup.change(|all| all[i].on = on);
                                self.said = None;
                            }
                            Err(e) => self.said = Some(format!("{e}.")),
                        }
                    }
                });
            }
        });
    }

    fn big(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.big.busy() {
            let seen = self.search.1.load(SeqCst);
            waiting(ui, &format!("Looked at {seen} files…"));
            ui.add_space(4.0);
            if theme::subtle_button(ui, icon::STOP, "Stop").clicked() {
                self.search.0.store(true, SeqCst);
            }
            return ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let found = self.big.get();
        ui.label(theme::quiet(
            "Your own files of 100 MB or more. Files of apps and Windows aren't listed.",
        ));
        ui.add_space(4.0);
        let search = if found.is_some() { "Search again" } else { "Search" };
        if theme::filled(ui, icon::SEARCH, search, true).clicked() {
            self.said = None;
            let (stop, seen) = self.search.clone();
            stop.store(false, SeqCst);
            seen.store(0, SeqCst);
            self.big.start(&ctx, move || care::big_files(&stop, &seen));
        }
        let Some(found) = found else { return };
        ui.add_space(6.0);
        list(ui, "big", |ui| {
            if found.is_empty() {
                ui.label(muted("No big files found."));
            }
            for file in &found {
                let path = file.path.display().to_string();
                let name = file.path.file_name().unwrap_or_default().to_string_lossy();
                if self.sure.as_ref() == Some(&path) {
                    let question = format!("Delete {name}?");
                    let detail = format!(
                        "{} goes to the Recycle Bin. The space becomes free when you empty it.",
                        bytes(file.size)
                    );
                    if let Some(yes) = theme::sure(ui, &question, &detail, "Delete") {
                        self.sure = None;
                        if yes {
                            self.said = Some(match care::recycle(&file.path) {
                                Ok(()) => {
                                    self.big.change(|all| all.retain(|f| f != file));
                                    format!("{name} is in the Recycle Bin.")
                                }
                                Err(e) => format!("{e}."),
                            });
                        }
                    }
                    continue;
                }
                let folder = file.path.parent().map(|p| p.display().to_string());
                row(ui, &name, &folder.unwrap_or_default(), |ui| {
                    if theme::icon_button(ui, icon::DELETE, &format!("Delete {name}")).clicked() {
                        self.sure = Some(path);
                    }
                    if theme::icon_button(ui, icon::OPEN_FOLDER, "Show in folder").clicked() {
                        crate::shell::show_in_folder(&file.path);
                    }
                    ui.label(strong(bytes(file.size)));
                });
            }
        });
    }

    fn uninstall(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some(apps) = self.apps.get().filter(|_| !self.apps.busy()) else {
            self.apps.start(&ctx, care::installed);
            return waiting(ui, "Looking at your apps…");
        };
        ui.horizontal(|ui| {
            if theme::icon_button(ui, icon::REFRESH, "Look again").clicked() {
                self.said = None;
                self.apps.start(&ctx, care::installed);
            }
            let search = TextEdit::singleline(&mut self.filter).hint_text("Search an app");
            ui.add(search.desired_width(f32::INFINITY));
        });
        ui.add_space(6.0);
        let today = crate::clock::now().div_euclid(crate::clock::DAY);
        let wanted = self.filter.trim().to_lowercase();
        list(ui, "apps", |ui| {
            let fits = |a: &&Installed| {
                a.name.to_lowercase().contains(&wanted) || a.maker.to_lowercase().contains(&wanted)
            };
            for app in apps.iter().filter(fits) {
                if self.sure.as_ref() == Some(&app.name) {
                    let question = format!("Uninstall {}?", app.name);
                    let detail = "Its own uninstaller opens, and Windows may ask for permission.";
                    if let Some(yes) = theme::sure(ui, &question, detail, "Uninstall") {
                        self.sure = None;
                        if yes {
                            self.said = Some(match care::uninstall(app) {
                                Ok(()) => "Follow its uninstaller, then look again here.".into(),
                                Err(e) => format!("{e}."),
                            });
                        }
                    }
                    continue;
                }
                let about = match app.used {
                    Some(day) => format!("Last used {}", ago(today - day)),
                    None => app.maker.clone(),
                };
                row(ui, &app.name, &about, |ui| {
                    let tip = format!("Uninstall {}", app.name);
                    if theme::icon_button(ui, icon::DELETE, &tip).clicked() {
                        self.sure = Some(app.name.clone());
                    }
                    if app.size > 0 {
                        ui.label(strong(bytes(app.size)));
                    }
                });
            }
        });
    }

    fn speed(&mut self, ui: &mut Ui) {
        let (busy, now) = (self.speed.busy(), *self.measured.lock().unwrap());
        theme::card(ui, |ui| {
            let value = |v: Option<f32>, unit: &str| match v {
                Some(v) if v < 10.0 => format!("{v:.1} {unit}"),
                Some(v) => format!("{v:.0} {unit}"),
                None if busy => "…".into(),
                None => "Not measured".into(),
            };
            for (picture, name, text) in [
                (icon::DOWNLOAD, "Download", value(now.down, "Mbit/s")),
                (icon::UPLOAD, "Upload", value(now.up, "Mbit/s")),
                (icon::CLOCK, "Answer time", value(now.answer, "ms")),
            ] {
                ui.horizontal(|ui| {
                    ui.set_min_height(34.0);
                    theme::heading(ui, picture, name);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(strong(text).size(18.0));
                    });
                });
            }
        });
        ui.add_space(6.0);
        if busy {
            waiting(ui, "Measuring. This takes about 15 seconds.");
            return ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        if let Some(Some(problem)) = self.speed.get() {
            ui.label(strong(problem));
        }
        if theme::filled(ui, icon::NETWORK, "Start the test", true).clicked() {
            *self.measured.lock().unwrap() = Speed::default();
            let measured = self.measured.clone();
            self.speed.start(ui.ctx(), move || {
                speed::measure(&measured).err().map(|e| format!("{e}."))
            });
        }
        ui.add_space(4.0);
        ui.label(theme::quiet(
            "It sends and receives up to 450 MB with Cloudflare's speed test. Mind this if you pay for your data.",
        ));
    }

    fn clipboard(&mut self, ui: &mut Ui, on: &mut bool) {
        ui.checkbox(on, "Remember the text I copy");
        ui.label(theme::quiet(
            "The last 30 texts, only until Sali closes. They are never saved or sent. Password managers mark their passwords, and those are left out. A password you copy from elsewhere is not.",
        ));
        ui.add_space(6.0);
        if !*on {
            return;
        }
        let all = self.history.list();
        if all.is_empty() {
            ui.label(muted("Copy something, and it appears here."));
            return;
        }
        if theme::subtle_button(ui, icon::DELETE, "Forget all").clicked() {
            self.history.clear();
        }
        ui.add_space(4.0);
        list(ui, "copied", |ui| {
            for text in &all {
                let line = text.split_whitespace().take(40).collect::<Vec<_>>().join(" ");
                let size = match text.chars().count() {
                    1 => "1 letter".into(),
                    n => format!("{n} letters"),
                };
                row(ui, &line, &size, |ui| {
                    if theme::icon_button(ui, icon::CLOSE, "Forget this").clicked() {
                        self.history.forget(text);
                    }
                    if theme::icon_button(ui, icon::COPY, "Copy again").clicked() {
                        let done = clipboard::copy(text);
                        self.said = (!done).then(|| "Another app is using the clipboard.".into());
                    }
                });
            }
        });
        // New texts come from another thread.
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }

    fn focus(&mut self, ui: &mut Ui, now: f64) {
        let running = self.focus.left(now);
        theme::card(ui, |ui| {
            ui.vertical_centered(|ui| {
                let minutes = self.minutes.unwrap_or(25);
                let (about, time) = match &running {
                    Some((Part::Work, left)) => ("Time to focus", left.clone()),
                    Some((Part::Break, left)) => ("Take a break", left.clone()),
                    None => ("Ready when you are", format!("{minutes}:00")),
                };
                ui.add_space(6.0);
                ui.label(muted(about));
                ui.label(strong(time).size(46.0));
                ui.add_space(6.0);
            });
        });
        ui.add_space(6.0);
        if running.is_some() {
            if theme::filled(ui, icon::STOP, "Stop", true).clicked() {
                self.focus.stop();
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        } else {
            let chosen = self.minutes.unwrap_or(25);
            if let Some(minutes) = theme::choices(ui, chosen, &focus::LENGTHS) {
                self.minutes = Some(minutes);
            }
            ui.add_space(4.0);
            if theme::filled(ui, icon::TIMER, "Start", true).clicked() {
                self.focus.start(chosen, now);
            }
        }
        ui.add_space(4.0);
        ui.label(theme::quiet(
            "While you focus, messages and warnings from Sali wait. Reminders still come. Other apps aren't silenced.",
        ));
    }

    fn week(&mut self, ui: &mut Ui) {
        let Some(report) = self.week.report() else {
            theme::says(ui, "I don't know enough yet.");
            ui.label(theme::quiet(
                "Leave Sali open for a few minutes. Once a week I also show you a report. It stays on this PC.",
            ));
            return;
        };
        theme::says(ui, &report.headline);
        theme::card(ui, |ui| {
            for (name, value) in &report.lines {
                ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    ui.label(muted(*name));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(Label::new(strong(value)).wrap());
                    });
                });
            }
        });
        ui.add_space(4.0);
        ui.label(theme::quiet("The last 7 days, while Sali was open. It stays on this PC."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_one_tile() {
        for (i, (tool, ..)) in TOOLS.iter().enumerate() {
            assert!(!TOOLS[..i].iter().any(|t| t.0 == *tool));
        }
        assert_eq!((ago(0), ago(1), ago(45)), ("today".into(), "yesterday".into(), "45 days ago".into()));
        assert_eq!((ago(90), ago(800)), ("3 months ago".into(), "2 years ago".into()));
    }
}
