//! The focus timer: a time to work without news from Sali, then a short break.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Work,
    Break,
}

pub const LENGTHS: [(u32, &str); 4] = [(15, "15 min"), (25, "25 min"), (45, "45 min"), (60, "1 hour")];

#[derive(Default)]
pub struct Focus {
    /// What runs now, and when it ends, in app seconds.
    running: Option<(Part, f64)>,
    minutes: u32,
}

impl Focus {
    pub fn start(&mut self, minutes: u32, now: f64) {
        self.minutes = minutes.clamp(1, 180);
        self.running = Some((Part::Work, now + f64::from(self.minutes) * 60.0));
    }

    pub fn stop(&mut self) {
        self.running = None;
    }

    /// News waits while this is true.
    pub fn working(&self) -> bool {
        matches!(self.running, Some((Part::Work, _)))
    }

    /// What runs, and how long it still takes, such as "24:59".
    pub fn left(&self, now: f64) -> Option<(Part, String)> {
        let (part, end) = self.running?;
        let left = (end - now).max(0.0).ceil() as u64;
        Some((part, format!("{}:{:02}", left / 60, left % 60)))
    }

    fn rest(&self) -> u32 {
        if self.minutes >= 45 { 10 } else { 5 }
    }

    /// What ended just now: a title, a text, and how many minutes of work are done.
    pub fn check(&mut self, now: f64) -> Option<(String, String, u32)> {
        let (part, end) = self.running?;
        if now < end {
            return None;
        }
        // The PC may have slept through the whole break.
        let late = now - end > 600.0;
        if part == Part::Break {
            self.running = None;
            let text = "Start again in Tools when you are ready.";
            return (!late).then(|| ("The break is over".into(), text.into(), 0));
        }
        let rest = self.rest();
        self.running = (!late).then_some((Part::Break, now + f64::from(rest) * 60.0));
        let title = format!("{} minutes of focus done", self.minutes);
        let text = format!("Well done. Take a break of {rest} minutes.");
        Some((title, text, self.minutes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_then_break_then_nothing() {
        let mut f = Focus::default();
        assert!(f.check(0.0).is_none() && f.left(0.0).is_none());
        f.start(25, 100.0);
        assert!(f.working());
        assert_eq!(f.left(100.0), Some((Part::Work, "25:00".into())));
        assert!(f.check(1599.0).is_none());
        assert_eq!(f.check(1600.0).unwrap().2, 25);
        assert!(!f.working());
        assert_eq!(f.left(1601.0), Some((Part::Break, "4:59".into())));
        assert_eq!(f.check(1900.0).unwrap().2, 0);
        assert!(f.left(1901.0).is_none());
        f.start(25, 0.0);
        f.check(9000.0);
        assert!(f.left(9000.0).is_none(), "no break after a long sleep");
    }
}
