//! Your name and icon, and how everybody's icon is drawn.

use super::theme::{self, icon, muted, strong};
use crate::lan::{Key, LONGEST_NAME, Look, PHOTO, Photo, initials};
use crate::shell;
use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Mesh, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, TextEdit, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};
use std::sync::{Arc, Mutex};

/// From top to bottom. White letters stay readable on all of them.
const COLORS: [(Color32, Color32); 10] = [
    (
        Color32::from_rgb(0x1B, 0x8F, 0xA8),
        Color32::from_rgb(0x12, 0x58, 0x8E),
    ),
    (
        Color32::from_rgb(0x8A, 0x5C, 0xE0),
        Color32::from_rgb(0x54, 0x37, 0xA8),
    ),
    (
        Color32::from_rgb(0xD4, 0x4F, 0x7D),
        Color32::from_rgb(0x97, 0x2C, 0x66),
    ),
    (
        Color32::from_rgb(0x2A, 0x91, 0x63),
        Color32::from_rgb(0x12, 0x62, 0x55),
    ),
    (
        Color32::from_rgb(0xC9, 0x62, 0x28),
        Color32::from_rgb(0x93, 0x34, 0x25),
    ),
    (
        Color32::from_rgb(0x46, 0x74, 0xDC),
        Color32::from_rgb(0x2B, 0x43, 0xA6),
    ),
    (
        Color32::from_rgb(0xAE, 0x52, 0xBE),
        Color32::from_rgb(0x6F, 0x2F, 0x90),
    ),
    (
        Color32::from_rgb(0x8C, 0x76, 0x1E),
        Color32::from_rgb(0x5F, 0x4A, 0x16),
    ),
    (
        Color32::from_rgb(0xCB, 0x46, 0x4A),
        Color32::from_rgb(0x8B, 0x26, 0x3E),
    ),
    (
        Color32::from_rgb(0x5B, 0x6C, 0x80),
        Color32::from_rgb(0x35, 0x42, 0x54),
    ),
];

const SYMBOLS: [(char, &str); 14] = [
    (icon::SMILE, "Smile"),
    (icon::HEART, "Heart"),
    (icon::STAR, "Star"),
    (icon::BOLT, "Lightning"),
    (icon::SUN, "Sun"),
    (icon::MOON, "Moon"),
    (icon::MUSIC, "Music"),
    (icon::GAME, "Game"),
    (icon::CUP, "Cup"),
    (icon::PLANE, "Plane"),
    (icon::CAR, "Car"),
    (icon::CAMERA, "Camera"),
    (icon::STUDY, "Study"),
    (icon::GLOBE, "Globe"),
];

/// A disc shaded from top to bottom.
fn orb(ui: &Ui, at: Pos2, radius: f32, (top, bottom): (Color32, Color32)) {
    let p = ui.painter();
    // The disc below gives the shaded one a smooth edge.
    p.circle_filled(at, radius, top.lerp_to_gamma(bottom, 0.5));
    let inner = radius - 0.7;
    let color = |y: f32| top.lerp_to_gamma(bottom, y * 0.5 + 0.5);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(at, color(0.0));
    const SIDES: u32 = 48;
    for i in 0..SIDES {
        let way = Vec2::angled(i as f32 * std::f32::consts::TAU / SIDES as f32);
        mesh.colored_vertex(at + way * inner, color(way.y));
        mesh.add_triangle(0, i + 1, (i + 1) % SIDES + 1);
    }
    p.add(mesh);
}

/// Keeps one texture for each person, and replaces it when their photo changes.
fn texture(ui: &Ui, key: Key, photo: &Photo) -> TextureHandle {
    let place = egui::Id::unique(("photo", key));
    let kept: Option<(u64, TextureHandle)> = ui.data(|d| d.get_temp(place));
    if let Some((id, texture)) = kept
        && id == photo.id
    {
        return texture;
    }
    let size = PHOTO as usize;
    let image = ColorImage::from_rgb([size, size], &photo.pixels);
    let texture = ui
        .ctx()
        .load_texture("photo", image, TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(place, (photo.id, texture.clone())));
    texture
}

/// Draws somebody's icon.
pub fn face(ui: &Ui, at: Pos2, radius: f32, name: &str, key: Key, look: &Look) {
    if let Some(photo) = &look.photo {
        let rect = Rect::from_center_size(at, Vec2::splat(radius * 2.0));
        egui::Image::from_texture(&texture(ui, key, photo))
            .corner_radius(radius.round() as u8)
            .paint_at(ui, rect);
        return;
    }
    orb(ui, at, radius, COLORS[look.color(key) % COLORS.len()]);
    let symbol = look.symbol.and_then(|n| SYMBOLS.get(n as usize));
    let (text, font) = match symbol {
        Some((symbol, _)) => (symbol.to_string(), theme::icon_font(radius * 1.05)),
        None => (initials(name), FontId::new(radius * 0.82, theme::bold())),
    };
    ui.painter()
        .text(at, Align2::CENTER_CENTER, text, font, Color32::WHITE);
}

