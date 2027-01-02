//! The Monitor tab: live system health cards, smooth CPU sparkline and top memory apps.

use super::boost::Boost;
use super::theme::{self, bold, icon, muted};
use crate::format::bytes;
use crate::monitor::{HISTORY, Load, Snapshot, percent};
use crate::windows;
use eframe::egui::{
    Align, Color32, FontId, Label, Layout, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2,
};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Device {
    closable: BTreeSet<String>,
    checked: Option<Instant>,
    /// The app whose Close button was pressed once.
    confirm: Option<String>,
    note: Arc<Mutex<Option<String>>>,
}

impl Device {
    pub fn show(&mut self, ui: &mut Ui, s: &Snapshot, boost: &Boost) {
        if !s.ready {
            theme::card(ui, |ui| {
                ui.label(muted("Taking the first device reading…"));
            });
            return;
        }
        if self
            .checked
            .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.closable = windows::closable_apps();
            self.checked = Some(Instant::now());
        }
        let c = theme::colors(ui);
        let status_dot = match s.load() {
            Load::Calm => c.good,
            Load::Busy => c.warn,
            Load::Strained => c.danger,
        };
        theme::says_status(ui, status_dot, &summary(s));

        // Processor + smooth gradient sparkline card
        theme::card(ui, |ui| {
            theme::meter(ui, icon::CHIP, "Processor", &format!("{:.0}% busy", s.cpu), s.cpu);
            ui.add_space(4.0);
            history(ui, &s.cpu_history);
            if let Some(busy) = s.sensors.graphics {
                ui.add_space(8.0);
                theme::meter(ui, icon::GAME, "Graphics", &format!("{busy:.0}% busy"), busy);
            }
            if let Some(heat) = s.sensors.heat {
                ui.add_space(4.0);
                theme::meter(ui, icon::SUN, "Temperature", &format!("{heat:.0} °C"), heat);
            }
        });
        ui.add_space(4.0);

        // Memory, Disk & Network card
        theme::card(ui, |ui| {
            let used = format!("{} / {}", bytes(s.memory_used), bytes(s.memory_total));
            theme::meter(ui, icon::MEMORY, "Memory", &used, s.memory_percent());
            ui.add_space(4.0);
            boost.show(ui, s.biggest());
            for d in s.disks.iter().filter(|d| d.total > 0) {
                ui.add_space(4.0);
                let free = format!("{} free", bytes(d.total.saturating_sub(d.used)));
                let name = format!("Disk {}", d.name);
                theme::meter(ui, icon::DISK, &name, &free, percent(d.used, d.total));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                theme::heading(ui, icon::NETWORK, "Network");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::badge(ui, format!("↑ {}/s", bytes(s.upload)));
                    theme::badge(ui, format!("↓ {}/s", bytes(s.download)));
                });
            });
        });
        ui.add_space(4.0);

        // Top memory apps card
        let max_mem = s.apps.first().map_or(1, |a| a.memory.max(1)) as f32;
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                theme::heading(ui, icon::APP, "Top apps by memory");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(muted("Hover size for CPU"));
                });
            });
            ui.add_space(4.0);
            for (idx, app) in s.apps.iter().take(7).enumerate() {
                if idx > 0 {
                    let y = ui.cursor().top();
                    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(0.6, c.line));
                    ui.add_space(2.0);
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    let name = app.name.trim_end_matches(".exe");
                    let share = (app.memory as f32 / max_mem).clamp(0.06, 1.0);
                    ui.allocate_ui_with_layout(
                        vec2(146.0, 24.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_width(146.0);
                            ui.add(Label::new(RichText_app(name, c.ink)).truncate());
                            let (bar, _) =
                                ui.allocate_exact_size(vec2(128.0 * share, 3.0), Sense::hover());
                            let bar_col = Color32::from_rgba_unmultiplied(
                                c.accent.r(),
                                c.accent.g(),
                                c.accent.b(),
                                150,
                            );
                            ui.painter().rect_filled(bar, 2, bar_col);
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.close_button(ui, &app.name);
                        ui.label(theme::quiet(bytes(app.memory)))
                            .on_hover_text(format!("{:.1}% processor", app.cpu));
                    });
                });
            }
        });

        let note = self.note.lock().unwrap().clone();
        if let Some(note) = note {
            ui.add_space(4.0);
            theme::badge(ui, note);
        }
    }

    fn close_button(&mut self, ui: &mut Ui, name: &str) {
        if !self.closable.contains(&name.to_lowercase()) {
            ui.add_space(60.0);
            return;
        }
        let asked = self.confirm.as_deref() == Some(name);
        let clicked = if asked {
            theme::filled(ui, icon::CHECK, "Sure?", true).clicked()
        } else {
            theme::subtle_button(ui, icon::CLOSE, "Close")
                .on_hover_text("Politely asks the app to close so you can save work")
                .clicked()
        };
        if !clicked {
            return;
        }
        if !asked {
            self.confirm = Some(name.into());
            return;
        }
        self.confirm = None;
        *self.note.lock().unwrap() = Some(format!("Closing {name}…"));
        let (note, name, ctx) = (self.note.clone(), name.to_string(), ui.ctx().clone());
        std::thread::spawn(move || {
            let result = windows::close_app(&name).unwrap_or_else(|e| e);
            *note.lock().unwrap() = Some(result);
            ctx.request_repaint();
        });
    }
}

