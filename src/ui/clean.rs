//! The Clean tab: interactive cache category cards and safe one-click cleanup.

use super::theme::{self, icon, muted, strong};
use crate::cleaner::{self, CATEGORIES, Cleaner, Tally};
use crate::format::bytes;
use crate::tools::Tools;
use eframe::egui::{Align, Checkbox, Context, Frame, Label, Layout, Margin, ScrollArea, Spinner, Stroke, Ui};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Work {
    busy: Option<&'static str>,
    sizes: Option<BTreeMap<&'static str, Tally>>,
    result: Option<String>,
    /// Bytes that were freed and not counted yet.
    freed: u64,
}

#[derive(Default)]
pub struct Clean {
    work: Arc<Mutex<Work>>,
    chosen: BTreeSet<&'static str>,
    confirm: bool,
}

fn scan(cleaner: &Cleaner) -> BTreeMap<&'static str, Tally> {
    CATEGORIES.iter().map(|c| (c.id, cleaner.scan(c))).collect()
}

fn picture(id: &str) -> char {
    match id {
        "temp" => icon::CLOCK,
        "shaders" => icon::GAME,
        "crashes" => icon::WARNING,
        _ => icon::GLOBE,
    }
}

impl Clean {
    /// What was freed since the last time anybody asked.
    pub fn take_freed(&self) -> u64 {
        std::mem::take(&mut self.work.lock().unwrap().freed)
    }

    fn start(&self, ctx: &Context, tools: &Tools, chosen: Vec<&'static str>) {
        let mut work = self.work.lock().unwrap();
        work.busy = Some(if chosen.is_empty() {
            "Looking for cache files…"
        } else {
            "Cleaning selected caches…"
        });
        let (shared, ctx, tools) = (self.work.clone(), ctx.clone(), tools.clone());
        std::thread::spawn(move || {
            let mut result = None;
            let sizes = Cleaner::for_user().map(|cleaner| {
                if !chosen.is_empty() {
                    let mut total = Tally::default();
                    for c in chosen.iter().filter_map(|id| cleaner::category(id)) {
                        if tools.blocked_by(c).is_none() {
                            let t = cleaner.clean(c);
                            total.bytes += t.bytes;
                            total.skipped += t.skipped;
                        }
                    }
                    let mut text = format!("Freed {}.", bytes(total.bytes));
                    if total.skipped > 0 {
                        text += &format!(" {} files in use were kept.", total.skipped);
                    }
                    shared.lock().unwrap().freed += total.bytes;
                    result = Some(text);
                }
                scan(&cleaner)
            });
            let mut work = shared.lock().unwrap();
            work.busy = None;
            work.sizes = Some(sizes.unwrap_or_default());
            if result.is_some() {
                work.result = result;
            }
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ui: &mut Ui, tools: &Tools) {
        let (busy, sizes, result) = {
            let w = self.work.lock().unwrap();
            (w.busy, w.sizes.clone(), w.result.clone())
        };
        if let Some(busy) = busy {
            theme::says(ui, busy);
            theme::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(Spinner::new().size(18.0));
                    ui.label(muted("Checking temporary folders safely…"));
                });
            });
            return;
        }
        let Some(sizes) = sizes else {
            self.start(ui.ctx(), tools, vec![]);
            return;
        };
        let usable = |id| {
            let size = sizes.get(id).copied().unwrap_or_default();
            let free = cleaner::category(id).is_some_and(|c| tools.blocked_by(c).is_none());
            size.files > 0 && free
        };
        let found: u64 = CATEGORIES
            .iter()
            .filter(|c| usable(c.id))
            .map(|c| sizes[c.id].bytes)
            .sum();
        let col = theme::colors(ui);
        let dot = if found == 0 { col.good } else { col.accent };
        theme::says_status(
            ui,
            dot,
            &match result {
                Some(result) => result,
                None if found == 0 => "Everything is tidy — nothing to clean.".into(),
                None => format!("You can safely free up to {}.", bytes(found)),
            },
        );

        let mut total = 0;
        let list = ScrollArea::vertical()
            .id_salt("caches")
            .max_height((ui.available_height() - 48.0).max(120.0));
        list.auto_shrink(false).show(ui, |ui| {
            for cat in &CATEGORIES {
                let size = sizes.get(cat.id).copied().unwrap_or_default();
                let blocked = tools.blocked_by(cat);
                let ok = usable(cat.id);
                if !ok {
                    self.chosen.remove(cat.id);
                }
                let mut on = self.chosen.contains(cat.id);
                let border = if on {
                    Stroke::new(1.3, col.accent)
                } else {
                    Stroke::new(1.0, col.line)
                };
                Frame::new()
                    .fill(col.card)
                    .stroke(border)
                    .corner_radius(12)
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let ink = if ok { col.accent } else { col.muted };
                            let picture = theme::symbol(picture(cat.id), 17.0).color(ink);
                            ui.add(Label::new(picture).selectable(false));
                            if ui
                                .add_enabled(ok, Checkbox::new(&mut on, strong(cat.name)))
                                .changed()
                            {
                                self.confirm = false;
                                if on {
                                    self.chosen.insert(cat.id);
                                } else {
                                    self.chosen.remove(cat.id);
                                }
                            }
                            if on {
                                total += size.bytes;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if size.files == 0 {
                                    theme::badge(ui, "Empty");
                                } else {
                                    theme::badge(ui, bytes(size.bytes));
                                }
                            });
                        });
                        if size.files > 0 && blocked.is_some() {
                            let browser = cat.name.trim_end_matches(" cache");
                            ui.label(
                                eframe::egui::RichText::new(format!(
                                    "Close {browser} first to clean this cache."
                                ))
                                .small()
                                .color(col.warn),
                            );
                        } else {
                            ui.label(muted(cat.about));
                        }
                    });
                ui.add_space(4.0);
            }
        });

        ui.add_space(4.0);
        let ready = !self.chosen.is_empty();
        ui.horizontal_wrapped(|ui| {
            if self.confirm && ready {
                ui.label(strong(format!("Delete {}?", bytes(total))));
                if theme::filled(ui, icon::DELETE, "Delete", true).clicked() {
                    self.confirm = false;
                    let chosen = std::mem::take(&mut self.chosen).into_iter().collect();
                    self.start(ui.ctx(), tools, chosen);
                }
                if theme::subtle_button(ui, icon::CLOSE, "Cancel").clicked() {
                    self.confirm = false;
                }
            } else {
                let label = if ready {
                    format!("Clean {}", bytes(total))
                } else {
                    "Select caches to clean".into()
                };
                if theme::filled(ui, icon::BROOM, &label, ready).clicked() {
                    self.confirm = true;
                }
                if theme::subtle_button(ui, icon::REFRESH, "Scan again").clicked() {
                    self.work.lock().unwrap().result = None;
                    self.start(ui.ctx(), tools, vec![]);
                }
            }
        });
    }
}
