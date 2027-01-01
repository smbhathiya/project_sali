//! Colours, fonts and the few shared widgets.

use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Margin, Response, RichText, Shadow, Stroke, TextStyle, Theme, ThemePreference, Ui,
    Visuals, containers::menu::MenuButton, vec2,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Black and white only, either way round. Importance is shown with words, weight and
/// filled buttons.
#[derive(Clone, Copy)]
pub struct Colors {
    pub paper: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub line: Color32,
}

const LIGHT: Colors = Colors {
    paper: Color32::WHITE,
    ink: Color32::BLACK,
    muted: Color32::from_gray(0x59),
    line: Color32::from_gray(0xDE),
};
const DARK: Colors = Colors {
    paper: Color32::BLACK,
    ink: Color32::WHITE,
    muted: Color32::from_gray(0xB0),
    line: Color32::from_gray(0x3A),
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

/// Switch now and remember it for next time.
pub fn choose(ctx: &egui::Context, choice: ThemePreference) {
    ctx.set_theme(choice);
    if let Some(file) = settings_file() {
        // Not being able to save only means asking again next time.
        let _ = write_choice(&file, choice);
    }
}

/// The Theme button at the top of the panel.
pub fn menu(ui: &mut Ui) {
    let button = Button::new(strong("Theme").color(colors(ui).muted))
        .frame(false)
        .min_size(vec2(0.0, 28.0));
    MenuButton::from_button(button).ui(ui, |ui| {
        let mut choice = ui.ctx().options(|o| o.theme_preference);
        for (theme, name) in CHOICES {
            if ui.radio_value(&mut choice, theme, name).clicked() {
                choose(ui.ctx(), theme);
                ui.close();
            }
        }
    });
}

/// Sali's own voice, for the sentence at the top of each tab.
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
    v.window_fill = c.paper;
    v.window_stroke = Stroke::new(1.5, c.ink);
    v.popup_shadow = Shadow::NONE;
    v.extreme_bg_color = c.paper;
    v.selection.bg_fill = Color32::from_gray(if dark { 0x58 } else { 0xC8 });
    v.selection.stroke = Stroke::new(1.5, c.ink);
    for (w, line) in [
        (&mut v.widgets.noninteractive, 1.0),
        (&mut v.widgets.inactive, 1.0),
        (&mut v.widgets.hovered, 2.0),
        (&mut v.widgets.active, 2.0),
        (&mut v.widgets.open, 2.0),
    ] {
        w.corner_radius = CornerRadius::same(7);
        w.bg_fill = c.paper;
        w.weak_bg_fill = c.paper;
        w.bg_stroke = Stroke::new(line, c.ink);
        w.fg_stroke = Stroke::new(1.5, c.ink);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke.color = c.line;
    v.widgets.active.weak_bg_fill = c.line;
    v
}

/// What Sali says about this tab.
pub fn says(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(FontId::new(23.0, voice())));
    ui.add_space(8.0);
}

/// A solid block in the opposite theme, for a question that must not be missed.
pub fn urgent<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(colors(ui).ink)
        .corner_radius(10)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            *ui.visuals_mut() = visuals(!ui.visuals().dark_mode);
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

/// Body-size text that steps back.
pub fn quiet(text: impl Into<String>) -> RichText {
    RichText::new(text).weak()
}

pub fn filled(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    let c = colors(ui);
    ui.add_enabled(
        enabled,
        Button::new(strong(text).color(c.paper)).fill(c.ink),
    )
}

/// A label and value above a bar.
pub fn meter(ui: &mut Ui, label: &str, value: &str, percent: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), egui::Sense::hover());
    let c = colors(ui);
    let font = FontId::new(14.0, bold());
    let p = ui.painter();
    p.text(
        rect.left_top(),
        Align2::LEFT_TOP,
        label,
        font.clone(),
        c.ink,
    );
    let (font, color) = if percent >= 90.0 {
        (font, c.ink)
    } else {
        (FontId::proportional(14.0), c.muted)
    };
    p.text(rect.right_top(), Align2::RIGHT_TOP, value, font, color);
    let mut bar = rect;
    bar.min.y = rect.bottom() - 10.0;
    p.rect_filled(bar, 5, c.line);
    bar.set_width((bar.width() * (percent / 100.0).clamp(0.0, 1.0)).max(10.0));
    p.rect_filled(bar, 5, c.ink);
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
