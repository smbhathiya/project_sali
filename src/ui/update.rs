//! Looks for a new version now and then, and installs it when you press a button.

use super::Tail;
use super::glass::Glass;
use super::notice::hang;
use super::theme::{self, icon, muted, strong};
use crate::format::bytes;
use crate::update::{self, CURRENT, Release};
use eframe::egui::{Context, OpenUrl, Pos2, ProgressBar, Spinner, Ui};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// How long the card stays below the pill, in seconds.
const STAY: f32 = 20.0;
const AGAIN: Duration = Duration::from_secs(6 * 60 * 60);

enum State {
    Idle,
    /// `asked` means you pressed the button, and want to hear about any outcome.
    Checking(bool, Receiver<Result<Option<Release>, String>>),
    Newest,
    Available(Release),
    Installing(Release, Arc<AtomicU64>, Receiver<Result<(), String>>),
    Failed(Option<Release>, String),
}

pub struct Update {
    state: State,
    checked: Option<Instant>,
    /// The version you said "Later" to.
    later: Option<String>,
    told: Option<String>,
    /// How long the card below the pill still stays, and its height.
    left: f32,
    pub height: f32,
}

#[derive(PartialEq)]
pub enum Happened {
    Nothing,
    /// There is a new version, and nobody has heard of it yet.
    Found,
    /// The setup waits for Sali to quit.
    Quit,
}

impl Default for Update {
    fn default() -> Self {
        update::tidy();
        Self {
            state: State::Idle,
            checked: None,
            later: None,
            told: None,
            left: 0.0,
            height: 150.0,
        }
    }
}

