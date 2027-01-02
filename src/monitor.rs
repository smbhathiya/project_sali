//! Live device readings, sampled on a background thread.

use crate::sensors::{Reading, Sensors};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{Disks, Networks, ProcessesToUpdate, System};

const INTERVAL: Duration = Duration::from_millis(1500);
pub const HISTORY: usize = 60;

#[derive(Clone, Default)]
pub struct AppUse {
    pub name: String,
    /// Share of the whole CPU, 0-100.
    pub cpu: f32,
    pub memory: u64,
    pub processes: usize,
}

#[derive(Clone, Default)]
pub struct DiskUse {
    pub name: String,
    pub used: u64,
    pub total: u64,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub ready: bool,
    pub cpu: f32,
    pub cpu_history: Vec<f32>,
    pub memory_used: u64,
    pub memory_total: u64,
    pub disks: Vec<DiskUse>,
    /// Bytes per second.
    pub download: u64,
    pub upload: u64,
    /// Every running app, biggest memory user first.
    pub apps: Vec<AppUse>,
    /// How full the battery is in percent, and whether it is charging.
    pub battery: Option<(u8, bool)>,
    /// The graphics card and the temperature, where the PC reports them.
    pub sensors: Reading,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load {
    Calm,
    Busy,
    Strained,
}

impl Snapshot {
    /// The program that uses the most memory.
    pub fn biggest(&self) -> Option<String> {
        let name = &self.apps.first()?.name;
        Some(name.trim_end_matches(".exe").into())
    }

    pub fn memory_percent(&self) -> f32 {
        percent(self.memory_used, self.memory_total)
    }

    /// Averages recent CPU readings so that a short spike doesn't change Sali's mood.
    pub fn load(&self) -> Load {
        let recent = &self.cpu_history[self.cpu_history.len().saturating_sub(5)..];
        let cpu = recent.iter().sum::<f32>() / recent.len().max(1) as f32;
        let memory = self.memory_percent();
        if cpu >= 85.0 || memory >= 93.0 {
            Load::Strained
        } else if cpu >= 55.0 || memory >= 82.0 {
            Load::Busy
        } else {
            Load::Calm
        }
    }
}

pub fn percent(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (used as f64 / total as f64 * 100.0) as f32
    }
}

/// Add up the processes that belong to the same program.
fn group(processes: impl Iterator<Item = (String, f32, u64)>, cores: usize) -> Vec<AppUse> {
    let mut by_name: HashMap<String, AppUse> = HashMap::new();
    for (name, cpu, memory) in processes {
        let app = by_name.entry(name.to_lowercase()).or_default();
        if app.name.is_empty() {
            app.name = name;
        }
        app.cpu += cpu / cores.max(1) as f32;
        app.memory += memory;
        app.processes += 1;
    }
    let mut apps: Vec<_> = by_name.into_values().collect();
    apps.sort_by(|a, b| b.memory.cmp(&a.memory).then_with(|| a.name.cmp(&b.name)));
    apps
}

#[derive(Clone, Default)]
pub struct Monitor(Arc<Mutex<Snapshot>>);

impl Monitor {
    pub fn start() -> Self {
        let monitor = Self::default();
        let shared = monitor.0.clone();
        std::thread::spawn(move || {
            if let Err(e) = sample_forever(&shared) {
                eprintln!("device monitor stopped: {e}");
            }
        });
        monitor
    }

    pub fn snapshot(&self) -> Snapshot {
        self.0.lock().unwrap().clone()
    }

    /// Reads the current system load without cloning the full process table on every UI frame.
    pub fn load(&self) -> Load {
        self.0.lock().unwrap().load()
    }
}

fn sample_forever(shared: &Mutex<Snapshot>) -> Result<(), sysinfo::Error> {
    let mut system = System::new()?;
    let mut networks = Networks::new_with_refreshed_list()?;
    let mut disks = Disks::new_with_refreshed_list()?;
    let mut history = Vec::new();
    let sensors = Sensors::open();
    // CPU use is the difference between two readings, so the first one is only a baseline.
    system.refresh_cpu_usage();
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut last = Instant::now();
    loop {
        std::thread::sleep(INTERVAL);
        system.refresh_cpu_usage();
        system.refresh_memory();
        system.refresh_processes(ProcessesToUpdate::All, true);
        networks.refresh(true);
        disks.refresh(true);
        let seconds = last.elapsed().as_secs_f64();
        last = Instant::now();

        let cpu = system.global_cpu_usage();
        history.push(cpu);
        if history.len() > HISTORY {
            history.remove(0);
        }
        let (down, up) = networks.iter().fold((0u64, 0u64), |(d, u), (_, n)| {
            (d + n.received(), u + n.transmitted())
        });
        let snapshot = Snapshot {
            ready: true,
            battery: crate::windows::battery(),
            sensors: sensors.as_ref().map(Sensors::read).unwrap_or_default(),
            cpu,
            cpu_history: history.clone(),
            memory_used: system.used_memory(),
            memory_total: system.total_memory(),
            disks: disks
                .iter()
                .map(|d| DiskUse {
                    name: d
                        .mount_point()
                        .to_string_lossy()
                        .trim_end_matches('\\')
                        .to_string(),
                    used: d.total_space().saturating_sub(d.available_space()),
                    total: d.total_space(),
                })
                .collect(),
            download: (down as f64 / seconds) as u64,
            upload: (up as f64 / seconds) as u64,
            apps: group(
                system
                    .processes()
                    .iter()
                    .filter(|(p, _)| p.as_u32() != 0)
                    .map(|(_, p)| {
                        (
                            p.name().to_string_lossy().into_owned(),
                            p.cpu_usage(),
                            p.memory(),
                        )
                    }),
                system.cpus().len(),
            ),
        };
        *shared.lock().unwrap() = snapshot;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_processes_by_program() {
        let rows = [("a.exe", 40.0, 10), ("B.exe", 8.0, 50), ("A.EXE", 40.0, 20)];
        let apps = group(rows.iter().map(|(n, c, m)| (n.to_string(), *c, *m)), 8);
        assert_eq!(apps[0].name, "B.exe");
        assert_eq!(
            (apps[1].processes, apps[1].memory, apps[1].cpu),
            (2, 30, 10.0)
        );
    }

    #[test]
    fn one_spike_does_not_change_the_mood() {
        let mut s = Snapshot {
            memory_total: 100,
            ..Default::default()
        };
        s.cpu_history = vec![5.0, 5.0, 5.0, 5.0, 100.0];
        assert_eq!(s.load(), Load::Calm);
        s.cpu_history = vec![95.0; 5];
        assert_eq!(s.load(), Load::Strained);
        s.cpu_history.clear();
        s.memory_used = 85;
        assert_eq!(s.load(), Load::Busy);
    }

    #[test]
    fn reads_this_computer() {
        let monitor = Monitor::start();
        let end = Instant::now() + Duration::from_secs(20);
        while !monitor.snapshot().ready && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        let s = monitor.snapshot();
        assert!(s.memory_used > 0 && s.memory_used <= s.memory_total);
        assert!((0.0..=100.0).contains(&s.cpu));
        assert!(!s.disks.is_empty() && !s.apps.is_empty());
    }
}
