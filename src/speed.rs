//! How fast the internet is. It sends and receives meaningless bytes with Cloudflare's public
//! speed test, and only when you press the button.

use anyhow::{Context, Result};
use std::io::Read;
use crate::voice::{Com, make};
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};

const DOWN: &str = "https://speed.cloudflare.com/__down?bytes=";
const UP: &str = "https://speed.cloudflare.com/__up";
const LONGEST: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Speed {
    /// Milliseconds for an answer.
    pub answer: Option<f32>,
    /// Megabits in a second.
    pub down: Option<f32>,
    pub up: Option<f32>,
}

fn megabits(bytes: u64, time: Duration) -> f32 {
    (bytes as f64 * 8.0 / 1e6 / time.as_secs_f64().max(0.001)) as f32
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .user_agent("Sali")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

/// Fills `now` step by step, so you can watch.
pub fn measure(now: &Mutex<Speed>) -> Result<()> {
    let away = "The internet can't be reached";
    let agent = agent();
    let mut best = f32::MAX;
    // The first question also opens the connection, which takes longer.
    for _ in 0..5 {
        let asked = Instant::now();
        let mut answer = agent.get(format!("{DOWN}0")).call().context(away)?;
        let _ = answer.body_mut().read_to_vec();
        best = best.min(asked.elapsed().as_secs_f32() * 1000.0);
    }
    now.lock().unwrap().answer = Some(best);

    // The server gives at most this much at once, so a fast connection gets it a few times.
    let (mut block, mut have, began) = (vec![0; 64 * 1024], 0, Instant::now());
    'all: for _ in 0..8 {
        let mut answer = agent.get(format!("{DOWN}50000000")).call().context(away)?;
        let mut body = answer.body_mut().with_config().limit(u64::MAX).reader();
        loop {
            if began.elapsed() >= LONGEST {
                break 'all;
            }
            let n = body.read(&mut block).context(away)?;
            if n == 0 {
                break;
            }
            have += n as u64;
            now.lock().unwrap().down = Some(megabits(have, began.elapsed()));
        }
    }

    // Larger pieces until one takes long enough to tell.
    let mut size = 250_000;
    loop {
        let piece = vec![0u8; size];
        let began = Instant::now();
        agent.post(UP).send(&piece[..]).context(away)?;
        let time = began.elapsed();
        now.lock().unwrap().up = Some(megabits(size as u64, time));
        if time > Duration::from_secs(1) || size >= 32_000_000 {
            return Ok(());
        }
        size *= 4;
    }
}

/// Tells when the connection is lost or comes back. Windows knows that, so nothing is sent.
pub struct Connection(Arc<AtomicU8>);

const OFF: u8 = 1;
const ON: u8 = 2;

impl Connection {
    pub fn watch() -> Self {
        let state = Arc::<AtomicU8>::default();
        let shared = Arc::downgrade(&state);
        std::thread::spawn(move || {
            let _com = Com::new();
            let Ok(network) = make::<INetworkListManager>(&NetworkListManager) else {
                return;
            };
            while let Some(state) = shared.upgrade() {
                // SAFETY: only asks.
                if let Ok(on) = unsafe { network.IsConnectedToInternet() } {
                    state.store(if on.as_bool() { ON } else { OFF }, SeqCst);
                }
                drop(state);
                std::thread::sleep(Duration::from_secs(5));
            }
        });
        Self(state)
    }

    /// None until Windows has said it.
    pub fn is_on(&self) -> Option<bool> {
        match self.0.load(SeqCst) {
            0 => None,
            state => Some(state == ON),
        }
    }
}

#[derive(Default)]
pub struct Drops {
    last: Option<bool>,
    lost: Option<f64>,
    told: bool,
}

impl Drops {
    /// True for lost, false for back again. A gap of a few seconds isn't worth a word.
    pub fn check(&mut self, on: Option<bool>, now: f64) -> Option<bool> {
        let on = on?;
        let before = self.last.replace(on);
        if on {
            self.lost = None;
            return std::mem::take(&mut self.told).then_some(false);
        }
        // Without a connection from the start there is nothing to lose.
        if before == Some(true) {
            self.lost = Some(now);
        }
        if self.told || self.lost.is_none_or(|t| now - t < 10.0) {
            return None;
        }
        self.told = true;
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_megabits() {
        assert_eq!(megabits(12_500_000, Duration::from_secs(1)), 100.0);
    }

    #[test]
    fn a_short_gap_is_no_loss() {
        let mut d = Drops::default();
        assert_eq!(d.check(Some(false), 0.0), None);
        assert_eq!(d.check(Some(false), 60.0), None, "never had one");
        assert_eq!(d.check(Some(true), 61.0), None);
        assert_eq!(d.check(Some(false), 70.0), None);
        assert_eq!(d.check(Some(true), 75.0), None);
        assert_eq!(d.check(Some(false), 80.0), None);
        assert_eq!(d.check(Some(false), 91.0), Some(true));
        assert_eq!(d.check(Some(false), 99.0), None, "told once");
        assert_eq!(d.check(Some(true), 100.0), Some(false));
    }

    #[test]
    #[ignore = "needs the internet"]
    fn live_speed() {
        let now = Mutex::new(Speed::default());
        measure(&now).unwrap();
        println!("{:?}", now.lock().unwrap());
        let connection = Connection::watch();
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(connection.is_on(), Some(true));
    }
}
