//! A short summary of each day, for the weekly report. It stays on this PC, encrypted.

use crate::format::bytes;
use crate::monitor::Snapshot;
use crate::{clock, vault};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Seconds between two looks.
const EVERY: f64 = 10.0;
const SAVE_EVERY: f64 = 300.0;
const KEEP: i64 = 14;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
struct Day {
    looks: u32,
    cpu: f64,
    memory: f64,
    full: u32,
    /// How often each app used the most memory.
    top: BTreeMap<String, u32>,
    cleaned: u64,
    focus: u32,
    offline: u32,
    free: Option<u64>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    days: BTreeMap<i64, Day>,
    /// The day of the last report.
    told: Option<i64>,
}

#[derive(Default)]
pub struct Week {
    file: Option<PathBuf>,
    saved: Saved,
    looked: f64,
    written: f64,
}

pub struct Report {
    pub headline: String,
    /// What it is about, and the value.
    pub lines: Vec<(&'static str, String)>,
}

fn today() -> i64 {
    clock::now().div_euclid(clock::DAY)
}

impl Week {
    /// A file that can't be read is left alone, and nothing is saved then.
    pub fn open(file: PathBuf) -> Self {
        let saved = match vault::read(&file) {
            Ok(None) => Some(Saved::default()),
            Ok(Some(data)) => serde_json::from_slice(&data).ok(),
            Err(_) => None,
        };
        Self {
            file: saved.is_some().then_some(file),
            saved: saved.unwrap_or_default(),
            ..Default::default()
        }
    }

    fn day(&mut self) -> &mut Day {
        self.saved.days.entry(today()).or_default()
    }

    pub fn cleaned(&mut self, size: u64) {
        self.day().cleaned += size;
    }

    pub fn focused(&mut self, minutes: u32) {
        self.day().focus += minutes;
    }

    pub fn went_offline(&mut self) {
        self.day().offline += 1;
    }

    pub fn look(&mut self, s: &Snapshot, now: f64) {
        if !s.ready || now - self.looked < EVERY {
            return;
        }
        self.looked = now;
        let day = self.day();
        day.looks += 1;
        day.cpu += f64::from(s.cpu);
        day.memory += f64::from(s.memory_percent());
        day.full += u32::from(s.memory_percent() >= 85.0);
        if let Some(app) = s.biggest() {
            *day.top.entry(app).or_default() += 1;
        }
        let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let disk = s.disks.iter().find(|d| d.name == system);
        day.free = disk.map(|d| d.total.saturating_sub(d.used));
        if now - self.written >= SAVE_EVERY {
            self.written = now;
            self.save();
        }
    }

    pub fn save(&mut self) {
        let oldest = today() - KEEP;
        self.saved.days.retain(|day, _| *day > oldest);
        if let (Some(file), Ok(data)) = (&self.file, serde_json::to_vec(&self.saved)) {
            let _ = vault::write(file, &data);
        }
    }

    /// True once a week, when there is enough to tell.
    pub fn is_due(&mut self) -> bool {
        let due = is_due(&mut self.saved, today());
        if due {
            self.save();
        }
        due
    }

