//! Sali's windows: the floating face, the panel beside it and the tray icon.

mod acting;
mod avatar;
mod chat;
mod clean;
mod device;
mod person;
pub mod theme;

pub use acting::Action;

use crate::monitor::{Load, Monitor};
use crate::tools::{Approvals, Tools};
use crate::{bridge, windows};
use eframe::egui::{
    self, Align, CentralPanel, Context, Frame, Key, Layout, Margin, Pos2, Rect, ScrollArea, Shape,
    Stroke, StrokeKind, ThemePreference, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId,
    pos2, vec2,
};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use theme::strong;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// The panel window: a speech bubble with room for its tail on either side.
const PANEL: Vec2 = vec2(404.0, 590.0);
const TAIL: f32 = 16.0;
const GAP: f32 = 2.0;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Monitor,
    Clean,
    Claude,
}

enum Command {
    Toggle,
    ShowHide,
    Open(Tab),
    Theme(ThemePreference),
    Quit,
}

pub struct App {
    tools: Tools,
    avatar: avatar::Avatar,
    device: device::Device,
    clean: clean::Clean,
    chat: chat::Chat,
    commands: Receiver<Command>,
    _tray: TrayIcon,
    tab: Tab,
    panel: bool,
    /// The panel window was just created.
    panel_new: bool,
    visible: bool,
    placed: bool,
    quitting: bool,
}

/// Sali's face as RGBA pixels, for icons.
fn face(size: u32) -> (Vec<u8>, u32, u32) {
    let face = image::load_from_memory(include_bytes!("../../assets/face.png"))
        .expect("the built-in icon is a valid PNG")
        .resize_exact(size, size, image::imageops::FilterType::Lanczos3);
    (face.into_rgba8().into_raw(), size, size)
}

pub fn options() -> eframe::NativeOptions {
    let (rgba, width, height) = face(64);
    let icon = egui::IconData {
        rgba,
        width,
        height,
    };
    eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: ViewportBuilder::default()
            .with_title("Sali")
            .with_icon(icon)
            .with_inner_size(avatar::SIZE)
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top(),
        ..Default::default()
    }
}

