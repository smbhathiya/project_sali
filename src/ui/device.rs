//! The Monitor tab.

use super::theme::{self, muted, strong};
use crate::format::bytes;
use crate::monitor::{HISTORY, Load, Snapshot, percent};
use crate::windows;
use eframe::egui::{Align, Label, Layout, Mesh, Sense, Shape, Stroke, Ui, pos2, vec2};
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
    pub fn show(&mut self, ui: &mut Ui, s: &Snapshot) {
        if !s.ready {
            ui.label(muted("Taking the first reading…"));
            return;
        }
        if self
            .checked
            .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.closable = windows::closable_apps();
            self.checked = Some(Instant::now());
        }
        theme::says(ui, &summary(s));
        theme::meter(ui, "Processor", &format!("{:.0}% busy", s.cpu), s.cpu);
        history(ui, &s.cpu_history);
        ui.add_space(4.0);
        let used = format!("{} of {}", bytes(s.memory_used), bytes(s.memory_total));
        theme::meter(ui, "Memory", &used, s.memory_percent());
        for d in s.disks.iter().filter(|d| d.total > 0) {
            ui.add_space(4.0);
            let free = format!("{} free", bytes(d.total.saturating_sub(d.used)));
            let name = format!("Disk {}", d.name);
            theme::meter(ui, &name, &free, percent(d.used, d.total));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(strong("Network"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::quiet(format!(
                    "{}/s down, {}/s up",
                    bytes(s.download),
                    bytes(s.upload)
                )));
            });
        });
        ui.add_space(12.0);
        ui.label(strong("Apps using the most memory"));
        for app in s.apps.iter().take(8) {
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                let name = app.name.trim_end_matches(".exe");
                ui.allocate_ui_with_layout(
                    vec2(150.0, 20.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_width(150.0);
                        ui.add(Label::new(name).truncate());
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.close_button(ui, &app.name);
                    ui.label(theme::quiet(bytes(app.memory)))
                        .on_hover_text(format!("{:.0}% of the processor", app.cpu));
                });
            });
        }
        let note = self.note.lock().unwrap().clone();
        if let Some(note) = note {
            ui.label(strong(note));
        }
    }

    fn close_button(&mut self, ui: &mut Ui, name: &str) {
        if !self.closable.contains(&name.to_lowercase()) {
            ui.add_space(66.0);
            return;
        }
        let asked = self.confirm.as_deref() == Some(name);
        let clicked = if asked {
            theme::filled(ui, "Sure?", true).clicked()
        } else {
            ui.button("Close")
                .on_hover_text("Asks the app to close; it can still offer to save")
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

/// Processor use over the last minute and a half, as a solid shape.
fn history(ui: &mut Ui, values: &[f32]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    let step = rect.width() / (HISTORY - 1) as f32;
    let start = rect.right() - step * values.len().saturating_sub(1) as f32;
    let c = theme::colors(ui);
    let mut shape = Mesh::default();
    for (i, v) in values.iter().enumerate() {
        let x = start + i as f32 * step;
        let y = rect.bottom() - 1.0 - v.clamp(0.0, 100.0) / 100.0 * 44.0;
        shape.colored_vertex(pos2(x, y), c.ink);
        shape.colored_vertex(pos2(x, rect.bottom()), c.ink);
        if i > 0 {
            let n = i as u32 * 2;
            shape.add_triangle(n - 2, n - 1, n);
            shape.add_triangle(n - 1, n, n + 1);
        }
    }
    let p = ui.painter();
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, c.line),
    );
    p.add(Shape::mesh(shape));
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
        // Fairly full, but not enough to call the PC busy.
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
