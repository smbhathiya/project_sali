//! Sali's windows: the default Top-Center Liquid-Glass Pill, the switchable 3D Girl Avatar,
//! the redesigned companion panel and the tray icon.

mod acting;
mod avatar;
mod characters;
mod chat;
mod clean;
mod toolbox;
mod boost;
mod device;
mod ears;
mod files;
mod glass;
mod liquid;
mod notes;
mod notice;
mod people;
mod person;
mod profile;
mod update;
pub mod talk;
mod theme;
mod tidy;

pub use acting::Action;
use person::Character;

use crate::monitor::{Load, Monitor};
use crate::tools::{Approvals, Job, Tools};
use crate::notes::Notes;
use crate::speed::{Connection, Drops};
use crate::voice::Voice;
use crate::week::Week;
use crate::{bridge, care, clock, windows};
use eframe::egui::{
    self, Align, CentralPanel, Context, Frame, Key, Layout, Margin, PointerButton, Pos2,
    Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use theme::{icon as icons, strong};
use toolbox::Tool;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// The panel window: a modern companion card with room for its speech-bubble tail on any edge.
const PANEL: Vec2 = vec2(416.0, 608.0);
const TAIL: f32 = 15.0;
const GAP: f32 = 4.0;
const SNAP: f32 = 42.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AvatarMode {
    /// Default: sleek, fluid interactive Dynamic-Island Liquid Pill at screen top-center.
    #[default]
    Liquid,
    /// Full 3D character avatar standing/sitting on the desktop floor.
    Girl(Character),
}

impl AvatarMode {
    fn character(self) -> Option<Character> {
        match self {
            Self::Liquid => None,
            Self::Girl(who) => Some(who),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Liquid => "Nova",
            Self::Girl(who) => who.name(),
        }
    }
}

fn saved_file(name: &str) -> anyhow::Result<PathBuf> {
    let folder = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| anyhow::anyhow!("Windows didn't say where to save notes"))?;
    Ok(PathBuf::from(folder).join("Sali").join(name))
}

fn avatar_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Sali\\avatar.txt"))
}

fn read_avatar_mode(file: &Path) -> AvatarMode {
    match std::fs::read_to_string(file).unwrap_or_default().trim() {
        // Sali stands in for Maya and Chloe, who were here before.
        "girl" | "maya" | "chloe" => AvatarMode::Girl(Character::Sali),
        "molly" | "lily" => AvatarMode::Girl(Character::Molly),
        _ => AvatarMode::Liquid,
    }
}

fn write_avatar_mode(file: &Path, mode: AvatarMode) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let tag = match mode {
        AvatarMode::Liquid => "liquid",
        AvatarMode::Girl(Character::Sali) => "girl",
        AvatarMode::Girl(Character::Molly) => "molly",
    };
    std::fs::write(file, tag)
}

fn girl_size_file() -> Option<PathBuf> {
    Some(avatar_file()?.with_file_name("girl-size.txt"))
}

fn read_girl_size(file: &Path) -> f32 {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let size = text.trim().parse().ok().filter(|s: &f32| s.is_finite());
    size.map_or(1.0, |s| s.clamp(*avatar::SIZES.start(), *avatar::SIZES.end()))
}

fn write_girl_size(file: &Path, size: f32) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(file, format!("{size:.2}"))
}

fn initial_girl_size() -> f32 {
    girl_size_file().map_or(1.0, |f| read_girl_size(&f))
}

fn initial_avatar_mode() -> AvatarMode {
    avatar_file().map_or(AvatarMode::Liquid, |f| read_avatar_mode(&f))
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Monitor,
    Tools,
    Claude,
    People,
    Notes,
    Settings,
}

enum Command {
    /// You opened Sali while she was already running.
    Show,
    ShowHideAvatar,
    Panel,
    Open(Tab),
    Quit,
}

#[derive(Clone, Copy)]
enum Tail {
    Left(f32),
    Right(f32),
    Top(f32),
    Bottom(f32),
}

/// Notices a click outside Sali. Dragging something, such as a file for the panel, is no click.
#[derive(Default)]
struct Outside {
    /// Where the mouse button went down, and whether that was outside.
    press: Option<((i32, i32), bool)>,
}

impl Outside {
    fn clicked(&mut self, at: (i32, i32), down: bool, pressed: bool, ours: bool) -> bool {
        if self.press.is_none() && (down || pressed) {
            self.press = Some((at, !ours));
        }
        if down {
            return false;
        }
        let near = |from: (i32, i32)| (at.0 - from.0).abs().max((at.1 - from.1).abs()) <= 8;
        let press = self.press.take();
        press.is_some_and(|(from, outside)| outside && near(from))
    }
}

pub struct App {
    /// Does Sali start with Windows? Looked up when the panel opens.
    starts: Option<bool>,
    tools: Tools,
    mode: AvatarMode,
    avatar: avatar::Avatar,
    characters: characters::Cards,
    /// The size that her window was last asked to have.
    girl_window: Vec2,
    liquid: liquid::Liquid,
    glass: glass::Glass,
    device: device::Device,
    boost: boost::Boost,
    tidy: tidy::Tidy,
    ears: ears::Ears,
    /// The name of the microphone, for the settings.
    microphone: Option<String>,
    toolbox: toolbox::Toolbox,
    connection: Connection,
    drops: Drops,
    chat: chat::Chat,
    people: people::People,
    /// The reason when the saved notes can't be opened. They are left as they are.
    notes: Result<Notes, String>,
    draft: notes::Draft,
    notices: notice::Notices,
    watch: notice::Watch,
    talk: talk::Card,
    /// The girl moves her mouth until then, because she tells you some news.
    tells_until: f64,
    update: update::Update,
    /// Unread LAN messages that Sali has already pointed out.
    unread: usize,
    commands: Receiver<Command>,
    tray: TrayIcon,
    tab: Tab,
    panel: bool,
    panel_new: bool,
    /// Whether the update stands first in the settings. Chosen when they open, so that it doesn't
    /// jump while you look at it.
    update_first: Option<bool>,
    /// Watches for clicks outside while the panel is open.
    outside: Option<Outside>,
    /// When such a click last closed the panel.
    left_at: Option<Instant>,
    panel_at: Option<Pos2>,
    shown: bool,
    placed: bool,
    last_focused: bool,
    /// Re-strips Win32/DWM border outlines for a few frames after resize, focus or passthrough edits.
    clean_frames: u8,
    quitting: bool,
}

/// The app's icon as RGBA pixels.
fn icon(size: u32) -> (Vec<u8>, u32, u32) {
    let icon = image::load_from_memory(include_bytes!("../../assets/pill.png"))
        .expect("the built-in icon is a valid PNG")
        .resize_exact(size, size, image::imageops::FilterType::Lanczos3);
    (icon.into_rgba8().into_raw(), size, size)
}

pub fn options() -> eframe::NativeOptions {
    let (rgba, width, height) = icon(64);
    let icon = egui::IconData {
        rgba,
        width,
        height,
    };
    let size = match initial_avatar_mode() {
        AvatarMode::Liquid => liquid::SIZE,
        AvatarMode::Girl(_) => avatar::SIZE * initial_girl_size(),
    };
    eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: ViewportBuilder::default()
            .with_title("Sali")
            .with_icon(icon)
            .with_inner_size(size)
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top(),
        ..Default::default()
    }
}

