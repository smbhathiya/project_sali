//! Notes, some of which remind you at a set time. They are saved encrypted, like the chats.

use crate::clock::DAY;
use crate::vault;
use crate::whisper::Speech;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const LONGEST: usize = 2000;
pub const SNOOZE: i64 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Repeat {
    Once,
    Daily,
    Weekly,
}

impl Repeat {
    fn days(self) -> Option<i64> {
        match self {
            Repeat::Once => None,
            Repeat::Daily => Some(1),
            Repeat::Weekly => Some(7),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Reminder {
    /// The time that was chosen, which repeats count from.
    pub at: i64,
    /// When to remind next: later than `at` after a snooze.
    pub next: i64,
    pub repeat: Repeat,
}

impl Reminder {
    pub fn new(at: i64, repeat: Repeat) -> Self {
        Self {
            at,
            next: at,
            repeat,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub text: String,
    pub reminder: Option<Reminder>,
    pub done: bool,
}

impl Note {
    pub fn is_due(&self, now: i64) -> bool {
        !self.done && self.reminder.is_some_and(|r| r.next <= now)
    }
}

/// Which pop-ups you want, besides reminders.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Alerts {
    pub messages: bool,
    pub warnings: bool,
    pub sound: bool,
    /// Sali reads every answer from Claude aloud, not only answers to spoken questions.
    #[serde(default)]
    pub aloud: bool,
    /// After a spoken question, listen for the next one.
    #[serde(default = "yes")]
    pub keep_listening: bool,
    #[serde(default)]
    pub speech: Speech,
    /// Listen for "Hey" and her name all the time.
    #[serde(default)]
    pub wake_word: bool,
    /// Remember copied text while Sali runs.
    #[serde(default)]
    pub clipboard: bool,
    /// Speak with the natural voice, and with which one.
    #[serde(default = "yes")]
    pub natural: bool,
    #[serde(default = "first_voice")]
    pub speaker: i32,
    /// Sali was added to the apps that start with Windows. It happens once; then it is up to you.
    #[serde(default)]
    pub startup: bool,
    /// Free memory and delete old temporary files without asking.
    #[serde(default)]
    pub tidy: bool,
    /// When old files were deleted by itself last.
    #[serde(default)]
    pub tidied: i64,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            messages: true,
            warnings: true,
            sound: true,
            aloud: false,
            keep_listening: true,
            speech: Speech::default(),
            wake_word: false,
            clipboard: false,
            natural: true,
            speaker: first_voice(),
            startup: false,
            tidy: false,
            tidied: 0,
        }
    }
}

fn first_voice() -> i32 {
    1
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct Saved {
    notes: Vec<Note>,
    last_id: u64,
    alerts: Alerts,
}

pub struct Notes {
    file: PathBuf,
    saved: Saved,
    /// The last note that was deleted, so it can come back.
    deleted: Option<Note>,
    pub problem: Option<String>,
}

impl Notes {
    pub fn open(file: PathBuf) -> Result<Self> {
        let saved = match vault::read(&file).context("Your saved notes can't be opened")? {
            Some(data) => serde_json::from_slice(&data)?,
            None => Saved {
                notes: vec![],
                last_id: 0,
                alerts: Alerts::default(),
            },
        };
        Ok(Self {
            file,
            saved,
            deleted: None,
            problem: None,
        })
    }

    fn save(&mut self) {
        let saved = serde_json::to_vec(&self.saved)
            .map_err(Into::into)
            .and_then(|data| vault::write(&self.file, &data));
        self.problem = saved
            .err()
            .map(|e| format!("Your notes couldn't be saved: {e}"));
    }

    pub fn alerts(&self) -> Alerts {
        self.saved.alerts
    }

    pub fn set_alerts(&mut self, alerts: Alerts) {
        if alerts != self.saved.alerts {
            self.saved.alerts = alerts;
            self.save();
        }
    }

    pub fn get(&self, id: u64) -> Option<&Note> {
        self.saved.notes.iter().find(|n| n.id == id)
    }

    /// Reminders first, soonest on top; then notes, newest on top; then what is done.
    pub fn sorted(&self) -> Vec<&Note> {
        let mut all: Vec<_> = self.saved.notes.iter().collect();
        all.sort_by_key(|n| {
            let next = n.reminder.map_or(i64::MAX, |r| r.next);
            (n.done, next, std::cmp::Reverse(n.id))
        });
        all
    }

    /// Everything that should be reminding you now, oldest first.
    pub fn due(&self, now: i64) -> Vec<&Note> {
        let mut due: Vec<_> = self.saved.notes.iter().filter(|n| n.is_due(now)).collect();
        due.sort_by_key(|n| (n.reminder.map(|r| r.next), n.id));
        due
    }

    /// Changes the note `id`, or adds one.
    pub fn put(&mut self, id: Option<u64>, text: &str, reminder: Option<Reminder>) {
        let text: String = text.trim().chars().take(LONGEST).collect();
        if text.is_empty() {
            return;
        }
        match id.and_then(|id| self.saved.notes.iter_mut().find(|n| n.id == id)) {
            Some(note) => {
                note.text = text;
                // Only new words: what is done stays done.
                note.done &= note.reminder == reminder;
                note.reminder = reminder;
            }
            None => {
                self.saved.last_id += 1;
                self.saved.notes.push(Note {
                    id: self.saved.last_id,
                    text,
                    reminder,
                    done: false,
                });
            }
        }
        self.save();
    }

    fn change(&mut self, id: u64, edit: impl FnOnce(&mut Note)) {
        if let Some(note) = self.saved.notes.iter_mut().find(|n| n.id == id) {
            edit(note);
            self.save();
        }
    }

    /// A repeating reminder moves on to its next time; any other is finished.
    pub fn done(&mut self, id: u64, now: i64) {
        self.change(id, |note| {
            let days = note.reminder.and_then(|r| r.repeat.days());
            if let (Some(r), Some(days)) = (&mut note.reminder, days) {
                let step = days * DAY;
                let passed = (now - r.at).div_euclid(step) + 1;
                r.at += step * passed.max(0);
                r.next = r.at;
            } else {
                note.done = true;
            }
        });
    }

    pub fn snooze(&mut self, id: u64, now: i64) {
        self.change(id, |note| {
            if let Some(r) = &mut note.reminder {
                r.next = now + SNOOZE;
            }
        });
    }

    pub fn delete(&mut self, id: u64) {
        if let Some(i) = self.saved.notes.iter().position(|n| n.id == id) {
            self.deleted = Some(self.saved.notes.remove(i));
            self.save();
        }
    }

    pub fn can_undo(&self) -> bool {
        self.deleted.is_some()
    }

    pub fn undo_delete(&mut self) {
        if let Some(note) = self.deleted.take() {
            self.saved.notes.push(note);
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::HOUR;

    const NOW: i64 = 20_000 * DAY + 9 * HOUR;

    fn notes() -> (Notes, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let notes = Notes::open(folder.path().join("notes.dat")).unwrap();
        (notes, folder)
    }

    fn texts(notes: &[&Note]) -> Vec<String> {
        notes.iter().map(|n| n.text.clone()).collect()
    }

    #[test]
    fn a_reminder_comes_on_time_and_can_wait() {
        let (mut n, _f) = notes();
        n.put(None, " call home ", Some(Reminder::new(NOW, Repeat::Once)));
        n.put(None, "just a note", None);
        n.put(None, "   ", None);
        assert!(n.due(NOW - 1).is_empty());
        assert_eq!(texts(&n.due(NOW)), ["call home"]);
        n.snooze(1, NOW + 3);
        assert!(n.due(NOW + 12).is_empty());
        assert_eq!(n.due(NOW + 13).len(), 1);
        n.done(1, NOW + 13);
        assert!(n.due(NOW + DAY).is_empty() && n.get(1).unwrap().done);
        assert_eq!(texts(&n.sorted()), ["just a note", "call home"]);
    }

    #[test]
    fn repeats_keep_their_time_and_skip_missed_days() {
        let (mut n, _f) = notes();
        n.put(None, "water", Some(Reminder::new(NOW, Repeat::Daily)));
        n.put(None, "bins", Some(Reminder::new(NOW, Repeat::Weekly)));
        n.snooze(1, NOW + 2);
        n.done(1, NOW + 15);
        assert_eq!(n.get(1).unwrap().reminder.unwrap().next, NOW + DAY);
        // The PC was off for three days: one reminder, then the next future one.
        assert_eq!(n.due(NOW + 4 * DAY).len(), 2);
        n.done(1, NOW + 4 * DAY);
        assert_eq!(n.get(1).unwrap().reminder.unwrap().next, NOW + 5 * DAY);
        n.done(2, NOW + 4 * DAY);
        assert_eq!(n.get(2).unwrap().reminder.unwrap().next, NOW + 7 * DAY);
    }

    #[test]
    fn new_words_leave_a_reminder_as_it_is() {
        let (mut n, _f) = notes();
        n.put(None, "cal home", Some(Reminder::new(NOW, Repeat::Once)));
        n.snooze(1, NOW);
        let later = n.get(1).unwrap().reminder;
        n.put(Some(1), "call home", later);
        assert!(n.due(NOW + 9).is_empty() && n.due(NOW + 10).len() == 1);
        n.done(1, NOW + 10);
        n.put(Some(1), "call mum", later);
        assert!(n.get(1).unwrap().done);
        n.put(Some(1), "call mum", Some(Reminder::new(NOW + DAY, Repeat::Once)));
        assert!(!n.get(1).unwrap().done);
    }

    #[test]
    fn notes_are_kept_edited_and_restored() {
        let (mut n, folder) = notes();
        n.put(None, "the-door-code-is-plum", None);
        n.put(Some(1), "the-door-code-is-pear", None);
        n.put(None, "second", Some(Reminder::new(NOW, Repeat::Once)));
        n.delete(1);
        assert!(n.get(1).is_none() && n.can_undo());
        n.undo_delete();
        assert!(!n.can_undo() && n.problem.is_none());
        let sound_off = Alerts {
            sound: false,
            ..n.alerts()
        };
        n.set_alerts(sound_off);

        let file = folder.path().join("notes.dat");
        let raw = std::fs::read(&file).unwrap();
        assert!(!raw.windows(8).any(|w| w == b"the-door"));
        let again = Notes::open(file.clone()).unwrap();
        assert_eq!(texts(&again.sorted()), ["second", "the-door-code-is-pear"]);
        assert_eq!(again.alerts(), sound_off);

        std::fs::write(&file, b"damaged").unwrap();
        assert!(Notes::open(file.clone()).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"damaged");
    }
}