    pub fn report(&self) -> Option<Report> {
        report(&self.saved.days, today())
    }
}

fn is_due(saved: &mut Saved, today: i64) -> bool {
    let told = *saved.told.get_or_insert(today);
    let enough = saved.days.range(told..today).count() >= 3;
    let due = today - told >= 7 && enough;
    if due {
        saved.told = Some(today);
    }
    due
}

fn report(days: &BTreeMap<i64, Day>, today: i64) -> Option<Report> {
    let week: Vec<&Day> = days.range(today - 6..=today).map(|(_, d)| d).collect();
    let looks: u32 = week.iter().map(|d| d.looks).sum();
    // Less than five minutes says nothing.
    if looks < 30 {
        return None;
    }
    let share = |of: f64| of / f64::from(looks);
    let cpu = share(week.iter().map(|d| d.cpu).sum());
    let memory = share(week.iter().map(|d| d.memory).sum());
    let full: u32 = week.iter().map(|d| d.full).sum();
    let full = f64::from(full) * 100.0 / f64::from(looks);
    let mut top = BTreeMap::<&str, u32>::new();
    for (app, times) in week.iter().flat_map(|d| &d.top) {
        *top.entry(app).or_default() += times;
    }
    let most = top.into_iter().max_by_key(|(_, times)| *times);
    let hours = f64::from(looks) * EVERY / 3600.0;
    let focus: u32 = week.iter().map(|d| d.focus).sum();
    let offline: u32 = week.iter().map(|d| d.offline).sum();
    let cleaned: u64 = week.iter().map(|d| d.cleaned).sum();
    let headline = if full >= 25.0 {
        "Memory was often full this week."
    } else if cpu >= 60.0 {
        "Your PC worked hard this week."
    } else {
        "Your PC had a good week."
    };
    let mut lines = vec![
        ("Time in use", format!("{hours:.1} hours")),
        ("Processor", format!("{cpu:.0}% on average")),
        ("Memory", format!("{memory:.0}% on average, nearly full {full:.0}% of the time")),
    ];
    if let Some((app, _)) = most {
        lines.push(("Most memory", app.into()));
    }
    let mut free = week.iter().filter_map(|d| d.free);
    if let Some(first) = free.next() {
        let last = free.next_back().unwrap_or(first);
        let change = match last.abs_diff(first) {
            less if less < 1_000_000_000 => String::new(),
            n if last < first => format!(", {} less than before", bytes(n)),
            n => format!(", {} more than before", bytes(n)),
        };
        lines.push(("Free space", format!("{}{change}", bytes(last))));
    }
    lines.push(("Cleaned", bytes(cleaned)));
    lines.push(("Focus", format!("{focus} minutes")));
    lines.push(("Connection lost", match offline {
        0 => "Never".into(),
        1 => "Once".into(),
        n => format!("{n} times"),
    }));
    Some(Report {
        headline: headline.into(),
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(cpu: f64, memory: f64, full: u32, free: u64) -> Day {
        Day {
            looks: 360,
            cpu: cpu * 360.0,
            memory: memory * 360.0,
            full,
            top: [("chrome".to_string(), 300), ("code".to_string(), 60)].into(),
            focus: 25,
            free: Some(free),
            ..Default::default()
        }
    }

    #[test]
    fn sums_up_the_last_seven_days() {
        let mut days = BTreeMap::new();
        days.insert(90, day(100.0, 100.0, 360, 1));
        days.insert(95, day(10.0, 40.0, 0, 50_000_000_000));
        days.insert(100, day(30.0, 60.0, 36, 40_000_000_000));
        let r = report(&days, 100).unwrap();
        let line = |name| &r.lines.iter().find(|(n, _)| *n == name).unwrap().1;
        assert_eq!(r.headline, "Your PC had a good week.");
        assert_eq!(line("Processor"), "20% on average");
        assert_eq!(line("Memory"), "50% on average, nearly full 5% of the time");
        assert_eq!((line("Time in use").as_str(), line("Most memory").as_str()), ("2.0 hours", "chrome"));
        assert!(line("Free space").ends_with("less than before"));
        assert_eq!((line("Focus").as_str(), line("Connection lost").as_str()), ("50 minutes", "Never"));
        assert!(report(&days, 200).is_none());
    }

    #[test]
    fn tells_once_a_week() {
        let mut saved = Saved::default();
        assert!(!is_due(&mut saved, 100), "the first week only begins");
        for d in 100..107 {
            saved.days.insert(d, Day::default());
        }
        assert!(!is_due(&mut saved, 106) && is_due(&mut saved, 107) && !is_due(&mut saved, 108));
    }
}
