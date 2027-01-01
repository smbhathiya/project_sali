//! The Monitor tab.

use super::theme::{self, LINE, TEXT, card, muted, strong};
use crate::format::bytes;
use crate::monitor::{HISTORY, Snapshot, percent};
use crate::windows;
use eframe::egui::{Align, Label, Layout, Sense, Shape, Stroke, Ui, pos2, vec2};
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
        card(ui, |ui| {
            theme::meter(ui, "CPU", &format!("{:.0}%", s.cpu), s.cpu);
            history(ui, &s.cpu_history);
        });
        card(ui, |ui| {
            let used = format!("{} of {}", bytes(s.memory_used), bytes(s.memory_total));
            theme::meter(ui, "Memory", &used, s.memory_percent());
            for d in s.disks.iter().filter(|d| d.total > 0) {
                let free = format!("{} free", bytes(d.total - d.used));
                theme::meter(
                    ui,
                    &format!("Disk {}", d.name),
                    &free,
                    percent(d.used, d.total),
                );
            }
        });
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(strong("Network"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = format!("Down {}/s   Up {}/s", bytes(s.download), bytes(s.upload));
                    ui.label(muted(text));
                });
            });
        });
        card(ui, |ui| {
            ui.label(strong("Using the most memory"));
            for app in s.apps.iter().take(8) {
                ui.horizontal(|ui| {
                    ui.set_min_height(26.0);
                    let name = app.name.trim_end_matches(".exe");
                    ui.allocate_ui_with_layout(
                        vec2(120.0, 20.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_min_width(120.0);
                            ui.add(Label::new(name).truncate());
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.close_button(ui, &app.name);
                        ui.label(muted(format!(
                            "{}  ·  {:.0}% CPU",
                            bytes(app.memory),
                            app.cpu
                        )));
                    });
                });
            }
            let note = self.note.lock().unwrap().clone();
            if let Some(note) = note {
                ui.label(muted(note));
            }
        });
    }

    fn close_button(&mut self, ui: &mut Ui, name: &str) {
        if !self.closable.contains(&name.to_lowercase()) {
            ui.add_space(64.0);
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

/// CPU over the last minute and a half.
fn history(ui: &mut Ui, values: &[f32]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let p = ui.painter();
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, LINE),
    );
    let step = rect.width() / (HISTORY - 1) as f32;
    let start = rect.right() - step * values.len().saturating_sub(1) as f32;
    let points = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            pos2(
                start + i as f32 * step,
                rect.bottom() - v.clamp(0.0, 100.0) / 100.0 * 42.0,
            )
        })
        .collect();
    p.add(Shape::line(points, Stroke::new(1.8, TEXT)));
}