fn tray(ctx: &Context) -> anyhow::Result<(TrayIcon, Receiver<Command>)> {
    let menu = Menu::new();
    for (id, text) in [
        ("girl", "Show or hide avatar"),
        ("panel", "Open or close panel"),
        ("", ""),
        ("monitor", "Monitor"),
        ("tools", "Tools"),
        ("claude", "Claude"),
        ("people", "People"),
        ("notes", "Notes"),
        ("", ""),
        ("settings", "Settings"),
        ("quit", "Quit"),
    ] {
        if id.is_empty() {
            menu.append(&PredefinedMenuItem::separator())?;
        } else {
            menu.append(&MenuItem::with_id(id, text, true, None))?;
        }
    }
    let (tx, commands) = channel();
    let (menu_tx, menu_ctx) = (tx.clone(), ctx.clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let id = event.id.0.as_str();
        let command = match id {
            "girl" => Command::ShowHideAvatar,
            "panel" => Command::Panel,
            "monitor" => Command::Open(Tab::Monitor),
            "tools" => Command::Open(Tab::Tools),
            "claude" => Command::Open(Tab::Claude),
            "people" => Command::Open(Tab::People),
            "notes" => Command::Open(Tab::Notes),
            "settings" => Command::Open(Tab::Settings),
            _ => Command::Quit,
        };
        let _ = menu_tx.send(command);
        menu_ctx.request_repaint();
    })));
    let (again_tx, again_ctx) = (tx.clone(), ctx.clone());
    windows::when_started_again(move || {
        let _ = again_tx.send(Command::Show);
        again_ctx.request_repaint();
    });
    let click_ctx = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = tx.send(Command::Panel);
            click_ctx.request_repaint();
        }
    }));
    let (rgba, width, height) = icon(32);
    let tray = TrayIconBuilder::new()
        .with_tooltip("Sali")
        .with_icon(tray_icon::Icon::from_rgba(rgba, width, height)?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?;
    Ok((tray, commands))
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> anyhow::Result<Self> {
        let ctx = &cc.egui_ctx;
        theme::install(ctx);
        let gl = cc
            .gl
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("OpenGL is not available"))?;
        let person = person::Person::new(gl).map_err(anyhow::Error::msg)?;
        let liquid_shader = liquid::LiquidShader::new(gl).map_err(anyhow::Error::msg)?;
        let glass = glass::Glass::new(gl).map_err(anyhow::Error::msg)?;
        let (tray, commands) = tray(ctx)?;
        let wake = ctx.clone();
        let tools = Tools {
            monitor: Monitor::start(),
            approvals: Approvals::default(),
            act: Arc::new(Mutex::new(Some(Action::Greet))),
            jobs: Default::default(),
            wake: Arc::new(move || wake.request_repaint()),
        };
        let bridge = bridge::start(tools.clone())?;
        let helper = std::env::current_exe()?;
        let people = people::People::new(ctx);
        let panel = people.is_new();
        let chat = chat::Chat::new(ctx, bridge, helper, tools.approvals.clone());
        let mut avatar = avatar::Avatar::new(person);
        avatar.zoom = initial_girl_size();
        let mut app = Self {
            girl_window: avatar.size(),
            tools,
            mode: initial_avatar_mode(),
            avatar,
            characters: Default::default(),
            liquid: liquid::Liquid::new(liquid_shader),
            glass,
            device: Default::default(),
            boost: Default::default(),
            tidy: Default::default(),
            ears: Default::default(),
            microphone: None,
            toolbox: toolbox::Toolbox::new(
                saved_file("week.dat").map(Week::open).unwrap_or_default(),
            ),
            connection: Connection::watch(),
            drops: Default::default(),
            chat,
            people,
            notes: saved_file("notes.dat")
                .and_then(Notes::open)
                .map_err(|e| format!("{e:#}")),
            draft: Default::default(),
            notices: Default::default(),
            watch: Default::default(),
            tells_until: 0.0,
            talk: Default::default(),
            update: Default::default(),
            unread: 0,
            commands,
            tray,
            tab: Tab::Monitor,
            panel,
            panel_new: panel,
            update_first: None,
            outside: None,
            left_at: None,
            panel_at: None,
            shown: true,
            placed: false,
            last_focused: false,
            clean_frames: 4,
            quitting: false,
            starts: None,
        };
        app.introduce();
        app.join_startup();
        Ok(app)
    }

    /// An installed Sali starts with Windows, unless you have said no to it before.
    fn join_startup(&mut self) {
        let Ok(notes) = &mut self.notes else { return };
        let mut alerts = notes.alerts();
        if !alerts.startup && care::is_installed() {
            alerts.startup = care::start_with_windows(true).is_ok();
            notes.set_alerts(alerts);
        }
    }

    /// Does what Claude asked for with your notes.
    fn do_jobs(&mut self, time: f64) {
        let jobs = std::mem::take(&mut *self.tools.jobs.lock().unwrap());
        for (job, reply) in jobs {
            let now = clock::now();
            if let Job::Focus(minutes) = job {
                self.toolbox.focus.start(minutes, time);
                let _ = reply.send(Ok(format!("The focus timer runs for {minutes} minutes.")));
                continue;
            }
            let result = match (&mut self.notes, job) {
                (Err(_), _) => Err("The user's notes can't be opened.".into()),
                (Ok(notes), Job::AddNote(text, reminder)) => {
                    notes.put(None, &text, reminder);
                    match (&notes.problem, reminder) {
                        (Some(problem), _) => Err(problem.clone()),
                        (None, Some(r)) => Ok(format!("Saved. Sali reminds {}.", clock::label(r.next, now))),
                        (None, None) => Ok("Saved.".into()),
                    }
                }
                (Ok(notes), Job::ListNotes) => {
                    let open = notes.sorted().into_iter().filter(|n| !n.done).take(50);
                    let lines: Vec<_> = open
                        .map(|n| match n.reminder {
                            Some(r) => format!("{}: {}", clock::label(r.next, now), n.text),
                            None => n.text.clone(),
                        })
                        .collect();
                    Ok(if lines.is_empty() { "No notes.".into() } else { lines.join("\n") })
                }
                (_, Job::Focus(_)) => continue,
            };
            let _ = reply.send(result);
        }
    }

    fn greet(&mut self, now: f64) {
        if self.shown {
            self.avatar.play(Action::Greet, now);
            self.liquid.play(Action::Greet, now);
        }
    }

    fn alerts(&self) -> crate::notes::Alerts {
        match &self.notes {
            Ok(notes) => notes.alerts(),
            Err(_) => Default::default(),
        }
    }

    /// Shows reminders and news below the pill, or as a speech bubble of the girl. While neither is
    /// there, they come in the corner of the screen.
    fn notify(&mut self, ctx: &Context, win: Option<Rect>, now: f64) {
        // Reminders must come even while nothing else makes the app draw.
        ctx.request_repaint_after(Duration::from_secs(5));
        let alerts = self.alerts();
        let found = self.watch.check(&self.tools.monitor.snapshot(), now);
        if alerts.warnings {
            found.into_iter().for_each(|news| self.notices.push(news));
        }
        if let Some(news) = self.boost.news() {
            self.notices.push(news);
        }
        self.look_after(ctx, now, alerts.warnings);
        if !windows::can_interrupt() {
            self.notices.hold();
            return;
        }
        let minute = clock::now();
        let due = self.notes.as_ref().map_or(vec![], |n| n.due(minute));
        if self.toolbox.focus.working() && due.is_empty() {
            self.notices.hold();
            return;
        }
        let area = screen(ctx, win.map_or(Pos2::ZERO, |w| w.center()));
        let docked = self.beside_her();
        let talks = self.shown && !self.panel && (self.ears.asking || self.chat.talk().is_some());
        let waits = talks || (self.shown && docked && self.mode == AvatarMode::Liquid);
        if waits && due.is_empty() {
            // Their place is taken. News waits until it is free.
            self.notices.hold();
            return;
        }
        let speaker = win.filter(|_| self.shown && !docked && !talks).map(|w| self.speaker(w));
        let out = self.notices.show(ctx, &self.glass, area, speaker, &due, minute);
        if !self.notices.is_showing() && self.update.has_card() {
            let size = vec2(notice::WIDTH, self.update.height);
            let (at, tail) = place(speaker, size, area);
            self.avatar.keep_still(now);
            if self.update.card(ctx, &self.glass, at, tail) {
                self.clean_frames = self.clean_frames.max(4);
            }
        }
        if out.reshaped {
            self.clean_frames = self.clean_frames.max(4);
        }
        if self.notices.is_showing() {
            self.avatar.keep_still(now);
        }
        if out.appeared {
            self.greet(now);
            self.tells_until = now + 2.6;
            if alerts.sound {
                windows::chime();
            }
        }
        match (out.pressed, &mut self.notes) {
            (Some(notice::Pressed::Done(id)), Ok(notes)) => notes.done(id, minute),
            (Some(notice::Pressed::Snooze(id)), Ok(notes)) => notes.snooze(id, minute),
            (Some(notice::Pressed::Open(target)), _) => match target {
                notice::Target::Memory => {
                    self.boost.start(ctx, self.tools.monitor.snapshot().biggest(), true);
                }
                notice::Target::Battery => {}
                notice::Target::Monitor | notice::Target::Processor => self.open(Tab::Monitor),
                notice::Target::Tool(tool) => {
                    self.toolbox.go_to(Some(tool));
                    self.open(Tab::Tools);
                }
                notice::Target::Chat(to) => {
                    self.people.go_to(to);
                    self.open(Tab::People);
                }
            },
            _ => {}
        }
    }

    /// The focus timer, the connection and the weekly report.
    fn look_after(&mut self, ctx: &Context, now: f64, warnings: bool) {
        let tool = |tool, title: &str, text: &str| notice::News {
            title: title.into(),
            text: text.into(),
            target: notice::Target::Tool(tool),
        };
        if let Some((title, text, minutes)) = self.toolbox.focus.check(now) {
            self.toolbox.week.focused(minutes);
            self.notices.push(tool(Tool::Focus, &title, &text));
        }
        let change = self.drops.check(self.connection.is_on(), now);
        if change == Some(true) {
            self.toolbox.week.went_offline();
        }
        if let (Some(lost), true) = (change, warnings) {
            let (title, text) = if lost {
                ("The internet is gone", "Check the Wi-Fi or the cable. I'll tell you when it is back.")
            } else {
                ("The internet is back", "Everything can connect again.")
            };
            self.notices.push(tool(Tool::Speed, title, text));
        }
        if let Ok(notes) = &mut self.notes
            && notes.alerts().tidy
        {
            let mut alerts = notes.alerts();
            let gone = self.tidy.look(ctx, &self.tools.monitor.snapshot(), now, &mut alerts.tidied);
            notes.set_alerts(alerts);
            if gone > 0 {
                self.toolbox.week.cleaned(gone);
            }
        }
        let freed = self.toolbox.clean.take_freed();
        if freed > 0 {
            self.toolbox.week.cleaned(freed);
            self.avatar.play(Action::Dance, now);
            self.liquid.play(Action::Dance, now);
        }
        self.toolbox.week.look(&self.tools.monitor.snapshot(), now);
        if self.toolbox.week.is_due() {
            let text = "See how your PC did in the last 7 days.";
            self.notices.push(tool(Tool::Week, "Your weekly report is ready", text));
        }
    }

    /// Where a pop-up comes from, for the companion in the window `win`.
    fn speaker(&self, win: Rect) -> Speaker {
        match self.mode {
            AvatarMode::Liquid => {
                Speaker::Pill(Rect::from_center_size(win.center(), self.liquid.pill_size()))
            }
            AvatarMode::Girl(_) => Speaker::Mouth {
                at: win.center_bottom() - vec2(0.0, self.avatar.mouth_above_feet()),
                head: self.avatar.head(),
            },
        }
    }

    /// The same, if the panel isn't open.
    fn free_speaker(&self, win: Option<Rect>) -> Option<Speaker> {
        win.filter(|_| self.shown && !self.panel).map(|w| self.speaker(w))
    }

    fn press_microphone(&mut self, ctx: &Context) {
        if !self.chat.press_microphone(ctx) {
            // The Claude tab says what is missing.
            self.open(Tab::Claude);
        }
    }

    /// Shows a talk below the pill, or as a speech bubble of the girl.
    fn show_talk(&mut self, ctx: &Context, win: Option<Rect>) {
        if let (Some(speaker), true) = (self.free_speaker(win), self.ears.asking) {
            let area = screen(ctx, speaker.center());
            let (at, tail) = speaker.place(vec2(notice::WIDTH, self.ears.height), area);
            self.avatar.keep_still(ctx.input(|i| i.time));
            if self.ears.card(ctx, &self.glass, at, tail) {
                self.clean_frames = self.clean_frames.max(4);
            }
            return;
        }
        let (Some(speaker), Some(talk)) = (self.free_speaker(win), self.chat.talk()) else {
            return;
        };
        let area = screen(ctx, speaker.center());
        self.avatar.keep_still(ctx.input(|i| i.time));
        let (pressed, reshaped) = self.talk.show(ctx, &self.glass, area, speaker, &talk, self.chat.can_listen(), self.chat.level());
        if reshaped {
            self.clean_frames = self.clean_frames.max(4);
        }
        match pressed {
            Some(talk::Pressed::Close) => self.chat.dismiss_talk(),
            Some(talk::Pressed::Microphone) => self.press_microphone(ctx),
            Some(talk::Pressed::OpenChat) => self.open(Tab::Claude),
            None => {}
        }
    }

    /// New LAN messages make Sali wave (or ripple the Liquid Pill) and display an unread badge.
    fn point_out_messages(&mut self, ui: &Ui, now: f64) {
        let unread = self.people.unread();
        if unread > self.unread {
            self.greet(now);
            if self.alerts().messages
                && let Some((to, title, text)) = self.people.newest_unread()
            {
                let target = notice::Target::Chat(to);
                self.notices.push(notice::News {
                    title,
                    text,
                    target,
                });
            }
        }
        self.notices.forget_chats(|to| self.people.is_read(to));
        if unread != self.unread {
            let text = match unread {
                0 => "Sali".to_string(),
                1 => "Sali: 1 new message".into(),
                n => format!("Sali: {n} new messages"),
            };
            let _ = self.tray.set_tooltip(Some(text));
            self.unread = unread;
        }
        if unread > 0 && self.shown {
            let c = theme::colors(ui);
            let badge_pos = match self.mode {
                AvatarMode::Liquid => {
                    let pill = self.liquid.pill_size();
                    ui.max_rect().center() + vec2(4.0 - pill.x * 0.5, 2.0 - pill.y * 0.5)
                }
                AvatarMode::Girl(_) => {
                    ui.max_rect().center_bottom() - vec2(-52.0 * self.avatar.zoom, self.avatar.body().y - 8.0)
                }
            };
            let count = unread.min(99).to_string();
            let font = egui::FontId::new(12.0, theme::bold());
            ui.painter()
                .circle(badge_pos, 11.5, c.accent, Stroke::new(1.8, c.paper));
            ui.painter().text(
                badge_pos,
                egui::Align2::CENTER_CENTER,
                count,
                font,
                c.accent_ink,
            );
        }
    }

    /// The girl has no microphone to draw on, so a small one beside her says that she waits for
    /// her name.
    fn show_waiting(&self, ui: &Ui) {
        if self.mode.character().is_none() || !self.shown || !self.chat.waits_for_name() {
            return;
        }
        let at = ui.max_rect().center_bottom() - vec2(58.0 * self.avatar.zoom, self.avatar.body().y - 26.0);
        let font = theme::icon_font(14.0);
        for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let edge = egui::Color32::from_black_alpha(150);
            ui.painter().text(at + vec2(x, y), egui::Align2::CENTER_CENTER, icons::MIC, font.clone(), edge);
        }
        ui.painter().text(at, egui::Align2::CENTER_CENTER, icons::MIC, font, egui::Color32::WHITE);
    }

    fn open(&mut self, tab: Tab) {
        self.tab = tab;
        self.panel = true;
        self.microphone = None;
        self.starts = None;
    }

    fn girl_size(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.label(theme::strong("Her size"));
        ui.horizontal(|ui| {
            // As tall as the buttons, so that everything stands in one line.
            ui.spacing_mut().interact_size.y = 30.0;
            let before = self.avatar.zoom;
            let slider = egui::Slider::new(&mut self.avatar.zoom, avatar::SIZES)
                .step_by(0.05)
                .custom_formatter(|n, _| format!("{:.0}%", n * 100.0))
                .custom_parser(|t| Some(t.trim().trim_end_matches('%').parse::<f64>().ok()? / 100.0));
            let slider = ui.add(slider);
            let normal = before != 1.0 && ui.button("Normal size").clicked();
            if normal {
                self.avatar.zoom = 1.0;
            }
            if self.avatar.zoom != before {
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            }
            if (normal || slider.drag_stopped() || (slider.changed() && !slider.dragged()))
                && let Some(file) = girl_size_file()
            {
                let _ = write_girl_size(&file, self.avatar.zoom);
            }
        });
    }

    /// Tells everyone who is on the screen now.
    fn introduce(&mut self) {
        self.avatar.character = self.mode.character().unwrap_or_default();
        self.talk.name = self.mode.name();
        self.chat.set_name(self.mode.name());
    }

    fn set_avatar_mode(&mut self, ctx: &Context, mode: AvatarMode) {
        if self.mode == mode && self.placed {
            return;
        }
        let changes_places = self.mode.character().is_some() && mode.character().is_some();
        self.mode = mode;
        self.shown = true;
        if let Some(file) = avatar_file() {
            let _ = write_avatar_mode(&file, mode);
        }
        self.introduce();
        if changes_places && self.placed {
            // The other girl stands where the first one stood, and says hello.
            self.avatar.play(Action::Greet, ctx.input(|i| i.time));
            ctx.request_repaint_of(ViewportId::ROOT);
            return;
        }
        self.liquid.reset_dock();
        let size = match mode {
            AvatarMode::Liquid => liquid::SIZE,
            AvatarMode::Girl(_) => {
                self.girl_window = self.avatar.size();
                self.girl_window
            }
        };
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::InnerSize(size));
        self.placed = false;
        self.clean_frames = 5;
        ctx.request_repaint();
    }

    fn run(&mut self, ctx: &Context, command: Command) {
        match command {
            Command::ShowHideAvatar => {
                self.shown = !self.shown;
                self.clean_frames = 3;
            }
            // Pressing the tray icon is a click outside too, and may just have closed the panel.
            Command::Panel => {
                let closed = self.left_at.take();
                let just_now = closed.is_some_and(|t| t.elapsed() < Duration::from_millis(400));
                self.panel = !self.panel && !just_now;
            }
            Command::Open(tab) => self.open(tab),
            Command::Show => {
                if !self.shown {
                    self.shown = true;
                    self.clean_frames = 3;
                }
                self.open(self.tab);
            }
            Command::Quit => {
                self.toolbox.week.save();
                self.quitting = true;
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
        }
    }

    fn place_avatar(&mut self, ctx: &Context, win: Rect) {
        let scr = screen(ctx, win.center());
        match self.mode {
            AvatarMode::Liquid => {
                let home = liquid::Liquid::top_center_home(scr);
                if !self.placed {
                    self.placed = true;
                    self.clean_frames = 4;
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(home));
                } else if !self.liquid.is_dragging() && !self.liquid.is_detached() {
                    if win.min.distance(home) > 1.5 {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(home));
                    }
                }
            }
            AvatarMode::Girl(_) => {
                let (size, edge) = (self.avatar.size(), self.avatar.edge());
                if !self.placed {
                    let home = pos2(
                        scr.right() - size.x + edge - 17.0,
                        scr.bottom() - size.y,
                    );
                    self.placed = true;
                    self.clean_frames = 4;
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(home));
                } else if !self.avatar.in_air() {
                    // She grows and shrinks around her feet, which stay where they are.
                    let feet = win.center_bottom();
                    let settled = avatar_on_floor(feet - vec2(size.x * 0.5, size.y), size, edge, scr);
                    if self.girl_window != size {
                        self.girl_window = size;
                        self.clean_frames = 4;
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(settled));
                    } else if win.min.distance(settled) > 1.5 {
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(settled));
                    }
                }
            }
        }
    }

    /// Hides the panel when you click anything that isn't Sali.
    fn close_from_outside(&mut self) {
        // It waits for an answer, or for your name.
        let needed = self.tools.approvals.pending().is_some() || self.people.is_new();
        if !self.panel || needed {
            self.outside = None;
            return;
        }
        let pressed = windows::primary_mouse_pressed();
        let Some(at) = windows::cursor() else { return };
        let Some(outside) = &mut self.outside else {
            // The click that opened the panel doesn't count.
            self.outside = Some(Outside::default());
            return;
        };
        let down = windows::primary_mouse_down();
        if outside.clicked(at, down, pressed, windows::is_ours(at.0, at.1)) {
            self.panel = false;
            self.left_at = Some(Instant::now());
        }
    }

    fn beside_her(&self) -> bool {
        self.panel && self.panel_at.is_none()
    }

    fn panel(&mut self, ctx: &Context, anchor: Rect) {
        let scr = screen(ctx, anchor.center());
        let (home, tail_shape) = match self.mode {
            AvatarMode::Liquid => below_or_above(anchor, PANEL, scr),
            AvatarMode::Girl(_) => {
                let pos = beside(anchor, scr);
                let on_right = anchor.center().x > pos.x;
                let mouth = anchor.bottom() - self.avatar.mouth_above_feet() - pos.y;
                let tail = if on_right {
                    Tail::Right(mouth)
                } else {
                    Tail::Left(mouth)
                };
                (pos, tail)
            }
        };
        let at = self.panel_at.unwrap_or(home);
        let tail = (self.shown && self.panel_at.is_none()).then_some(tail_shape);

        let mut builder = ViewportBuilder::default()
            .with_title("Sali panel")
            .with_inner_size(PANEL)
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top();
        if self.panel_at.is_none() || self.panel_new {
            builder = builder.with_position(on_screen(at, screen(ctx, at + PANEL / 2.0)));
        }
        let mut clean = false;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("panel"), builder, |ui, _| {
            drag_panel(ui, &mut self.panel_at, home, self.shown);
            self.glass.paint(ui, TAIL, tail.map(|t| t.ends(ui.max_rect())), self.worry());
            // Keeps the colour moving slowly while the panel is open.
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            let frame = Frame::new().inner_margin(Margin::symmetric(TAIL as i8 + 15, TAIL as i8 + 8));
            CentralPanel::default()
                .frame(frame)
                .show(ui, |ui| self.panel_content(ui));
            if std::mem::take(&mut self.panel_new) {
                clean = true;
            }
            let close = ui.input(|i| i.key_pressed(Key::Escape) || i.viewport().close_requested());
            if close {
                self.panel = false;
            }
        });
        if clean {
            self.clean_frames = 3;
        }
    }

    fn panel_content(&mut self, ui: &mut Ui) {
        let new = self.people.is_new();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let places = [
                (Tab::Monitor, icons::MONITOR, "Monitor"),
                (Tab::Tools, icons::TOOLS, "Tools"),
                (Tab::Claude, icons::ROBOT, "Claude"),
                (Tab::People, icons::PEOPLE, "People"),
                (Tab::Notes, icons::NOTE, "Notes"),
                (Tab::Settings, icons::GEAR, "Settings"),
            ];
            for (tab, picture, name) in places.into_iter().filter(|_| !new) {
                let count = match tab {
                    Tab::People => self.unread,
                    Tab::Settings => self.update.waiting() as usize,
                    _ => 0,
                };
                if theme::place(ui, picture, name, self.tab == tab, count).clicked() {
                    if tab == Tab::Tools {
                        self.toolbox.go_to(None);
                    }
                    self.tab = tab;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(ui, icons::CLOSE, "Close panel").clicked() {
                    self.panel = false;
                }
            });
        });

        ui.add_space(8.0);
        if let Some(request) = self.tools.approvals.pending() {
            self.question(ui, &request);
        }
        if new {
            return self.people.welcome(ui);
        }
        if self.tab != Tab::Settings {
            self.update_first = None;
            self.update.banner(ui);
        }
        match self.tab {
            Tab::Claude => {
                self.ears.ask(ui);
                self.chat.show(ui)
            }
            Tab::People => self.people.show(ui),
            Tab::Settings => {
                let list = ScrollArea::vertical().id_salt("settings");
                list.auto_shrink(false).show(ui, |ui| self.settings(ui));
            }
            Tab::Notes => match &mut self.notes {
                Ok(notes) => self.draft.show(ui, notes),
                Err(e) => {
                    theme::says(ui, "I can't open your saved notes.");
                    ui.label(e.as_str());
                    ui.label(theme::muted(
                        "They are encrypted for the Windows account that made them. Nothing was changed.",
                    ));
                }
            },
            Tab::Tools => {
                let mut alerts = self.alerts();
                self.toolbox.show(ui, &self.tools, &mut alerts.clipboard);
                if let Ok(notes) = &mut self.notes {
                    notes.set_alerts(alerts);
                }
            }
            Tab::Monitor => {
                ScrollArea::vertical()
                    .id_salt("tab")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        self.device.show(ui, &self.tools.monitor.snapshot(), &self.boost)
                    });
            }
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        theme::says(ui, "Make it yours.");
        let update_first = *self.update_first.get_or_insert(self.update.waiting());
        if update_first {
            self.update.settings(ui);
            ui.add_space(4.0);
        }
        self.people.settings(ui);
        theme::card(ui, |ui| {
            theme::heading(ui, icons::SMILE, "Companion");
            let starts = self.starts.get_or_insert_with(care::starts_with_windows);
            if ui.checkbox(starts, "Start with Windows").changed() {
                let _ = care::start_with_windows(*starts);
                self.starts = None;
            }
            ui.label(theme::quiet(
                "Nova floats at the top of the screen. The others stand at the bottom.",
            ));
            if let Some(mode) = self.characters.show(ui, self.mode) {
                self.set_avatar_mode(&ui.ctx().clone(), mode);
            }
            if self.mode.character().is_some() {
                self.girl_size(ui);
            }
        });
        ui.add_space(4.0);
        theme::card(ui, |ui| {
            theme::heading(ui, icons::COLOR, "Theme");
            let now = ui.ctx().options(|o| o.theme_preference);
            if let Some(choice) = theme::icon_choices(ui, now, &theme::CHOICES, &theme::CHOICE_ICONS) {
                theme::choose(ui.ctx(), choice);
                self.clean_frames = 3;
            }
        });
        ui.add_space(4.0);
        if let Ok(notes) = &mut self.notes {
            let mut alerts = notes.alerts();
            self.tidy.show(ui, &mut alerts.tidy);
            notes.set_alerts(alerts);
            ui.add_space(4.0);
            theme::card(ui, |ui| {
                theme::heading(ui, icons::BELL, "Notifications");
                let mut alerts = notes.alerts();
                ui.checkbox(&mut alerts.messages, "New messages from people");
                ui.checkbox(&mut alerts.warnings, "Full memory or disk, low battery, busy processor, lost internet");
                ui.checkbox(&mut alerts.sound, "Play a sound");
                ui.label(theme::muted(
                    "Reminders always show. They wait while the screen is locked or filled by a game or presentation.",
                ));
                notes.set_alerts(alerts);
            });
            ui.add_space(4.0);
            theme::card(ui, |ui| {
                theme::heading(ui, icons::SPEAKER, "Voice");
                let mut alerts = notes.alerts();
                ui.checkbox(&mut alerts.aloud, "Read every answer aloud");
                if self.chat.can_listen() {
                    ui.checkbox(&mut alerts.keep_listening, "Keep listening after an answer");
                    ui.checkbox(&mut alerts.wake_word, format!("Come when I say \"Hey {}\"", self.mode.name()));
                    if alerts.wake_word {
                        ui.label(theme::muted(if crate::whisper::can_wait() {
                            "The microphone then stays on while you see Sali. Nothing is saved or sent to others, but it uses some power and memory."
                        } else {
                            "For this, choose English or Both below and get the download."
                        }));
                    }
                }
                ui.label(theme::muted(if self.chat.can_listen() {
                    "Sali always answers aloud when you ask by voice. Press the microphone on the pill or in the Claude tab to speak."
                } else {
                    "Connect a microphone to talk to Sali. Its button then appears on the pill and in the Claude tab."
                }));
                if self.chat.can_listen() {
                    let name = self.microphone.get_or_insert_with(|| {
                        crate::microphone::find().map(|m| m.name).unwrap_or_default()
                    });
                    let text = theme::muted(format!("I listen through: {name}"));
                    theme::icon_line(ui, icons::MIC, theme::colors(ui).accent, text);
                } else {
                    self.microphone = None;
                }
                let before = (alerts.natural, alerts.speaker);
                ui.label(strong("My voice"));
                let kinds = [(true, "Natural"), (false, "Windows")];
                if let Some(natural) = theme::choices(ui, alerts.natural, &kinds) {
                    alerts.natural = natural;
                }
                if alerts.natural {
                    let voices = [(0, "1"), (1, "2"), (2, "3"), (3, "4"), (4, "5")];
                    if let Some(speaker) = theme::choices(ui, alerts.speaker, &voices) {
                        alerts.speaker = speaker;
                    }
                }
                let there = !alerts.natural || crate::whisper::voice_folder().is_some();
                let voice = if alerts.natural { Voice::Natural(alerts.speaker) } else { Voice::Windows };
                self.chat.set_voice(voice);
                if there
                    && (theme::subtle_button(ui, icons::SPEAKER, "Hear it").clicked()
                        || before != (alerts.natural, alerts.speaker))
                {
                    self.chat.try_voice();
                }
                ui.label(theme::muted("The natural voice speaks English. Sinhala answers are shown, not spoken."));
                ui.add_space(4.0);
                self.ears.show(ui, &mut alerts.speech);
                notes.set_alerts(alerts);
            });
        }
        ui.add_space(4.0);
        if !update_first {
            self.update.settings(ui);
        }
    }

    /// How hard the PC is working, which also warms the colours.
    fn worry(&self) -> f32 {
        match self.tools.monitor.load() {
            Load::Calm => 0.0,
            Load::Busy => 0.5,
            Load::Strained => 1.0,
        }
    }

    fn question(&self, ui: &mut Ui, request: &crate::tools::Request) {
        let c = theme::colors(ui);
        theme::urgent(ui, |ui| {
            ui.label(strong(&request.title).size(15.5).color(c.accent));
            ui.add_space(2.0);
            ui.label(&request.detail);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::filled(ui, icons::CHECK, "Allow", true).clicked() {
                    self.tools.approvals.answer(request.id, true);
                }
                if theme::subtle_button(ui, icons::CLOSE, "Deny").clicked() {
                    self.tools.approvals.answer(request.id, false);
                }
            });
        });
        ui.add_space(8.0);
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        while let Ok(command) = self.commands.try_recv() {
            self.run(ctx, command);
        }
        let alerts = self.alerts();
        self.chat.aloud = alerts.aloud;
        self.chat.keep_listening = alerts.keep_listening;
        self.chat.speech = alerts.speech;
        self.chat.wake_word = alerts.wake_word && (self.shown || self.panel) && !self.people.is_recording();
        self.chat.set_voice(if alerts.natural { Voice::Natural(alerts.speaker) } else { Voice::Windows });
        self.chat.ears_ready = self.ears.are_ready(alerts.speech, alerts.natural);
        if std::mem::take(&mut self.chat.needs_ears) {
            self.ears.asking = true;
        }
        // The microphone is only on while you can see that it is.
        if self.panel || !self.shown {
            self.chat.end_talk();
        }
        if (!self.panel || self.tab != Tab::Claude) && self.chat.talk().is_none() {
            self.chat.stop_listening();
        }
        self.chat.poll(ctx, ctx.input(|i| i.time));
        if std::mem::take(&mut self.chat.woke) {
            if self.chat.talk().is_some() {
                // The panel gives way, so you see that she listens.
                (self.panel, self.shown) = (false, true);
                let now = ctx.input(|i| i.time);
                self.avatar.play(Action::Greet, now);
                self.liquid.wake(now);
            } else {
                // The Claude tab says what is missing.
                self.open(Tab::Claude);
            }
        }
        self.do_jobs(ctx.input(|i| i.time));
        self.people.microphone = self.chat.can_listen();
        self.toolbox.history.set(alerts.clipboard);
        if !self.panel || self.tab != Tab::People {
            self.people.stop_recording();
        }
        match self.update.poll(ctx) {
            update::Happened::Nothing => {}
            update::Happened::Found => {
                self.greet(ctx.input(|i| i.time));
                if self.alerts().sound && windows::can_interrupt() {
                    windows::chime();
                }
            }
            update::Happened::Quit => self.run(ctx, Command::Quit),
        }
        if self.tools.approvals.pending().is_some() && !self.panel {
            self.open(Tab::Claude);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            (self.shown, self.panel) = (false, false);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let (win_rect, now, pressed, focused) = ctx.input(|i| {
            (
                i.viewport().outer_rect,
                i.time,
                i.pointer.any_down() && (windows::primary_mouse_down() || i.any_touches()),
                i.focused,
            )
        });
        if focused != self.last_focused {
            self.last_focused = focused;
            self.clean_frames = self.clean_frames.max(2);
        }

        if let Some(action) = self.tools.act.lock().unwrap().take() {
            self.avatar.play(action, now);
            self.liquid.play(action, now);
        }
        self.liquid.microphone = self.chat.can_listen() || self.chat.listening();
        self.liquid.waits = self.chat.waits_for_name();
        self.liquid.level = self.chat.level();
        let talking = self.chat.talking(now);
        let mood = acting::Mood {
            resting: !self.beside_her(),
            thinking: self.chat.thinking() && !talking,
            asking: self.tools.approvals.pending().is_some(),
            talking: talking || now < self.tells_until,
            listening: self.chat.listening(),
            worry: self.worry(),
            sleepy: clock::is_late(clock::now()),
            ..Default::default()
        };

        let mut style_dirty = false;
        if !self.shown {
            style_dirty |= match self.mode {
                AvatarMode::Liquid => self.liquid.hide(&ctx),
                AvatarMode::Girl(_) => self.avatar.hide(&ctx),
            };
            if self.panel {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        } else {
            let (clicked, pt_changed) = match self.mode {
                AvatarMode::Liquid => self.liquid.show(ui, mood, self.panel),
                AvatarMode::Girl(_) => {
                    let (clicked, changed) = self.avatar.show(ui, mood);
                    (clicked.then_some(liquid::Hit::Body), changed)
                }
            };
            style_dirty |= pt_changed;
            if clicked == Some(liquid::Hit::Microphone) {
                self.panel = false;
                self.chat.end_talk_in_panel();
                self.press_microphone(&ctx);
            } else if clicked.is_some() {
                self.panel = !self.panel;
                self.starts = None;
                if self.unread > 0 {
                    self.tab = Tab::People;
                }
            }
        }
        if style_dirty {
            self.clean_frames = self.clean_frames.max(3);
        }

        if let (Some(win), false) = (win_rect, pressed) {
            self.place_avatar(&ctx, win);
        }

        self.close_from_outside();
        if let (true, Some(win)) = (self.panel, win_rect) {
            let anchor = match self.mode {
                AvatarMode::Liquid => Rect::from_center_size(win.center(), self.liquid.pill_size()),
                AvatarMode::Girl(_) => {
                    Rect::from_center_size(win.center(), vec2(self.avatar.body().x, win.height()))
                }
            };
            self.panel(&ctx, anchor);
        } else {
            self.panel_new = true;
            self.update_first = None;
        }
        self.point_out_messages(ui, now);
        self.show_waiting(ui);
        self.show_talk(&ctx, win_rect);
        self.notify(&ctx, win_rect, now);

        if self.clean_frames > 0 {
            windows::remove_outlines();
            self.clean_frames -= 1;
            if self.clean_frames > 0 {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
    }
}

fn drag_panel(ui: &mut Ui, at: &mut Option<Pos2>, home: Pos2, shown: bool) {
    let id = ui.scope_id().with("move");
    let response = ui.interact(ui.max_rect(), id, Sense::click_and_drag());
    let (window, pressed) = ui.input(|i| (i.viewport().outer_rect, i.pointer.any_down()));
    if response.drag_started_by(PointerButton::Primary) {
        *at = Some(window.map_or(home, |w| w.min));
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    } else if let (Some(place), Some(window)) = (&mut *at, window) {
        *place = window.min;
        if shown && !pressed && window.min.distance(home) < SNAP {
            *at = None;
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::OuterPosition(home));
        }
    }
}

impl Tail {
    /// Where the tail leaves the panel's body, and its tip, for a panel window at `window`.
    fn ends(self, window: Rect) -> (Pos2, Pos2) {
        let body = window.shrink(TAIL);
        let deep = 9.0;
        let y = |at: f32| (window.top() + at).clamp(body.top() + 40.0, body.bottom() - 40.0);
        let x = |at: f32| (window.left() + at).clamp(body.left() + 40.0, body.right() - 40.0);
        match self {
            Tail::Left(at) => (
                pos2(body.left() + deep, y(at)),
                pos2(window.left() + 4.0, y(at) + 2.0),
            ),
            Tail::Right(at) => (
                pos2(body.right() - deep, y(at)),
                pos2(window.right() - 4.0, y(at) + 2.0),
            ),
            Tail::Top(at) => (
                pos2(x(at), body.top() + deep),
                pos2(x(at), window.top() + 4.0),
            ),
            Tail::Bottom(at) => (
                pos2(x(at), body.bottom() - deep),
                pos2(x(at), window.bottom() - 4.0),
            ),
        }
    }
}

fn screen(ctx: &Context, at: Pos2) -> Rect {
    let scale = ctx.pixels_per_point();
    match windows::work_area((at.x * scale) as i32, (at.y * scale) as i32) {
        Some([l, t, r, b]) => Rect::from_min_max(
            pos2(l as f32 / scale, t as f32 / scale),
            pos2(r as f32 / scale, b as f32 / scale),
        ),
        None => Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
    }
}

fn on_screen(at: Pos2, screen: Rect) -> Pos2 {
    at.min(screen.max - PANEL).max(screen.min)
}

/// Whether the main button really is down. The window library misses a release outside the
/// window, so only a finger or a pen is taken at its word.
fn is_held(ui: &Ui) -> bool {
    windows::primary_mouse_down()
        || ui.input(|i| i.any_touches() && i.pointer.primary_down())
}

fn avatar_on_floor(at: Pos2, size: Vec2, edge: f32, screen: Rect) -> Pos2 {
    let min_x = screen.left() - edge;
    let max_x = (screen.right() - size.x + edge).max(min_x);
    pos2(at.x.clamp(min_x, max_x), screen.bottom() - size.y)
}

/// Whom a pop-up belongs to, and where that is on the screen.
#[derive(Clone, Copy)]
enum Speaker {
    Pill(Rect),
    /// A girl's mouth, and how far her hair reaches to each side of it.
    Mouth { at: Pos2, head: f32 },
}

impl Speaker {
    fn center(self) -> Pos2 {
        match self {
            Self::Pill(pill) => pill.center(),
            Self::Mouth { at, .. } => at,
        }
    }

    /// Below the pill, or beside her head like a speech bubble.
    fn place(self, size: Vec2, screen: Rect) -> (Pos2, Tail) {
        let (at, head) = match self {
            Self::Pill(pill) => return below_or_above(pill, size, screen),
            Self::Mouth { at, head } => (at, head),
        };
        let y = (at.y - size.y * 0.55)
            .min(screen.bottom() - size.y - 4.0)
            .max(screen.top() + 4.0);
        let left = at.x - head - size.x;
        if left >= screen.left() {
            (pos2(left, y), Tail::Right(at.y - y))
        } else {
            (pos2(at.x + head, y), Tail::Left(at.y - y))
        }
    }
}

/// Without a companion, a pop-up is in the top right corner.
fn place(speaker: Option<Speaker>, size: Vec2, screen: Rect) -> (Pos2, Option<Tail>) {
    match speaker {
        Some(speaker) => {
            let (at, tail) = speaker.place(size, screen);
            (at, Some(tail))
        }
        None => (pos2(screen.right() - size.x, screen.top()), None),
    }
}

/// Docks the panel, or a pop-up, directly below (or above) the Top-Center Liquid Pill.
fn below_or_above(pill: Rect, size: Vec2, screen: Rect) -> (Pos2, Tail) {
    let x = (pill.center().x - size.x * 0.5)
        .min(screen.right() - size.x - 8.0)
        .max(screen.left() + 8.0);
    let below_y = pill.bottom() + 2.0;
    if below_y + size.y <= screen.bottom() - 4.0 {
        (pos2(x, below_y), Tail::Top(pill.center().x - x))
    } else {
        let above_y = (pill.top() - size.y - 2.0).max(screen.top() + 4.0);
        (pos2(x, above_y), Tail::Bottom(pill.center().x - x))
    }
}

fn beside(face: Rect, screen: Rect) -> Pos2 {
    let left = face.left() - GAP - PANEL.x;
    let x = if left >= screen.left() {
        left
    } else {
        face.right() + GAP
    };
    let y = (face.center().y - PANEL.y / 2.0)
        .min(screen.bottom() - PANEL.y - 8.0)
        .max(screen.top() + 8.0);
    pos2(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_avatar_is_liquid_pill_and_choice_persists() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Sali").join("avatar.txt");
        assert_eq!(read_avatar_mode(&file), AvatarMode::Liquid);
        for mode in [Character::Sali, Character::Molly]
            .map(AvatarMode::Girl)
            .into_iter()
            .chain([AvatarMode::Liquid])
        {
            write_avatar_mode(&file, mode).unwrap();
            assert_eq!(read_avatar_mode(&file), mode);
        }
        for gone in ["maya", "chloe"] {
            std::fs::write(&file, gone).unwrap();
            assert_eq!(read_avatar_mode(&file), AvatarMode::Girl(Character::Sali));
        }
    }

    #[test]
    fn her_size_is_remembered_and_stays_sensible() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Sali").join("girl-size.txt");
        assert_eq!(read_girl_size(&file), 1.0);
        write_girl_size(&file, 1.25).unwrap();
        assert_eq!(read_girl_size(&file), 1.25);
        for (text, size) in [("90", 1.6), ("0", 0.6), ("NaN", 1.0), ("big", 1.0)] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(read_girl_size(&file), size);
        }
    }

    #[test]
    fn only_a_click_outside_closes_the_panel() {
        let mut o = Outside::default();
        let (a, far) = ((10, 10), (200, 90));
        assert!(!o.clicked(a, true, true, false));
        assert!(o.clicked((12, 9), false, false, false), "a click");
        assert!(!o.clicked(a, false, false, false), "only once");
        assert!(o.clicked(a, false, true, false), "a very quick click");
        assert!(!o.clicked(a, true, true, true));
        assert!(!o.clicked(a, false, false, true), "a click on Sali");
        assert!(!o.clicked(a, true, true, false));
        assert!(!o.clicked(far, true, false, true));
        assert!(!o.clicked(far, false, false, true), "a file dropped on Sali");
    }

    #[test]
    fn the_tail_starts_in_the_panel_and_stays_in_the_window() {
        let window = Rect::from_min_size(pos2(50.0, 80.0), PANEL);
        for at in [-500.0, 0.0, 200.0, 5000.0] {
            for tail in [Tail::Left(at), Tail::Right(at), Tail::Top(at), Tail::Bottom(at)] {
                let (from, tip) = tail.ends(window);
                assert!(window.shrink(TAIL).contains(from));
                assert!(window.contains(tip) && !window.shrink(TAIL).contains(tip));
            }
        }
    }

    #[test]
    fn panel_docks_cleanly_under_top_center_liquid_pill() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0));
        let home = liquid::Liquid::top_center_home(screen);
        let pill = Rect::from_center_size(home + liquid::SIZE * 0.5, vec2(130.0, 36.0));
        let (panel_pos, tail) = below_or_above(pill, PANEL, screen);
        let panel_rect = Rect::from_min_size(panel_pos, PANEL);
        assert!(screen.contains_rect(panel_rect));
        assert!(matches!(tail, Tail::Top(_)));
        let size = vec2(364.0, 140.0);
        let (at, tail) = below_or_above(pill, size, screen);
        assert!(matches!(tail, Tail::Top(_)) && at.y >= pill.bottom());
        assert!((at.x + size.x / 2.0 - pill.center().x).abs() < 1.0);
        let low = pill.translate(vec2(0.0, 1000.0 - pill.bottom()));
        let (at, tail) = below_or_above(low, size, screen);
        assert!(matches!(tail, Tail::Bottom(_)) && at.y + size.y <= low.top());
    }

    #[test]
    fn her_speech_bubble_points_at_her_mouth_and_stays_on_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0));
        for height in [110.0, 300.0] {
            let size = vec2(notice::WIDTH, height);
            for mouth in [pos2(1850.0, 780.0), pos2(60.0, 780.0), pos2(900.0, 950.0), pos2(900.0, 30.0)] {
                let girl = Speaker::Mouth { at: mouth, head: 60.0 };
                let (at, tail) = girl.place(size, screen);
                let bubble = Rect::from_min_size(at, size);
                assert!(screen.contains_rect(bubble), "{mouth:?}");
                let (_, tip) = tail.ends(bubble);
                assert!((tip.x - mouth.x).abs() < 70.0, "{mouth:?}");
                assert_eq!(matches!(tail, Tail::Right(_)), bubble.right() < mouth.x);
            }
        }
        let (at, tail) = place(None, vec2(notice::WIDTH, 130.0), screen);
        assert!(tail.is_none() && at == pos2(1920.0 - notice::WIDTH, 0.0));
    }

    #[test]
    fn panel_stays_where_it_is_dragged_until_dropped_beside_sali() {
        let ctx = Context::default();
        let home = pos2(1368.0, 434.0);
        let mut at = None;
        let mut time = 0.0;
        let clicks = std::cell::Cell::new(0);
        let mut frame = |window: Pos2, events: Vec<egui::Event>, at: &mut Option<Pos2>| {
            time += 0.05;
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, PANEL)),
                time: Some(time),
                events,
                ..Default::default()
            };
            let info = input.viewports.entry(ViewportId::ROOT).or_default();
            info.outer_rect = Some(Rect::from_min_size(window, PANEL));
            let mut output = ctx.run_ui(input, |ui| {
                drag_panel(ui, at, home, true);
                let button = Rect::from_min_size(pos2(50.0, 50.0), vec2(80.0, 30.0));
                clicks.set(clicks.get() + ui.put(button, egui::Button::new("x")).clicked() as u32);
            });
            output.textures_delta.clear();
            output.viewport_output[&ViewportId::ROOT].commands.clone()
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let moved = egui::Event::PointerMoved;

        let x = pos2(80.0, 65.0);
        for events in [
            vec![],
            vec![moved(x)],
            vec![button(x, true)],
            vec![button(x, false)],
        ] {
            let commands = frame(home, events, &mut at);
            assert!(!commands.contains(&ViewportCommand::StartDrag));
        }
        assert_eq!((clicks.get(), at), (1, None));

        let mut drag = |from: Pos2, to: Pos2, at: &mut Option<Pos2>| {
            frame(home, vec![], at);
            frame(home, vec![moved(from)], at);
            let mut commands = frame(home, vec![button(from, true)], at);
            commands.extend(frame(home, vec![moved(from + vec2(30.0, 30.0))], at));
            frame(to, vec![], at);
            let dropped = frame(to, vec![button(from, false)], at);
            frame(to, vec![], at);
            (commands, dropped)
        };

        let (empty, far) = (pos2(250.0, 12.0), pos2(300.0, 200.0));
        let (commands, _) = drag(empty, far, &mut at);
        assert!(commands.contains(&ViewportCommand::StartDrag));
        assert_eq!(at, Some(far));

        let (_, dropped) = drag(empty, home + vec2(25.0, -20.0), &mut at);
        assert!(dropped.contains(&ViewportCommand::OuterPosition(home)));
        assert_eq!(at, None);
    }

    #[test]
    fn panel_reopens_inside_the_screen() {
        let screen = Rect::from_min_size(pos2(-1280.0, 0.0), vec2(1280.0, 1000.0));
        for at in [
            pos2(-3000.0, -50.0),
            pos2(900.0, 980.0),
            pos2(-700.0, 100.0),
        ] {
            let panel = Rect::from_min_size(on_screen(at, screen), PANEL);
            assert!(screen.contains_rect(panel), "{at:?}");
        }
        let inside = pos2(-700.0, 100.0);
        assert_eq!(on_screen(inside, screen), inside);
    }

    #[test]
    fn panel_stays_on_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0));
        let size = avatar::SIZE;
        for at in [
            pos2(1680.0, 0.0),
            pos2(0.0, 600.0),
            pos2(1680.0, 600.0),
            pos2(300.0, 400.0),
        ] {
            let face = Rect::from_min_size(at, size);
            let panel = Rect::from_min_size(beside(face, screen), PANEL);
            assert!(screen.contains_rect(panel), "{at:?}");
            assert!(!panel.intersects(face), "{at:?}");
        }
    }

    #[test]
    fn avatar_keeps_horizontal_spot_on_floor() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0));
        for x in [0.0, 420.0, 960.0, 1680.0] {
            let placed = avatar_on_floor(pos2(x, 200.0), avatar::SIZE, avatar::EDGE, screen);
            assert_eq!(placed, pos2(x, 1040.0 - avatar::SIZE.y));
        }
    }
}
