//! The liquid-glass palette, typography and shared UI components. Cards are see-through, so the
//! moving colour of the panel (`glass.rs`) shows behind them.

use eframe::egui::style::ScrollStyle;
use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Label, Margin, Response, RichText, Sense, Shadow, Stroke, StrokeKind, TextStyle, Theme,
    ThemePreference, Ui, Vec2, Visuals, pos2, vec2,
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
    paper: Color32::from_rgb(0xF3, 0xF7, 0xFB),
    card: Color32::from_rgba_premultiplied(158, 158, 158, 158),
    card_alt: Color32::from_rgba_premultiplied(3, 7, 12, 22),
    ink: Color32::from_rgb(0x12, 0x1C, 0x28),
    muted: Color32::from_rgb(0x4A, 0x57, 0x66),
    line: Color32::from_rgba_premultiplied(6, 12, 20, 38),
    accent: Color32::from_rgb(0x08, 0x6E, 0x99),
    accent_ink: Color32::WHITE,
    accent_soft: Color32::from_rgba_premultiplied(1, 18, 25, 42),
    good: Color32::from_rgb(0x14, 0x86, 0x58),
    warn: Color32::from_rgb(0xB8, 0x6A, 0x0C),
    danger: Color32::from_rgb(0xC4, 0x30, 0x3C),
};

const DARK: Colors = Colors {
    paper: Color32::from_rgb(0x10, 0x14, 0x1D),
    card: Color32::from_rgba_premultiplied(17, 18, 20, 20),
    card_alt: Color32::from_rgba_premultiplied(24, 26, 29, 29),
    ink: Color32::from_rgb(0xF1, 0xF6, 0xFB),
    muted: Color32::from_rgb(0xA6, 0xB2, 0xC2),
    line: Color32::from_rgba_premultiplied(36, 42, 48, 48),
    accent: Color32::from_rgb(0x62, 0xD2, 0xF5),
    accent_ink: Color32::from_rgb(0x06, 0x20, 0x2C),
    accent_soft: Color32::from_rgba_premultiplied(18, 40, 46, 48),
    good: Color32::from_rgb(0x5C, 0xE6, 0xB0),
    warn: Color32::from_rgb(0xF8, 0xB8, 0x5A),
    danger: Color32::from_rgb(0xFF, 0x7A, 0x80),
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

/// The icon of each theme, in the order of `CHOICES`.
pub const CHOICE_ICONS: [char; 3] = [icon::SUN, icon::MOON, icon::PC];

/// A row of capsules of which one is chosen. Returns a newly pressed one.
pub fn choices<T: Copy + PartialEq>(ui: &mut Ui, now: T, all: &[(T, &str)]) -> Option<T> {
    icon_choices(ui, now, all, &[])
}

/// The same, with an icon in front of each name.
pub fn icon_choices<T: Copy + PartialEq>(
    ui: &mut Ui,
    now: T,
    all: &[(T, &str)],
    icons: &[char],
) -> Option<T> {
    let c = colors(ui);
    let mut pressed = None;
    Frame::new()
        .fill(c.card_alt)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(17)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding.x = 7.0;
                for (i, (value, name)) in all.iter().enumerate() {
                    let on = *value == now;
                    let (fill, ink) = if on {
                        (c.accent, c.accent_ink)
                    } else {
                        (Color32::TRANSPARENT, c.muted)
                    };
                    let words = strong(*name).size(12.5).color(ink);
                    let button = match icons.get(i) {
                        Some(icon) => {
                            Button::selectable(on, (symbol(*icon, 13.0).color(ink), words))
                        }
                        None => Button::selectable(on, words),
                    };
                    let button = button
                        .fill(fill)
                        .stroke(Stroke::NONE)
                        .corner_radius(14)
                        .min_size(vec2(36.0, 27.0));
                    let response = ui.add(button);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, *name)
                    });
                    if response.clicked() && !on {
                        pressed = Some(*value);
                    }
                }
            });
        });
    pressed
}

