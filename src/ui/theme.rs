//! Warm modern companion palette, typography and shared tactile UI components.

use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Margin, Response, RichText, Sense, Shadow, Stroke, StrokeKind, TextStyle, Theme,
    ThemePreference, Ui, Visuals, containers::menu::MenuButton, pos2, vec2,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Colors {
    pub paper: Color32,
    pub card: Color32,
    pub card_alt: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub accent_soft: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub danger: Color32,
}

const LIGHT: Colors = Colors {
    paper: Color32::from_rgb(0xFA, 0xF7, 0xF2),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card_alt: Color32::from_rgb(0xF0, 0xEB, 0xE3),
    ink: Color32::from_rgb(0x20, 0x1D, 0x1A),
    muted: Color32::from_rgb(0x78, 0x71, 0x69),
    line: Color32::from_rgb(0xE5, 0xDF, 0xD5),
    accent: Color32::from_rgb(0xD9, 0x6B, 0x4C),
    accent_ink: Color32::WHITE,
    accent_soft: Color32::from_rgba_premultiplied(28, 14, 10, 22),
    good: Color32::from_rgb(0x2E, 0x9E, 0x6B),
    warn: Color32::from_rgb(0xD9, 0x8B, 0x26),
    danger: Color32::from_rgb(0xD9, 0x48, 0x48),
};

const DARK: Colors = Colors {
    paper: Color32::from_rgb(0x14, 0x16, 0x1D),
    card: Color32::from_rgb(0x1D, 0x20, 0x2A),
    card_alt: Color32::from_rgb(0x26, 0x2A, 0x37),
    ink: Color32::from_rgb(0xF4, 0xF1, 0xEC),
    muted: Color32::from_rgb(0x94, 0x99, 0xA8),
    line: Color32::from_rgb(0x2E, 0x32, 0x42),
    accent: Color32::from_rgb(0xF0, 0x8B, 0x6D),
    accent_ink: Color32::from_rgb(0x19, 0x13, 0x11),
    accent_soft: Color32::from_rgba_premultiplied(38, 22, 17, 40),
    good: Color32::from_rgb(0x58, 0xC9, 0x94),
    warn: Color32::from_rgb(0xF2, 0xB3, 0x59),
    danger: Color32::from_rgb(0xF0, 0x6A, 0x6A),
};

pub fn colors(ui: &Ui) -> Colors {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub const CHOICES: [(ThemePreference, &str); 3] = [
    (ThemePreference::Light, "Light"),
    (ThemePreference::Dark, "Dark"),
    (ThemePreference::System, "Same as Windows"),
];

fn settings_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Sali\\theme.txt"))
}

fn read_choice(file: &Path) -> ThemePreference {
    let saved = std::fs::read_to_string(file).unwrap_or_default();
    let found = CHOICES.iter().find(|(_, name)| *name == saved.trim());
    found.map_or(ThemePreference::System, |(choice, _)| *choice)
}

fn write_choice(file: &Path, choice: ThemePreference) -> std::io::Result<()> {
    let name = CHOICES.iter().find(|(c, _)| *c == choice).map(|(_, n)| *n);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(file, name.unwrap_or_default())
}

pub fn choose(ctx: &egui::Context, choice: ThemePreference) {
    ctx.set_theme(choice);
    if let Some(file) = settings_file() {
        let _ = write_choice(&file, choice);
    }
}

/// Compact theme switcher pill in the panel header.
pub fn menu(ui: &mut Ui) {
    let c = colors(ui);
    let button = Button::new(RichText::new("◐ Theme").size(12.5).color(c.muted))
        .fill(c.card_alt)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(8)
        .min_size(vec2(0.0, 28.0));
    MenuButton::from_button(button).ui(ui, |ui| {
        ui.set_min_width(136.0);
        let mut choice = ui.ctx().options(|o| o.theme_preference);
        for (theme, name) in CHOICES {
            if ui.radio_value(&mut choice, theme, name).clicked() {
                choose(ui.ctx(), theme);
                ui.close();
            }
        }
    });
}

fn voice() -> FontFamily {
    FontFamily::Name("voice".into())
}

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
        (voice(), "Candarab.ttf"),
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

    ctx.set_theme(settings_file().map_or(ThemePreference::System, |f| read_choice(&f)));
    ctx.set_visuals_of(Theme::Light, visuals(false));
    ctx.set_visuals_of(Theme::Dark, visuals(true));
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(13.0, bold())),
            (TextStyle::Heading, FontId::new(17.0, bold())),
            (
                TextStyle::Monospace,
                FontId::new(12.5, FontFamily::Monospace),
            ),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.scroll.bar_width = 6.0;
    });
}

