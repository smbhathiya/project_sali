//! The cards in the settings for choosing who keeps you company: the pill, Sali or Lily.

use super::AvatarMode;
use super::person::{Art, Character};
use super::theme::{self, strong};
use eframe::egui::{
    Align2, Color32, ColorImage, Context, FontId, Rect, Role, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, WidgetInfo, pos2, vec2,
};

const ALL: [(AvatarMode, &str); 3] = [
    (AvatarMode::Liquid, "Liquid pill"),
    (AvatarMode::Girl(Character::Sali), Character::Sali.name()),
    (AvatarMode::Girl(Character::Lily), Character::Lily.name()),
];
const HEIGHT: f32 = 142.0;
const NAME: f32 = 30.0;

/// Their pictures. They load when the settings first show them.
#[derive(Default)]
pub struct Cards {
    pictures: Option<[TextureHandle; 3]>,
}

impl Cards {
    /// Gives the one that was pressed.
    pub fn show(&mut self, ui: &mut Ui, now: AvatarMode) -> Option<AvatarMode> {
        let pictures = self.pictures.get_or_insert_with(|| ALL.map(|(mode, _)| load(ui.ctx(), mode)));
        let mut pressed = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let width = (ui.available_width() - 16.0) / 3.0;
            for ((mode, name), picture) in ALL.into_iter().zip(pictures) {
                if card(ui, width, name, picture, mode == now) && mode != now {
                    pressed = Some(mode);
                }
            }
        });
        pressed
    }
}

fn card(ui: &mut Ui, width: f32, name: &str, picture: &TextureHandle, on: bool) -> bool {
    let c = theme::colors(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    let edge = if on || response.has_focus() {
        Stroke::new(2.0, c.accent)
    } else if response.hovered() {
        Stroke::new(1.5, c.muted)
    } else {
        Stroke::new(1.0, c.line)
    };
    let p = ui.painter().with_clip_rect(rect.expand(2.0));
    p.rect(rect, 16.0, c.card_alt, edge, StrokeKind::Inside);

    // As big as it fits, standing on the name.
    let room = Rect::from_min_max(rect.min + vec2(5.0, 7.0), rect.max - vec2(5.0, NAME));
    let size = picture.size_vec2();
    let size = size * (room.width() / size.x).min(room.height() / size.y);
    let at = Rect::from_min_size(pos2(room.center().x - size.x * 0.5, room.bottom() - size.y), size);
    let at = if name == ALL[0].1 { Rect::from_center_size(room.center(), size) } else { at };
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.image(picture.id(), at, whole, Color32::WHITE);

    let strip = Rect::from_min_max(pos2(rect.left(), rect.bottom() - NAME), rect.max);
    let label = strip.shrink2(vec2(5.0, 4.0));
    if on {
        p.rect_filled(label, 11.0, c.accent);
    }
    let ink = if on { c.accent_ink } else { c.ink };
    p.text(label.center(), Align2::CENTER_CENTER, name, FontId::new(12.5, theme::bold()), ink);
    response.on_hover_text(strong(name)).clicked()
}

fn load(ctx: &Context, mode: AvatarMode) -> TextureHandle {
    let (png, [left, top, right, bottom]): (&[u8], [f32; 4]) = match mode {
        AvatarMode::Liquid => (include_bytes!("../../assets/pill.png"), [0.0, 0.0, 1.0, 1.0]),
        AvatarMode::Girl(Character::Sali) => (Art::Stand.png(), [0.18, 0.0, 0.79, 0.5]),
        AvatarMode::Girl(Character::Lily) => (Art::Lily.png(), [0.20, 0.0, 0.74, 0.44]),
    };
    let image = image::load_from_memory(png).expect("our own picture");
    let (w, h) = (image.width() as f32, image.height() as f32);
    let image = image.crop_imm(
        (left * w) as u32,
        (top * h) as u32,
        ((right - left) * w) as u32,
        ((bottom - top) * h) as u32,
    );
    let image = image.thumbnail(260, 320).into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    ctx.load_texture("character", image, TextureOptions::LINEAR)
}