/// Pictures from the icon font that comes with Windows 10 and 11.
pub mod icon {
    pub const MONITOR: char = '\u{E9D9}';
    pub const BROOM: char = '\u{EA99}';
    pub const ROBOT: char = '\u{E99A}';
    pub const PEOPLE: char = '\u{E716}';
    pub const NOTE: char = '\u{E70B}';
    pub const GEAR: char = '\u{E713}';
    pub const CLOSE: char = '\u{E711}';
    pub const CHAT: char = '\u{E8BD}';
    pub const SEND: char = '\u{E724}';
    pub const ATTACH: char = '\u{E723}';
    pub const BACK: char = '\u{E72B}';
    pub const ADD: char = '\u{E710}';
    pub const DELETE: char = '\u{E74D}';
    pub const EDIT: char = '\u{E70F}';
    pub const CHECK: char = '\u{E73E}';
    pub const BELL: char = '\u{EA8F}';
    pub const CLOCK: char = '\u{E823}';
    pub const OPEN_FOLDER: char = '\u{E838}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const UPLOAD: char = '\u{E898}';
    pub const SHIELD: char = '\u{EA18}';
    pub const BLOCK: char = '\u{E8F8}';
    pub const REFRESH: char = '\u{E72C}';
    pub const PAGE: char = '\u{E7C3}';
    pub const PHOTO: char = '\u{EB9F}';
    pub const VIDEO: char = '\u{E714}';
    pub const MUSIC: char = '\u{EC4F}';
    pub const ZIP: char = '\u{F012}';
    pub const APP: char = '\u{ECAA}';
    pub const CHIP: char = '\u{E950}';
    pub const MEMORY: char = '\u{E964}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const STOP: char = '\u{E71A}';
    pub const UNDO: char = '\u{E7A7}';
    pub const GROUP: char = '\u{E902}';
    pub const LOCK: char = '\u{E72E}';
    pub const COLOR: char = '\u{E790}';
    pub const PERSON: char = '\u{E77B}';
    pub const CAMERA: char = '\u{E722}';
    pub const HEART: char = '\u{EB51}';
    pub const STAR: char = '\u{E735}';
    pub const GAME: char = '\u{E7FC}';
    pub const PC: char = '\u{E7F4}';
    pub const SMILE: char = '\u{E76E}';
    pub const PLANE: char = '\u{E709}';
    pub const CUP: char = '\u{EC32}';
    pub const CAR: char = '\u{E804}';
    pub const SUN: char = '\u{E706}';
    pub const MOON: char = '\u{E708}';
    pub const GLOBE: char = '\u{E774}';
    pub const BOLT: char = '\u{E945}';
    pub const STUDY: char = '\u{E7BE}';
    pub const WARNING: char = '\u{E7BA}';
    pub const MIC: char = '\u{E720}';
    pub const SPEAKER: char = '\u{E767}';
    pub const COPY: char = '\u{E8C8}';
    pub const POWER: char = '\u{E7E8}';
    pub const TOOLS: char = '\u{E90F}';
    pub const PASTE: char = '\u{E77F}';
    pub const TIMER: char = '\u{E916}';
    pub const CALENDAR: char = '\u{E787}';
    pub const SEARCH: char = '\u{E721}';
    pub const PLAY: char = '\u{E768}';
}

/// Bars that move with a voice. `level` goes from 0 to 1.
pub fn wave(painter: &egui::Painter, center: egui::Pos2, size: Vec2, level: f32, now: f64, color: Color32) {
    const BARS: usize = 5;
    let step = size.x / BARS as f32;
    for i in 0..BARS {
        let place = i as f32 - (BARS / 2) as f32;
        let tall = [0.55, 0.85, 1.0, 0.75, 0.5][i];
        let swing = (now * 9.0 + i as f64 * 1.9).sin() as f32 * 0.5 + 0.5;
        // Quiet, they only breathe.
        let part = 0.2 + 0.08 * swing + level * tall * (0.45 + 0.5 * swing);
        let bar = vec2(step * 0.55, size.y * part.min(1.0));
        let bar = egui::Rect::from_center_size(center + vec2(place * step, 0.0), bar);
        painter.rect_filled(bar, bar.width() * 0.5, color);
    }
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icon".into()))
}

pub fn symbol(icon: char, size: f32) -> RichText {
    RichText::new(icon).font(icon_font(size))
}

/// The title of a card, with its icon.
pub fn heading(ui: &mut Ui, icon: char, text: &str) {
    let c = colors(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        ui.add(Label::new(symbol(icon, 15.0).color(c.accent)).selectable(false));
        ui.label(strong(text));
    });
}

/// A small line with an icon in front.
pub fn icon_line(ui: &mut Ui, icon: char, color: Color32, text: RichText) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add(Label::new(symbol(icon, 12.0).color(color)).selectable(false));
        ui.add(Label::new(text).wrap());
    });
}

/// Asks before something is deleted. Gives the answer once there is one.
pub fn sure(ui: &mut Ui, question: &str, detail: &str, yes: &str) -> Option<bool> {
    let answer = urgent(ui, |ui| {
        ui.label(strong(question).size(15.0));
        ui.label(muted(detail));
        ui.horizontal(|ui| {
            let yes = filled(ui, icon::DELETE, yes, true).clicked();
            let no = subtle_button(ui, icon::CLOSE, "Cancel").clicked();
            (yes || no).then_some(yes)
        })
        .inner
    });
    ui.add_space(6.0);
    answer
}

