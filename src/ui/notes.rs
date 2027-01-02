//! The Notes tab: write something down, and be reminded of it if you like.

use super::theme::{self, card, icon, muted, strong};
use crate::clock::{self, DAY, HOUR};
use crate::notes::{LONGEST, Note, Notes, Reminder, Repeat};
use eframe::egui::{
    Align, Button, DragValue, Label, Layout, RichText, ScrollArea, Sense, TextEdit, Ui, vec2,
};

#[derive(Clone, Copy, PartialEq)]
enum When {
    Never,
    Minutes(i64),
    Tomorrow,
    Pick,
}

const WHEN: [(When, &str); 5] = [
    (When::Never, "No"),
    (When::Minutes(10), "10 min"),
    (When::Minutes(60), "1 hour"),
    (When::Tomorrow, "Tomorrow"),
    (When::Pick, "Choose"),
];

const REPEATS: [(Repeat, &str); 3] = [
    (Repeat::Once, "Once"),
    (Repeat::Daily, "Every day"),
    (Repeat::Weekly, "Every week"),
];

/// What is being written.
pub struct Draft {
    editing: Option<u64>,
    /// Its reminder before you changed anything.
    before: Option<Reminder>,
    text: String,
    when: When,
    day: i64,
    hour: i64,
    minute: i64,
    repeat: Repeat,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            editing: None,
            before: None,
            text: String::new(),
            when: When::Never,
            day: 0,
            hour: 9,
            minute: 0,
            repeat: Repeat::Once,
        }
    }
}

enum Pressed {
    Edit(u64),
    Done(u64),
    Delete(u64),
    Undo,
}

impl Draft {
    fn set_time(&mut self, at: i64) {
        self.day = at.div_euclid(DAY);
        self.hour = at.rem_euclid(DAY) / HOUR;
        self.minute = at.rem_euclid(HOUR);
    }

    fn time(&self, now: i64) -> Option<i64> {
        match self.when {
            When::Never => None,
            When::Minutes(m) => Some(now + m),
            When::Tomorrow => Some((now.div_euclid(DAY) + 1) * DAY + 9 * HOUR),
            When::Pick => Some(self.day * DAY + self.hour * HOUR + self.minute),
        }
    }

    /// The reminder to save. An unchanged one stays as it is, also if you put it off or its time
    /// has passed. None if the chosen time has passed.
    fn reminder(&self, now: i64) -> Option<Option<Reminder>> {
        let Some(at) = self.time(now) else {
            return Some(None);
        };
        let same = |r: &Reminder| self.when == When::Pick && r.at == at && r.repeat == self.repeat;
        match self.before.filter(same) {
            Some(before) => Some(Some(before)),
            None => (at > now).then(|| Some(Reminder::new(at, self.repeat))),
        }
    }

    fn edit(note: &Note) -> Self {
        let mut draft = Self {
            editing: Some(note.id),
            before: note.reminder,
            text: note.text.clone(),
            ..Default::default()
        };
        if let Some(r) = note.reminder {
            draft.when = When::Pick;
            draft.repeat = r.repeat;
            draft.set_time(r.at);
        }
        draft
    }

    pub fn show(&mut self, ui: &mut Ui, notes: &mut Notes) {
        let now = clock::now();
        let mut pressed = None;
        ScrollArea::vertical()
            .id_salt("notes")
            .auto_shrink(false)
            .show(ui, |ui| {
                theme::says(ui, &summary(notes, now));
                self.write(ui, notes, now);
                ui.add_space(4.0);
                if let Some(problem) = &notes.problem {
                    ui.label(strong(problem));
                }
                if notes.can_undo() {
                    ui.horizontal(|ui| {
                        ui.label(theme::quiet("Deleted."));
                        if theme::subtle_button(ui, icon::UNDO, "Undo").clicked() {
                            pressed = Some(Pressed::Undo);
                        }
                    });
                }
                for note in notes.sorted() {
                    show_note(ui, note, now, &mut pressed);
                }
            });
        match pressed {
            None => {}
            Some(Pressed::Edit(id)) => {
                if let Some(note) = notes.get(id) {
                    *self = Self::edit(note);
                }
            }
            Some(Pressed::Done(id)) => notes.done(id, now),
            Some(Pressed::Delete(id)) => {
                if self.editing == Some(id) {
                    *self = Self::default();
                }
                notes.delete(id);
            }
            Some(Pressed::Undo) => notes.undo_delete(),
        }
    }