/// The tray icon and the commands it sends. Must run on the window thread.
fn tray(ctx: &Context) -> anyhow::Result<(TrayIcon, Receiver<Command>)> {
    let menu = Menu::new();
    for (id, text) in [
        ("show", "Show or hide Sali"),
        ("", ""),
        ("monitor", "Monitor"),
        ("clean", "Clean"),
        ("claude", "Claude"),
        ("", ""),
        ("theme", "Theme"),
        ("quit", "Quit"),
    ] {
        if id.is_empty() {
            menu.append(&PredefinedMenuItem::separator())?;
        } else if id == "theme" {
            let themes = Submenu::new(text, true);
            for (_, name) in theme::CHOICES {
                themes.append(&MenuItem::with_id(name, name, true, None))?;
            }
            menu.append(&themes)?;
        } else {
            menu.append(&MenuItem::with_id(id, text, true, None))?;
        }
    }
    let (tx, commands) = channel();
    let (menu_tx, menu_ctx) = (tx.clone(), ctx.clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let command = match event.id.0.as_str() {
            "show" => Command::ShowHide,
            "monitor" => Command::Open(Tab::Monitor),
            "clean" => Command::Open(Tab::Clean),
            "claude" => Command::Open(Tab::Claude),
            id => match theme::CHOICES.iter().find(|(_, name)| *name == id) {
                Some((choice, _)) => Command::Theme(*choice),
                None => Command::Quit,
            },
        };
        let _ = menu_tx.send(command);
        menu_ctx.request_repaint();
    })));
    let click_ctx = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = tx.send(Command::Toggle);
            click_ctx.request_repaint();
        }
    }));
    let (rgba, width, height) = face(32);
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
        let (tray, commands) = tray(ctx)?;
        let wake = ctx.clone();
        let tools = Tools {
            monitor: Monitor::start(),
            approvals: Approvals::default(),
            act: Arc::new(Mutex::new(Some(Action::Greet))),
            wake: Arc::new(move || wake.request_repaint()),
        };
        let bridge = bridge::start(tools.clone())?;
        let helper = std::env::current_exe()?;
        let chat = chat::Chat::new(ctx, bridge, helper, tools.approvals.clone());
        Ok(Self {
            tools,
            avatar: avatar::Avatar::new(person),
            device: Default::default(),
            clean: Default::default(),
            chat,
            commands,
            _tray: tray,
            tab: Tab::Monitor,
            panel: false,
            panel_new: false,
            visible: true,
            placed: false,
            quitting: false,
        })
    }

    fn set_visible(&mut self, ctx: &Context, visible: bool) {
        self.visible = visible;
        self.panel &= visible;
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(visible));
    }

    fn open(&mut self, ctx: &Context, tab: Tab) {
        self.tab = tab;
        self.set_visible(ctx, true);
        self.panel = true;
    }

    fn run(&mut self, ctx: &Context, command: Command) {
        match command {
            Command::ShowHide => self.set_visible(ctx, !self.visible),
            Command::Toggle if self.panel => self.panel = false,
            Command::Toggle => self.open(ctx, self.tab),
            Command::Open(tab) => self.open(ctx, tab),
            Command::Theme(choice) => theme::choose(ctx, choice),
            Command::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
        }
    }

    /// Her place is the bottom corner nearest to her. She goes there at the start, and
    /// slides back when she rests after being dragged away.
    fn go_home(&mut self, ctx: &Context, face: Rect) {
        let screen = screen(ctx, face.center());
        let right = !self.placed || face.center().x > screen.center().x;
        let x = if right {
            screen.right() - face.width() + 20.0
        } else {
            screen.left() - 20.0
        };
        let home = pos2(x, screen.bottom() - face.height());
        if !self.placed {
            windows::remove_outlines();
            self.placed = true;
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(home));
        } else if self.avatar.at_rest() && !self.panel && face.min.distance(home) > 1.5 {
            let step = face.min + (home - face.min) * 0.16;
            let near = face.min.distance(home) < 8.0;
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(if near {
                home
            } else {
                step
            }));
            ctx.request_repaint();
        }
    }

    fn panel(&mut self, ctx: &Context, face: Rect) {
        let at = beside(face, screen(ctx, face.center()));
        let on_right = face.center().x > at.x;
        // Level with her mouth when she stands.
        let mouth = face.bottom() - 330.0 - at.y;
        let builder = ViewportBuilder::default()
            .with_title("Sali panel")
            .with_position(at)
            .with_inner_size(PANEL)
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top();
        ctx.show_viewport_immediate(ViewportId::from_hash_of("panel"), builder, |ui, _| {
            bubble(ui, on_right, mouth);
            let frame = Frame::new().inner_margin(Margin::symmetric(TAIL as i8 + 18, 18));
            CentralPanel::default()
                .frame(frame)
                .show(ui, |ui| self.panel_content(ui));
            if std::mem::take(&mut self.panel_new) {
                windows::remove_outlines();
            }
            let close = ui.input(|i| i.key_pressed(Key::Escape) || i.viewport().close_requested());
            if close {
                self.panel = false;
            }
        });
    }

    fn panel_content(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let c = theme::colors(ui);
            ui.spacing_mut().item_spacing.x = 18.0;
            for (tab, name) in [
                (Tab::Monitor, "Monitor"),
                (Tab::Clean, "Clean"),
                (Tab::Claude, "Claude"),
            ] {
                let on = self.tab == tab;
                let text = strong(name).color(if on { c.ink } else { c.muted });
                let button = egui::Button::new(text)
                    .frame(false)
                    .min_size(vec2(0.0, 28.0));
                let response = ui.add(button);
                if on || response.has_focus() {
                    let y = response.rect.bottom();
                    let line = Stroke::new(if on { 3.0 } else { 1.0 }, c.ink);
                    ui.painter().hline(response.rect.x_range(), y, line);
                }
                if response.clicked() {
                    self.tab = tab;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = egui::Button::new(strong("×").size(20.0))
                    .frame(false)
                    .min_size(vec2(28.0, 28.0));
                if ui.add(close).on_hover_text("Close panel").clicked() {
                    self.panel = false;
                }
                ui.spacing_mut().item_spacing.x = 10.0;
                theme::menu(ui);
            });
        });
        ui.add_space(12.0);
        if let Some(request) = self.tools.approvals.pending() {
            self.question(ui, &request);
        }
        match self.tab {
            Tab::Claude => self.chat.show(ui),
            Tab::Clean => self.clean.show(ui, &self.tools),
            Tab::Monitor => {
                ScrollArea::vertical()
                    .id_salt("tab")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        self.device.show(ui, &self.tools.monitor.snapshot())
                    });
            }
        }
    }

    /// Claude wants to change something: only these buttons can let it.
    fn question(&self, ui: &mut Ui, request: &crate::tools::Request) {
        theme::urgent(ui, |ui| {
            ui.label(strong(&request.title).size(17.0));
            ui.label(&request.detail);
            ui.horizontal(|ui| {
                if theme::filled(ui, "Allow", true).clicked() {
                    self.tools.approvals.answer(request.id, true);
                }
                if ui.button("Deny").clicked() {
                    self.tools.approvals.answer(request.id, false);
                }
            });
        });
        ui.add_space(10.0);
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Also runs while Sali is hidden, so the tray and a running chat keep working.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        while let Ok(command) = self.commands.try_recv() {
            self.run(ctx, command);
        }
        self.chat.poll(ctx.input(|i| i.time));
        if self.tools.approvals.pending().is_some() && !self.panel {
            self.open(ctx, Tab::Claude);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.set_visible(ctx, false);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let face = ctx.input(|i| i.viewport().outer_rect);
        if let (Some(face), false) = (face, ctx.input(|i| i.pointer.any_down())) {
            self.go_home(&ctx, face);
        }
        let now = ctx.input(|i| i.time);
        if let Some(action) = self.tools.act.lock().unwrap().take() {
            self.avatar.play(action, now);
        }
        let talking = self.chat.talking(now);
        let mood = acting::Mood {
            resting: !self.panel,
            thinking: self.chat.thinking() && !talking,
            asking: self.tools.approvals.pending().is_some(),
            talking,
            worry: match self.tools.monitor.snapshot().load() {
                Load::Calm => 0.0,
                Load::Busy => 0.5,
                Load::Strained => 1.0,
            },
        };
        if self.avatar.show(ui, mood) {
            self.panel = !self.panel;
        }
        if let (true, Some(face)) = (self.panel && self.visible, face) {
            let body =
                Rect::from_center_size(face.center(), vec2(self.avatar.body().x, face.height()));
            self.panel(&ctx, body);
        } else {
            self.panel_new = true;
        }
    }
}