/// A small button with only an icon and no frame, for use under a message.
pub fn tiny_button(ui: &mut Ui, icon: char, tip: &str) -> Response {
    let c = colors(ui);
    let response = ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(0.0, 0.0);
        let picture = symbol(icon, 12.0).color(c.muted);
        ui.add(
            Button::new(picture)
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .corner_radius(8)
                .min_size(vec2(24.0, 24.0)),
        )
    });
    let response = response.inner;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    response.on_hover_text(tip)
}

/// A round button with only an icon. `tip` says what it does, also to screen readers.
pub fn icon_button(ui: &mut Ui, icon: char, tip: &str) -> Response {
    let c = colors(ui);
    let response = ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(0.0, 0.0);
        ui.add(
            Button::new(symbol(icon, 13.0).color(c.ink))
                .fill(c.card_alt)
                .stroke(Stroke::new(1.0, c.line))
                .corner_radius(14)
                .min_size(vec2(28.0, 28.0)),
        )
    });
    let response = response.inner;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    response.on_hover_text(tip)
}

/// One place in the main navigation: an icon above its name, and a count if there is news.
pub fn place(ui: &mut Ui, icon: char, name: &str, on: bool, count: usize) -> Response {
    let c = colors(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(50.0, 44.0), Sense::click());
    let (fill, ink) = match (on, response.hovered()) {
        (true, _) => (c.accent, c.accent_ink),
        (_, true) => (c.card_alt, c.ink),
        _ => (Color32::TRANSPARENT, c.muted),
    };
    let p = ui.painter();
    p.rect_filled(rect, 14, fill);
    if response.has_focus() {
        p.rect_stroke(rect, 14, Stroke::new(1.5, c.ink), StrokeKind::Inside);
    }
    let middle = rect.center_top() + vec2(0.0, 15.0);
    p.text(middle, Align2::CENTER_CENTER, icon, icon_font(17.0), ink);
    let under = rect.center_bottom() - vec2(0.0, 10.0);
    let font = FontId::new(10.5, bold());
    p.text(under, Align2::CENTER_CENTER, name, font, ink);
    if count > 0 {
        let at = middle + vec2(12.0, -6.0);
        p.circle(at, 8.0, c.danger, Stroke::new(1.5, c.paper));
        let text = count.min(99).to_string();
        let font = FontId::new(10.0, bold());
        p.text(at, Align2::CENTER_CENTER, text, font, c.paper);
    }
    response.widget_info(|| {
        let text = match count {
            0 => name.to_string(),
            n => format!("{name}, {n} new"),
        };
        egui::WidgetInfo::selected(egui::Role::Tab, true, on, text)
    });
    response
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
    // Sinhala letters, among others. Windows 11 has one file, Windows 10 another.
    let sinhala = ["Nirmala.ttc", "Nirmala.ttf"];
    let found = sinhala.into_iter().find_map(|f| std::fs::read(format!("{dir}\\Fonts\\{f}")).ok());
    let mut fallback = fonts.families[&FontFamily::Proportional].clone();
    if let Some(data) = found {
        fonts
            .font_data
            .insert("sinhala".into(), Arc::new(FontData::from_owned(data)));
        fallback.push("sinhala".into());
    }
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
    // Windows 11 has the first one, Windows 10 the second.
    let mut names = fallback;
    let found = ["SegoeIcons.ttf", "segmdl2.ttf"]
        .into_iter()
        .find_map(|file| Some((file, std::fs::read(format!("{dir}\\Fonts\\{file}")).ok()?)));
    if let Some((file, data)) = found {
        let data = Arc::new(FontData::from_owned(data));
        fonts.font_data.insert(file.into(), data);
        names.insert(0, file.into());
    }
    fonts
        .families
        .insert(FontFamily::Name("icon".into()), names);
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
        // No bar beside a list: only a thin line over its edge while the mouse is on the list.
        let mut scroll = ScrollStyle::floating();
        scroll.bar_width = 5.0;
        scroll.floating_width = 2.5;
        scroll.active_background_opacity = 0.0;
        scroll.interact_background_opacity = 0.0;
        scroll.active_handle_opacity = 0.22;
        scroll.interact_handle_opacity = 0.5;
        s.spacing.scroll = scroll;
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

    v.widgets.inactive.corner_radius = CornerRadius::same(13);
    v.widgets.inactive.bg_fill = c.card_alt;
    v.widgets.inactive.weak_bg_fill = c.card_alt;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, c.line);
    v.widgets.inactive.fg_stroke = Stroke::new(1.5, c.ink);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.corner_radius = CornerRadius::same(13);
    v.widgets.hovered.bg_fill = c.card_alt;
    v.widgets.hovered.weak_bg_fill = c.card_alt;
    v.widgets.hovered.bg_stroke = Stroke::new(1.2, c.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, c.ink);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.corner_radius = CornerRadius::same(13);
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
        .corner_radius(18)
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
        .corner_radius(18)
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
        .corner_radius(18)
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