    fn write(&mut self, ui: &mut Ui, notes: &mut Notes, now: i64) {
        card(ui, |ui| {
            ui.add(
                TextEdit::multiline(&mut self.text)
                    .hint_text("Write a note")
                    .char_limit(LONGEST)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            theme::heading(ui, icon::BELL, "Remind me");
            if let Some(when) = theme::choices(ui, self.when, &WHEN) {
                self.when = when;
                if when == When::Pick {
                    self.set_time((now / HOUR + 1) * HOUR);
                }
            }
            if self.when == When::Pick {
                self.pick(ui, now);
            }
            let time = self.time(now);
            if time.is_some()
                && let Some(repeat) = theme::choices(ui, self.repeat, &REPEATS)
            {
                self.repeat = repeat;
            }
            let reminder = self.reminder(now);
            ui.horizontal(|ui| {
                let (picture, text) = match (self.editing, time) {
                    (Some(_), _) => (icon::CHECK, "Save"),
                    (None, Some(_)) => (icon::BELL, "Add reminder"),
                    (None, None) => (icon::ADD, "Add note"),
                };
                let ready = !self.text.trim().is_empty() && reminder.is_some();
                if theme::filled(ui, picture, text, ready).clicked()
                    && let Some(reminder) = reminder
                {
                    notes.put(self.editing, &self.text, reminder);
                    *self = Self::default();
                }
                if self.editing.is_some() && theme::subtle_button(ui, icon::CLOSE, "Cancel").clicked() {
                    *self = Self::default();
                }
                match time {
                    Some(_) if reminder.is_none() => ui.label(strong("That time has passed.")),
                    Some(at) => ui.label(theme::quiet(clock::label(at, now))),
                    None => ui.label(""),
                }
            });
        });
    }

    /// The day with arrows around it, then hours and minutes to drag or type.
    fn pick(&mut self, ui: &mut Ui, now: i64) {
        let today = now.div_euclid(DAY);
        ui.horizontal(|ui| {
            let arrow = |text| Button::new(strong(text).size(15.0)).min_size(vec2(28.0, 26.0));
            let before = ui.add_enabled(self.day > today, arrow("‹"));
            if before.on_hover_text("Day before").clicked() {
                self.day -= 1;
            }
            let day = Label::new(strong(clock::day_label(self.day, today))).sense(Sense::empty());
            ui.add_sized(vec2(100.0, 26.0), day);
            if ui.add(arrow("›")).on_hover_text("Day after").clicked() {
                self.day += 1;
            }
            ui.add_space(6.0);
            let two = |value: f64, _: std::ops::RangeInclusive<usize>| format!("{value:02.0}");
            ui.add(
                DragValue::new(&mut self.hour)
                    .range(0..=23)
                    .speed(0.1)
                    .custom_formatter(two),
            )
            .on_hover_text("Hour: drag, or click and type");
            ui.label(strong(":"));
            ui.add(
                DragValue::new(&mut self.minute)
                    .range(0..=59)
                    .speed(0.2)
                    .custom_formatter(two),
            )
            .on_hover_text("Minute: drag, or click and type");
        });
    }
}

fn summary(notes: &Notes, now: i64) -> String {
    let all = notes.sorted();
    let today = now.div_euclid(DAY);
    let count = all
        .iter()
        .filter(|n| !n.done)
        .filter(|n| n.reminder.is_some_and(|r| r.next.div_euclid(DAY) <= today))
        .count();
    match (all.is_empty(), count) {
        (true, _) => "What should I remember?".into(),
        (_, 0) => "Nothing else for today.".into(),
        (_, 1) => "1 reminder for today.".into(),
        (_, n) => format!("{n} reminders for today."),
    }
}

fn show_note(ui: &mut Ui, note: &Note, now: i64, pressed: &mut Option<Pressed>) {
    let c = theme::colors(ui);
    ui.push_id(note.id, |ui| {
        card(ui, |ui| {
            let text = RichText::new(&note.text).color(if note.done { c.muted } else { c.ink });
            ui.add(Label::new(text).wrap().selectable(true));
            ui.horizontal(|ui| {
                if let Some(r) = note.reminder {
                    let when = clock::label(r.next, now);
                    let repeat = match r.repeat {
                        Repeat::Once => "",
                        Repeat::Daily => ", every day",
                        Repeat::Weekly => ", every week",
                    };
                    if note.done {
                        theme::icon_line(ui, icon::CHECK, c.good, muted("Done"));
                    } else if note.is_due(now) {
                        let text = strong(format!("{when}{repeat}")).size(12.0).color(c.accent);
                        theme::icon_line(ui, icon::BELL, c.accent, text);
                    } else {
                        theme::icon_line(ui, icon::CLOCK, c.muted, muted(format!("{when}{repeat}")));
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if theme::icon_button(ui, icon::DELETE, "Delete").clicked() {
                        *pressed = Some(Pressed::Delete(note.id));
                    }
                    if theme::icon_button(ui, icon::EDIT, "Edit").clicked() {
                        *pressed = Some(Pressed::Edit(note.id));
                    }
                    // A repeating reminder can only be done when its time has come.
                    let once = note.reminder.is_some_and(|r| r.repeat == Repeat::Once);
                    if !note.done
                        && (once || note.is_due(now))
                        && theme::subtle_button(ui, icon::CHECK, "Done").clicked()
                    {
                        *pressed = Some(Pressed::Done(note.id));
                    }
                });
            });
        });
    });
    ui.add_space(2.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_times_are_right() {
        let now = 20_000 * DAY + 22 * HOUR + 5;
        let mut d = Draft::default();
        assert_eq!(d.time(now), None);
        d.when = When::Minutes(10);
        assert_eq!(clock::label(d.time(now).unwrap(), now), "Today 22:15");
        d.when = When::Tomorrow;
        assert_eq!(clock::label(d.time(now).unwrap(), now), "Tomorrow 09:00");
        let note = Note {
            id: 3,
            text: "x".into(),
            reminder: Some(Reminder::new(now + 2 * DAY, Repeat::Weekly)),
            done: false,
        };
        let d = Draft::edit(&note);
        assert_eq!(d.time(now), Some(now + 2 * DAY));
        assert!(d.repeat == Repeat::Weekly && d.editing == Some(3));
        // Its time has passed, but you only correct the words.
        let late = now + 3 * DAY;
        assert_eq!(d.reminder(late), Some(note.reminder));
        let d = Draft { minute: d.minute + 1, ..d };
        assert_eq!(d.reminder(late), None);
        assert_eq!(Draft::default().reminder(late), Some(None));
    }
}