#[allow(non_snake_case)]
fn RichText_app(name: &str, color: Color32) -> eframe::egui::RichText {
    eframe::egui::RichText::new(name)
        .font(FontId::new(13.0, bold()))
        .color(color)
}

/// One sentence on how the PC is doing, and why.
fn summary(s: &Snapshot) -> String {
    let state = match s.load() {
        Load::Calm => "Your PC is running well.",
        Load::Busy => "Your PC is busy.",
        Load::Strained => "Your PC is struggling.",
    };
    let full = s.disks.iter().find(|d| percent(d.used, d.total) >= 90.0);
    let calm = s.load() == Load::Calm;
    let why = if !calm && s.memory_percent() >= 80.0 {
        let app = s.apps.first().map(|a| a.name.trim_end_matches(".exe"));
        match app {
            Some(app) => format!("Memory is filling up, and {app} uses the most."),
            None => "Memory is filling up.".into(),
        }
    } else if !calm && s.cpu >= 50.0 {
        "The processor is working hard.".into()
    } else if let Some(d) = full {
        format!("Disk {} is almost full.", d.name)
    } else {
        return state.into();
    };
    format!("{state} {why}")
}

/// Smooth translucent gradient area sparkline for the last 90 seconds of CPU activity.
fn history(ui: &mut Ui, values: &[f32]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let c = theme::colors(ui);
    let p = ui.painter();

    let bg = Rect::from_min_max(rect.min, rect.max);
    p.rect_filled(bg, 8, c.card_alt);

    // Subtle 50% dashed/hairline reference line
    let mid_y = rect.center().y;
    p.hline(rect.shrink2(vec2(4.0, 0.0)).x_range(), mid_y, Stroke::new(0.6, c.line));

    if values.len() < 2 {
        return;
    }
    let inner = rect.shrink2(vec2(3.0, 4.0));
    let step = inner.width() / (HISTORY - 1) as f32;
    let start = inner.right() - step * (values.len() - 1) as f32;

    let top_col = Color32::from_rgba_unmultiplied(c.accent.r(), c.accent.g(), c.accent.b(), 88);
    let bot_col = Color32::from_rgba_unmultiplied(c.accent.r(), c.accent.g(), c.accent.b(), 6);

    let mut mesh = Mesh::default();
    let mut line_pts: Vec<Pos2> = Vec::with_capacity(values.len());
    for (i, v) in values.iter().enumerate() {
        let x = start + i as f32 * step;
        let y = inner.bottom() - v.clamp(0.0, 100.0) / 100.0 * inner.height();
        let pt = pos2(x, y);
        line_pts.push(pt);
        mesh.colored_vertex(pt, top_col);
        mesh.colored_vertex(pos2(x, inner.bottom()), bot_col);
        if i > 0 {
            let n = i as u32 * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(Shape::mesh(mesh));
    p.add(Shape::line(line_pts, Stroke::new(1.8, c.accent)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::DiskUse;

    #[test]
    fn summary_names_the_cause() {
        let mut s = Snapshot {
            memory_used: 4,
            memory_total: 10,
            ..Default::default()
        };
        assert_eq!(summary(&s), "Your PC is running well.");
        s.memory_used = 81;
        s.memory_total = 100;
        assert_eq!(summary(&s), "Your PC is running well.");
        s.disks.push(DiskUse {
            name: "C:".into(),
            used: 95,
            total: 100,
        });
        assert!(summary(&s).ends_with("Disk C: is almost full."));
        s.memory_used = 90;
        assert!(summary(&s).ends_with("Memory is filling up."));
    }
}