impl Update {
    fn check(&mut self, ctx: &Context, asked: bool) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check(CURRENT).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
        self.checked = Some(Instant::now());
        self.state = State::Checking(asked, rx);
    }

    fn install(&mut self, ctx: &Context, release: Release) {
        let (tx, rx) = channel();
        let (ctx, done) = (ctx.clone(), Arc::new(AtomicU64::new(0)));
        let (job, count) = (release.clone(), done.clone());
        std::thread::spawn(move || {
            let _ = tx.send(update::install(&job, &count).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
        self.state = State::Installing(release, done, rx);
    }

    /// Call this often.
    pub fn poll(&mut self, ctx: &Context) -> Happened {
        let resting = matches!(self.state, State::Idle | State::Newest | State::Failed(None, _));
        let due = self.checked.is_none_or(|t| t.elapsed() > AGAIN);
        if resting && due && std::env::var_os(update::DISABLE).is_none() {
            self.check(ctx, false);
        }
        let gone = || Err("It stopped unexpectedly".to_string());
        match &self.state {
            State::Checking(asked, rx) => {
                let answer = match rx.try_recv() {
                    Ok(answer) => answer,
                    Err(TryRecvError::Empty) => return Happened::Nothing,
                    Err(TryRecvError::Disconnected) => gone().map(|()| None),
                };
                self.state = match answer {
                    Ok(Some(release)) => State::Available(release),
                    Ok(None) => State::Newest,
                    Err(e) if *asked => State::Failed(None, e),
                    Err(_) => State::Idle,
                };
            }
            State::Installing(release, _, rx) => match rx.try_recv() {
                Ok(Ok(())) => {
                    self.state = State::Idle;
                    return Happened::Quit;
                }
                Ok(Err(e)) => {
                    self.left = STAY;
                    self.state = State::Failed(Some(release.clone()), e);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    let why = gone().unwrap_err();
                    self.left = STAY;
                    self.state = State::Failed(Some(release.clone()), why);
                }
            },
            _ => {}
        }
        if let State::Available(release) = &self.state
            && self.told.as_ref() != Some(&release.version)
        {
            self.told = Some(release.version.clone());
            self.left = STAY;
            return Happened::Found;
        }
        Happened::Nothing
    }

    pub fn waiting(&self) -> bool {
        matches!(self.state, State::Available(_))
    }

    /// There is something to show below the pill.
    pub fn has_card(&self) -> bool {
        match &self.state {
            State::Available(r) => self.later.as_ref() != Some(&r.version) && self.left > 0.0,
            State::Failed(Some(_), _) => self.left > 0.0,
            State::Installing(..) => true,
            _ => false,
        }
    }

    /// The same as the banner, as a pop-up. True if the window changed its size.
    pub fn card(&mut self, ctx: &Context, glass: &Glass, at: Pos2, tail: Option<Tail>) -> bool {
        let mut height = self.height;
        let shown = hang(ctx, glass, "update", at, tail, &mut height, |ui| {
            self.body(ui, true)
        });
        self.height = height;
        self.left -= shown.alone;
        shown.reshaped
    }

    /// At the top of every page while there is something new.
    pub fn banner(&mut self, ui: &mut Ui) {
        let show = match &self.state {
            State::Available(r) => self.later.as_ref() != Some(&r.version),
            State::Installing(..) | State::Failed(Some(_), _) => true,
            _ => false,
        };
        if show {
            theme::urgent(ui, |ui| self.body(ui, true));
            ui.add_space(8.0);
        }
    }

    /// The card on the Settings page.
    pub fn settings(&mut self, ui: &mut Ui) {
        theme::card(ui, |ui| {
            theme::heading(ui, icon::REFRESH, "Updates");
            self.body(ui, false);
            ui.label(muted(concat!("Version ", env!("SALI_VERSION"))));
        });
    }

    fn body(&mut self, ui: &mut Ui, banner: bool) {
        let c = theme::colors(ui);
        let (mut check, mut install, mut later) = (false, None, None);
        match &self.state {
            State::Idle => {
                ui.label(theme::quiet(
                    "Sali looks for a new version every few hours.",
                ));
                check = theme::subtle_button(ui, icon::REFRESH, "Check now").clicked();
            }
            State::Checking(..) => {
                ui.horizontal(|ui| {
                    ui.add(Spinner::new().size(15.0));
                    ui.label(theme::quiet("Looking for a new version…"));
                });
            }
            State::Newest => {
                let text = theme::quiet("You have the newest version.");
                theme::icon_line(ui, icon::CHECK, c.good, text);
                check = theme::subtle_button(ui, icon::REFRESH, "Check now").clicked();
            }
            State::Available(release) => {
                let text = format!("Sali {} is available", release.version);
                theme::icon_line(ui, icon::DOWNLOAD, c.accent, strong(text).size(15.0));
                ui.label(muted(format!(
                    "You have {CURRENT}. The download is {}. Sali closes for a moment and comes back by herself.",
                    bytes(release.size)
                )));
                ui.horizontal(|ui| {
                    if theme::filled(ui, icon::DOWNLOAD, "Update now", true).clicked() {
                        install = Some(release.clone());
                    }
                    if theme::subtle_button(ui, icon::GLOBE, "What's new").clicked() {
                        ui.ctx().open_url(OpenUrl::new_tab(&release.page));
                    }
                    if banner && theme::subtle_button(ui, icon::CLOCK, "Later").clicked() {
                        later = Some(release.clone());
                    }
                });
            }
            State::Installing(release, done, _) => {
                let done = done.load(SeqCst);
                let part = done as f32 / release.size.max(1) as f32;
                ui.label(strong(format!("Getting Sali {}…", release.version)));
                let bar = ProgressBar::new(part).desired_height(6.0).fill(c.accent);
                ui.add(bar);
                let (done, size) = (bytes(done), bytes(release.size));
                ui.label(muted(format!("{done} of {size}")));
            }
            State::Failed(release, why) => {
                theme::icon_line(ui, icon::WARNING, c.warn, strong(format!("{why}.")));
                let mut again = false;
                ui.horizontal(|ui| {
                    again = theme::subtle_button(ui, icon::REFRESH, "Try again").clicked();
                    if let Some(release) = release
                        && theme::subtle_button(ui, icon::CLOCK, "Later").clicked()
                    {
                        later = Some(release.clone());
                    }
                });
                match release {
                    Some(release) if again => install = Some(release.clone()),
                    _ => check = again,
                }
            }
        }
        if let Some(release) = later {
            self.later = Some(release.version.clone());
            self.state = State::Available(release);
        }
        if check {
            self.check(ui.ctx(), true);
        }
        if let Some(release) = install {
            self.install(ui.ctx(), release);
        }
    }

    #[cfg(test)]
    fn with(state: State) -> Self {
        Self {
            state,
            checked: Some(Instant::now()),
            later: None,
            told: None,
            left: STAY,
            height: 150.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_check_hides_problems_and_an_asked_one_shows_them() {
        let ctx = Context::default();
        for asked in [false, true] {
            let (tx, rx) = channel();
            let mut u = Update::with(State::Checking(asked, rx));
            assert!(u.poll(&ctx) == Happened::Nothing);
            tx.send(Err("offline".into())).unwrap();
            assert!(u.poll(&ctx) == Happened::Nothing);
            assert_eq!(matches!(u.state, State::Failed(None, _)), asked);
            assert!(!u.has_card());
        }
    }

    #[test]
    fn a_failed_check_is_not_the_last_one() {
        let Some(long_ago) = Instant::now().checked_sub(AGAIN + Duration::from_secs(1)) else {
            return; // This PC was only just turned on.
        };
        let failed = || State::Failed(None, "offline".into());
        let mut u = Update::with(failed());
        u.poll(&Context::default());
        assert!(matches!(u.state, State::Failed(..)), "not at once");
        u.checked = Some(long_ago);
        u.poll(&Context::default());
        assert!(matches!(u.state, State::Checking(false, _)));
    }

    #[test]
    fn a_new_version_shows_a_card_until_you_say_later() {
        let (tx, rx) = channel();
        let mut u = Update::with(State::Checking(false, rx));
        tx.send(Ok(Some(Release::pretend("9.0.0")))).unwrap();
        assert!(u.poll(&Context::default()) == Happened::Found);
        assert!(u.has_card());
        assert!(
            u.poll(&Context::default()) == Happened::Nothing,
            "told once"
        );
        u.left = 0.0;
        assert!(
            !u.has_card() && u.waiting(),
            "it leaves, but Settings still has it"
        );
        u.left = STAY;
        u.later = Some("9.0.0".into());
        assert!(!u.has_card());
    }
}
