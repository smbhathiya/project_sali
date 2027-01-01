//! Colours, fonts and the few shared widgets.

use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Margin, Response, RichText, Stroke, TextStyle, Theme, Ui, vec2,
};
use std::sync::Arc;

// Black and white only: importance is shown with words, weight and filled buttons.
pub const BG: Color32 = Color32::from_gray(0x0E);
pub const CARD: Color32 = Color32::from_gray(0x1B);
pub const LINE: Color32 = Color32::from_gray(0x38);
pub const TEXT: Color32 = Color32::WHITE;
pub const MUTED: Color32 = Color32::from_gray(0xAD);

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (family, file) in [
        (FontFamily::Proportional, "segoeui.ttf"),
        (bold(), "seguisb.ttf"),
    ] {
        let mut names = fallback.clone();
        if let Ok(data) = std::fs::read(format!("{dir}\\Fonts\\{file}")) {
            fonts
                .font_data
                .insert(file.into(), Arc::new(FontData::from_owned(data)));
            names.insert(0, file.into());
        }
        fonts.families.insert(family, names);
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (TextStyle::Heading, FontId::new(18.0, bold())),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        let v = &mut s.visuals;
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.extreme_bg_color = CARD;
        v.selection.bg_fill = Color32::from_gray(0x55);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = CornerRadius::same(8);
        }
        v.widgets.inactive.weak_bg_fill = LINE;
        v.widgets.inactive.bg_fill = LINE;
        v.widgets.hovered.weak_bg_fill = Color32::from_gray(0x4C);
    });
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(CARD)
        .corner_radius(10)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).family(bold())
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(MUTED)
}

pub fn filled(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    ui.add_enabled(enabled, Button::new(strong(text).color(BG)).fill(TEXT))
}

/// A label and value above a thin bar.
pub fn meter(ui: &mut Ui, label: &str, value: &str, percent: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), egui::Sense::hover());
    let value = if percent >= 90.0 {
        format!("Very high  ·  {value}")
    } else {
        value.into()
    };
    let p = ui.painter();
    p.text(
        rect.left_top(),
        Align2::LEFT_TOP,
        label,
        FontId::new(14.0, bold()),
        TEXT,
    );
    p.text(
        rect.right_top(),
        Align2::RIGHT_TOP,
        value,
        FontId::proportional(13.0),
        MUTED,
    );
    let mut bar = rect;
    bar.min.y = rect.bottom() - 6.0;
    p.rect_filled(bar, 3, LINE);
    bar.set_width(bar.width() * (percent / 100.0).clamp(0.0, 1.0));
    p.rect_filled(bar, 3, TEXT);
}