/// The icon of everybody together.
pub fn group(ui: &Ui, at: Pos2, radius: f32) {
    let c = theme::colors(ui);
    ui.painter().circle_filled(at, radius, c.accent_soft);
    let font = theme::icon_font(radius * 1.05);
    ui.painter()
        .text(at, Align2::CENTER_CENTER, icon::GROUP, font, c.accent);
}

#[derive(Default)]
pub struct Editor {
    pub name: String,
    pub look: Look,
    pub share: bool,
    picked: Arc<Mutex<Option<Result<Photo, String>>>>,
    problem: Option<String>,
}

fn swatch(ui: &mut Ui, on: bool, name: &str) -> (Pos2, Response) {
    let (rect, response) = ui.allocate_exact_size(vec2(27.0, 27.0), Sense::click());
    let c = theme::colors(ui);
    if on || response.hovered() || response.has_focus() {
        let color = if on { c.ink } else { c.muted };
        let line = Stroke::new(if on { 2.0 } else { 1.0 }, color);
        ui.painter().rect_stroke(rect, 13, line, StrokeKind::Inside);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    (rect.center(), response.on_hover_text(name))
}

impl Editor {
    pub fn new(name: String, look: Look) -> Self {
        Self {
            name,
            look,
            ..Default::default()
        }
    }

    pub fn ready(&self) -> bool {
        !self.name.trim().is_empty()
    }

    /// Returns whether the icon was changed.
    pub fn show(&mut self, ui: &mut Ui, key: Key) -> bool {
        let before = self.look.clone();
        match self.picked.lock().unwrap().take() {
            Some(Ok(photo)) => (self.look.photo, self.problem) = (Some(photo), None),
            Some(Err(e)) => self.problem = Some(e),
            None => {}
        }
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::empty());
            face(ui, rect.center(), 31.0, &self.name, key, &self.look);
            ui.vertical(|ui| {
                let label = ui.label(strong("Your name"));
                ui.add(
                    TextEdit::singleline(&mut self.name)
                        .char_limit(LONGEST_NAME)
                        .margin(egui::Margin::symmetric(8, 6))
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id);
            });
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if theme::subtle_button(ui, icon::PHOTO, "Choose photo").clicked() {
                let (picked, ctx) = (self.picked.clone(), ui.ctx().clone());
                shell::pick(true, move |files| {
                    let photo = Photo::open(&files[0]);
                    let problem = |_| "That picture can't be opened.".to_string();
                    *picked.lock().unwrap() = Some(photo.map_err(problem));
                    ctx.request_repaint();
                });
            }
            let changed = self.look != Look::default();
            if changed && theme::subtle_button(ui, icon::UNDO, "Automatic icon").clicked() {
                self.look = Look::default();
                self.problem = None;
            }
        });
        if let Some(problem) = &self.problem {
            ui.label(strong(problem));
        }
        if self.look.photo.is_some() {
            return self.look != before;
        }
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.label(muted("Colour"));
        let now = self.look.color(key) % COLORS.len();
        ui.horizontal_wrapped(|ui| {
            for (i, colors) in COLORS.into_iter().enumerate() {
                let (at, response) = swatch(ui, now == i, &format!("Colour {}", i + 1));
                orb(ui, at, 9.5, colors);
                if response.clicked() {
                    self.look.color = Some(i as u8);
                }
            }
        });
        ui.label(muted("Symbol"));
        ui.horizontal_wrapped(|ui| {
            let ink = theme::colors(ui).ink;
            let (at, response) = swatch(ui, self.look.symbol.is_none(), "Your initials");
            let font = FontId::new(10.5, theme::bold());
            let text = initials(&self.name);
            ui.painter()
                .text(at, Align2::CENTER_CENTER, text, font, ink);
            if response.clicked() {
                self.look.symbol = None;
            }
            for (i, (symbol, name)) in SYMBOLS.into_iter().enumerate() {
                let on = self.look.symbol == Some(i as u8);
                let (at, response) = swatch(ui, on, name);
                let font = theme::icon_font(14.0);
                ui.painter()
                    .text(at, Align2::CENTER_CENTER, symbol, font, ink);
                if response.clicked() {
                    self.look.symbol = Some(i as u8);
                }
            }
        });
        self.look != before
    }
}

/// A dot at the edge of somebody's icon: filled when they are online.
pub fn presence(ui: &Ui, face: Pos2, radius: f32, online: bool) {
    let c = theme::colors(ui);
    let at = face + pos2(radius, radius).to_vec2() * 0.72;
    let p = ui.painter();
    p.circle_filled(at, 5.5, c.paper);
    if online {
        p.circle_filled(at, 4.0, c.good);
    } else {
        p.circle_stroke(at, 3.2, Stroke::new(1.5, c.muted));
    }
}