/// The main button of a view.
pub fn filled(
    ui: &mut Ui,
    icon: impl Into<Option<char>>,
    text: &str,
    enabled: bool,
) -> Response {
    let c = colors(ui);
    let (fill, fg) = if enabled {
        (c.accent, c.accent_ink)
    } else {
        (c.card_alt, c.muted)
    };
    let words = strong(text).color(fg);
    let button = match icon.into() {
        Some(icon) => Button::new((symbol(icon, 13.0).color(fg), words)),
        None => Button::new(words),
    };
    let button = button
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(14);
    let response = ui.add_enabled(enabled, button);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    response
}

/// An on/off switch. `name` is for screen readers.
pub fn switch(ui: &mut Ui, on: bool, name: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(44.0, 24.0), egui::Sense::click());
    let c = colors(ui);
    let how = ui.ctx().animate_bool_responsive(response.id, on);
    let p = ui.painter();
    p.rect_filled(rect, 12, c.card.lerp_to_gamma(c.good, how));
    let line = if response.hovered() || response.has_focus() {
        c.ink
    } else {
        c.muted.lerp_to_gamma(c.good, how)
    };
    p.rect_stroke(rect, 12, Stroke::new(1.0, line), egui::StrokeKind::Inside);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, how);
    let knob = c.muted.lerp_to_gamma(Color32::WHITE, how);
    p.circle_filled(egui::pos2(x, rect.center().y), 8.0, knob);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, on, name));
    response
}

/// Compact soft pill button for secondary actions like "Close".
pub fn subtle_button(ui: &mut Ui, icon: char, text: &str) -> Response {
    let c = colors(ui);
    let words = RichText::new(text).size(12.0).family(bold()).color(c.ink);
    let response = ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 9.0;
        ui.add(
            Button::new((symbol(icon, 11.5).color(c.ink), words))
                .fill(c.card_alt)
                .stroke(Stroke::new(1.0, c.line))
                .corner_radius(12)
                .min_size(vec2(0.0, 26.0)),
        )
    });
    let response = response.inner;
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    response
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
pub fn meter(ui: &mut Ui, icon: char, label: &str, value: &str, percent: f32) {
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
    let middle = rect.left_top() + vec2(8.0, 9.5);
    p.text(
        middle,
        Align2::CENTER_CENTER,
        icon,
        icon_font(15.0),
        c.accent,
    );
    p.text(
        rect.left_top() + vec2(24.0, 0.0),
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
    p.text(
        rect.right_top(),
        Align2::RIGHT_TOP,
        value,
        val_font,
        val_color,
    );

    let track =
        egui::Rect::from_min_max(pos2(rect.left(), rect.bottom() - 8.0), rect.right_bottom());
    p.rect_filled(track, 4, c.card_alt);
    p.rect_stroke(track, 4, Stroke::new(0.5, c.line), StrokeKind::Inside);

    let mut fill = track;
    fill.set_width((track.width() * pct).max(8.0));
    if fill_color != c.accent {
        p.rect_filled(fill, 4, fill_color);
        return;
    }
    // The pill's colours, flowing from mint to iris.
    let [from, to] = if ui.visuals().dark_mode {
        [
            Color32::from_rgb(0x5C, 0xE6, 0xB8),
            Color32::from_rgb(0x94, 0x84, 0xFA),
        ]
    } else {
        [
            Color32::from_rgb(0x16, 0xA5, 0x8A),
            Color32::from_rgb(0x6A, 0x58, 0xE0),
        ]
    };
    let end = from.lerp_to_gamma(to, pct);
    let middle = fill.shrink2(vec2(4.0, 0.0));
    p.circle_filled(middle.left_center(), 4.0, from);
    p.circle_filled(middle.right_center(), 4.0, end);
    let mut mesh = egui::Mesh::default();
    for (x, color) in [(middle.left(), from), (middle.right(), end)] {
        mesh.colored_vertex(pos2(x, fill.top()), color);
        mesh.colored_vertex(pos2(x, fill.bottom()), color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    p.add(mesh);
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
