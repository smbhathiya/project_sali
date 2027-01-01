//! The Clean tab.

use super::theme::{self, muted, strong};
use crate::cleaner::{self, CATEGORIES, Cleaner, Tally};
use crate::format::bytes;
use crate::tools::Tools;
use eframe::egui::{Align, Checkbox, Context, Layout, ScrollArea, Spinner, Ui};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Work {
    busy: Option<&'static str>,
    sizes: Option<BTreeMap<&'static str, Tally>>,
    result: Option<String>,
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

impl Clean {
    fn start(&self, ctx: &Context, tools: &Tools, chosen: Vec<&'static str>) {
        let mut work = self.work.lock().unwrap();
        work.busy = Some(if chosen.is_empty() {
            "Looking for cache files…"
        } else {
            "Cleaning…"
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
                        text += &format!(" {} files are in use and were kept.", total.skipped);
                    }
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
            ui.add(Spinner::new().size(20.0));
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
        theme::says(
            ui,
            &match result {
                Some(result) => result,
                None if found == 0 => "There's nothing to clean right now.".into(),
                None => format!("You can free up to {}.", bytes(found)),
            },
        );
        let mut total = 0;
        let list = ScrollArea::vertical()
            .id_salt("caches")
            .max_height(ui.available_height() - 48.0);
        list.auto_shrink(false).show(ui, |ui| {
            for c in &CATEGORIES {
                let size = sizes.get(c.id).copied().unwrap_or_default();
                let blocked = tools.blocked_by(c);
                let usable = usable(c.id);
                if !usable {
                    self.chosen.remove(c.id);
                }
                ui.horizontal(|ui| {
                    let mut on = self.chosen.contains(c.id);
                    if ui
                        .add_enabled(usable, Checkbox::new(&mut on, strong(c.name)))
                        .changed()
                    {
                        self.confirm = false;
                        if on {
                            self.chosen.insert(c.id)
                        } else {
                            self.chosen.remove(c.id)
                        };
                    }
                    if on {
                        total += size.bytes;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(12.0);
                        if size.files == 0 {
                            ui.label(theme::quiet("Empty"));
                        } else {
                            ui.label(bytes(size.bytes));
                        }
                    });
                });
                if size.files > 0 && blocked.is_some() {
                    let browser = c.name.trim_end_matches(" cache");
                    ui.label(muted(format!("Close {browser} to clean this.")));
                } else {
                    ui.label(muted(c.about));
                }
                ui.add_space(8.0);
            }
        });
        let ready = !self.chosen.is_empty();
        ui.horizontal_wrapped(|ui| {
            if self.confirm && ready {
                ui.label(format!("Delete {} for good?", bytes(total)));
                if theme::filled(ui, "Delete", true).clicked() {
                    self.confirm = false;
                    let chosen = std::mem::take(&mut self.chosen).into_iter().collect();
                    self.start(ui.ctx(), tools, chosen);
                }
                if ui.button("Keep").clicked() {
                    self.confirm = false;
                }
            } else {
                let label = if ready {
                    format!("Clean {}", bytes(total))
                } else {
                    "Clean".into()
                };
                if theme::filled(ui, &label, ready).clicked() {
                    self.confirm = true;
                }
                if ui.button("Scan again").clicked() {
                    self.work.lock().unwrap().result = None;
                    self.start(ui.ctx(), tools, vec![]);
                }
            }
        });
    }
}