fn visuals(dark: bool) -> Visuals {
    let (c, mut v) = if dark {
        (DARK, Visuals::dark())
    } else {
        (LIGHT, Visuals::light())
    };
    v.override_text_color = Some(c.ink);
    v.weak_text_color = Some(c.muted);
    v.panel_fill = c.paper;
    v.window_fill = c.card;
    v.window_corner_radius = CornerRadius::same(12);
    v.window_stroke = Stroke::new(1.0, c.line);
    v.popup_shadow = Shadow::NONE;
    v.extreme_bg_color = c.card_alt;
    v.selection.bg_fill = c.accent_soft;
    v.selection.stroke = Stroke::new(1.5, c.accent);

    v.widgets.noninteractive.corner_radius = CornerRadius::same(10);
    v.widgets.noninteractive.bg_fill = c.card;
    v.widgets.noninteractive.weak_bg_fill = c.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.line);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.5, c.ink);

    v.widgets.inactive.corner_radius = CornerRadius::same(9);
    v.widgets.inactive.bg_fill = c.card_alt;
    v.widgets.inactive.weak_bg_fill = c.card_alt;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, c.line);
    v.widgets.inactive.fg_stroke = Stroke::new(1.5, c.ink);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.corner_radius = CornerRadius::same(9);
    v.widgets.hovered.bg_fill = c.card_alt;
    v.widgets.hovered.weak_bg_fill = c.card_alt;
    v.widgets.hovered.bg_stroke = Stroke::new(1.2, c.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, c.ink);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.corner_radius = CornerRadius::same(9);
    v.widgets.active.bg_fill = c.accent_soft;
    v.widgets.active.weak_bg_fill = c.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.4, c.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.5, c.ink);
    v.widgets.active.expansion = 0.0;

    v.widgets.open = v.widgets.hovered;
    v
}

/// An elevated rounded surface card for grouping related controls or metrics.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let c = colors(ui);
    Frame::new()
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(14)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Sali's conversational summary banner at the top of a tab.
pub fn says(ui: &mut Ui, text: &str) {
    let c = colors(ui);
    says_status(ui, c.accent, text);
}

/// Sali's summary banner with a colored health/status indicator dot.
pub fn says_status(ui: &mut Ui, dot: Color32, text: &str) {
    let c = colors(ui);
    Frame::new()
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(14)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(12.0, 20.0), Sense::hover());
                let center = r.center();
                ui.painter().circle_filled(
                    center,
                    5.5,
                    Color32::from_rgba_unmultiplied(dot.r(), dot.g(), dot.b(), 55),
                );
                ui.painter().circle_filled(center, 3.5, dot);
                ui.add(
                    egui::Label::new(
                        RichText::new(text)
                            .font(FontId::new(18.5, voice()))
                            .color(c.ink),
                    )
                    .wrap(),
                );
            });
        });
    ui.add_space(6.0);
}

/// High-attention approval banner when Claude asks permission to make a change.
pub fn urgent<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let c = colors(ui);
    Frame::new()
        .fill(c.card)
        .stroke(Stroke::new(1.6, c.accent))
        .corner_radius(14)
        .inner_margin(Margin::same(14))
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
    RichText::new(text).small().weak()
}

pub fn quiet(text: impl Into<String>) -> RichText {
    RichText::new(text).weak()
}

/// Primary warm-accent pill button.
pub fn filled(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let c = colors(ui);
    let (fill, fg) = if enabled {
        (c.accent, c.accent_ink)
    } else {
        (c.card_alt, c.muted)
    };
    ui.add_enabled(
        enabled,
        Button::new(strong(text).color(fg))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(9),
    )
}

/// Compact soft pill button for secondary row actions like "Close".
pub fn subtle_button(ui: &mut Ui, text: &str) -> Response {
    let c = colors(ui);
    ui.add(
        Button::new(RichText::new(text).size(12.0).family(bold()).color(c.ink))
            .fill(c.card_alt)
            .stroke(Stroke::new(1.0, c.line))
            .corner_radius(8)
            .min_size(vec2(56.0, 24.0)),
    )
}

/// Small tinted pill badge for numbers or tags.
pub fn badge(ui: &mut Ui, text: impl Into<String>) -> Response {
    let c = colors(ui);
    Frame::new()
        .fill(c.card_alt)
        .corner_radius(7)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).color(c.muted))
        })
        .response
}

/// A modern metric bar with adaptive health color (accent -> amber -> coral).
pub fn meter(ui: &mut Ui, label: &str, value: &str, percent: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let c = colors(ui);
    let pct = (percent / 100.0).clamp(0.0, 1.0);
    let fill_color = if percent >= 90.0 {
        c.danger
    } else if percent >= 76.0 {
        c.warn
    } else {
        c.accent
    };
    let font_bold = FontId::new(13.5, bold());
    let p = ui.painter();
    p.text(
        rect.left_top(),
        Align2::LEFT_TOP,
        label,
        font_bold.clone(),
        c.ink,
    );
    let (val_font, val_color) = if percent >= 90.0 {
        (font_bold, c.danger)
    } else {
        (FontId::proportional(13.0), c.muted)
    };
    p.text(rect.right_top(), Align2::RIGHT_TOP, value, val_font, val_color);

    let track = egui::Rect::from_min_max(pos2(rect.left(), rect.bottom() - 8.0), rect.right_bottom());
    p.rect_filled(track, 4, c.card_alt);
    p.rect_stroke(track, 4, Stroke::new(0.5, c.line), StrokeKind::Inside);

    let mut fill = track;
    fill.set_width((track.width() * pct).max(8.0));
    p.rect_filled(fill, 4, fill_color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_choice_is_remembered() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Sali").join("theme.txt");
        assert_eq!(read_choice(&file), ThemePreference::System);
        for (choice, _) in CHOICES {
            write_choice(&file, choice).unwrap();
            assert_eq!(read_choice(&file), choice);
        }
    }
}