/// The panel's background: a speech bubble whose tail points at Sali's mouth.
fn bubble(ui: &Ui, on_right: bool, mouth: f32) {
    let window = ui.max_rect();
    let rect = window.shrink2(vec2(TAIL, 2.0));
    let p = ui.painter();
    let c = theme::colors(ui);
    let ink = Stroke::new(2.0, c.ink);
    p.rect(rect, 18, c.paper, ink, StrokeKind::Inside);
    let (edge, tip, inwards) = if on_right {
        (rect.right(), window.right() - 1.0, -3.0)
    } else {
        (rect.left(), window.left() + 1.0, 3.0)
    };
    let y = window.top() + mouth.clamp(44.0, window.height() - 60.0);
    let (top, point, bottom) = (
        pos2(edge, y - 11.0),
        pos2(tip, y + 4.0),
        pos2(edge, y + 11.0),
    );
    let inside = [
        pos2(edge + inwards, y + 11.0),
        pos2(edge + inwards, y - 11.0),
    ];
    let fill = vec![top, point, bottom, inside[0], inside[1]];
    p.add(Shape::convex_polygon(fill, c.paper, Stroke::NONE));
    p.add(Shape::line(vec![top, point, bottom], ink));
}

/// The usable part of the screen that holds this point, in egui points.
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

/// Put the panel on the side of the face that has room, fully on screen.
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
    fn panel_stays_on_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0));
        let size = avatar::SIZE;
        for at in [
            pos2(1762.0, 0.0),
            pos2(0.0, 700.0),
            pos2(1762.0, 700.0),
            pos2(300.0, 400.0),
        ] {
            let face = Rect::from_min_size(at, size);
            let panel = Rect::from_min_size(beside(face, screen), PANEL);
            assert!(screen.contains_rect(panel), "{at:?}");
            assert!(!panel.intersects(face), "{at:?}");
        }
    }
}
