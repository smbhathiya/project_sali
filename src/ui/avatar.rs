//! Sali on the desktop: follows the mouse, blinks, acts and shows when Claude is working.

use super::acting::{Action, Mood, Rig, pose};
use super::person::{Art, Person};
use super::theme::bold;
use crate::windows;
use eframe::egui::{
    Align2, Color32, Context, CursorIcon, FontId, Rect, Sense, Stroke, Ui, Vec2, ViewportCommand,
    pos2, vec2,
};
use std::f32::consts::{PI, TAU};
use std::time::Duration;

pub const SIZE: Vec2 = vec2(220.0, 440.0);
/// Moves she makes on her own, in turn, when nothing else happens.
const IDLE: [Action; 5] = [
    Action::LookAround,
    Action::Stretch,
    Action::Spin,
    Action::Jump,
    Action::Dance,
];
const IDLE_GAP: f64 = 14.0;
/// Seconds without attention before she sits down again.
const REST_AFTER: f64 = 6.0;
/// Seconds to sit down or stand up.
const CHANGE: f64 = 0.36;

#[derive(Default)]
pub struct Avatar {
    /// Missing only in tests, which have no graphics card context.
    person: Option<Person>,
    rig: Rig,
    action: Option<(Action, f64)>,
    last_action_end: f64,
    /// When she began to sit down or stand up.
    changing: Option<f64>,
    /// The last time somebody needed her.
    needed: f64,
    idle_turn: usize,
    hovered: bool,
    passthrough: bool,
}

impl Avatar {
    pub fn new(person: Person) -> Self {
        Self {
            person: Some(person),
            ..Default::default()
        }
    }

    pub fn play(&mut self, action: Action, now: f64) {
        self.action = Some((action, now));
        self.rig.turn = 0.0;
    }

    fn next_idle(&mut self) -> Action {
        self.idle_turn += 1;
        IDLE[(self.idle_turn - 1) % IDLE.len()]
    }

    /// The part of the window her body fills, standing on its bottom edge.
    pub fn body(&self) -> Vec2 {
        match self.rig.art {
            Art::Sit => vec2(150.0, 228.0),
            _ => vec2(112.0, 392.0),
        }
    }

    /// True when she has sat down and nothing is going on.
    pub fn at_rest(&self) -> bool {
        self.rig.art == Art::Sit && self.changing.is_none() && !self.hovered
    }

    /// Keeps the window empty while she is hidden; clicks go through it.
    pub fn hide(&mut self, ctx: &Context) {
        if !self.passthrough {
            self.passthrough = true;
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(true));
        }
    }

    /// Draws Sali and returns true when clicked. Dragging moves the window.
    pub fn show(&mut self, ui: &mut Ui, mut mood: Mood) -> bool {
        let rect = ui.max_rect();
        let response = ui.interact(rect, ui.scope_id().with("person"), Sense::click_and_drag());
        if response.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let scale = ui.ctx().pixels_per_point();
        let (now, dt, window, pressed) = ui.input(|i| {
            (
                i.time,
                i.stable_dt.min(0.1),
                i.viewport().outer_rect,
                i.pointer.any_down(),
            )
        });

        let body = self.body();
        let mut look = [0.0; 2];
        let mut hovered = response.hovered();
        if let (Some(window), Some((x, y))) = (window, windows::cursor()) {
            let mouse = pos2(x as f32, y as f32) / scale;
            let feet = window.center_bottom();
            let away = (mouse - (feet - vec2(0.0, body.y * 0.86))) / 260.0;
            look = [away.x.tanh(), away.y.tanh()];
            // Clicks beside her body go to whatever is behind this window.
            let body = Rect::from_min_max(
                feet - vec2(body.x / 2.0, body.y),
                feet + vec2(body.x / 2.0, 0.0),
            );
            hovered = body.contains(mouse);
            let passthrough = !hovered && !pressed;
            if passthrough != self.passthrough {
                self.passthrough = passthrough;
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::MousePassthrough(passthrough));
            }
        }

        if let Some((action, start)) = self.action
            && now - start > action.seconds() as f64
        {
            self.action = None;
            self.last_action_end = now;
        }
        let busy = mood.asking || mood.thinking || mood.talking;
        if busy || hovered || self.action.is_some() || !mood.resting {
            self.needed = now;
        }
        mood.resting = now - self.needed > REST_AFTER;
        if response.secondary_clicked() {
            let action = self.next_idle();
            self.play(action, now);
        } else if self.action.is_none() && !busy {
            if hovered && !self.hovered {
                self.play(Action::Greet, now);
            } else if !mood.resting && now - self.last_action_end > IDLE_GAP {
                let action = self.next_idle();
                self.play(action, now);
            }
        }
        self.hovered = hovered;

        let playing = self.action.map(|(a, start)| (a, (now - start) as f32));
        let goal = pose((now % 3600.0) as f32, look, mood, playing);
        // A finished turn is the same as no turn.
        if goal.turn == 0.0 && self.rig.turn > PI {
            self.rig.turn -= TAU;
        }
        self.rig.ease_to(&goal, 1.0 - (-dt * 14.0).exp());
        let phase = (now % 4.3) as f32;
        self.rig.blink = (1.0 - (phase - 0.09).abs() / 0.09).max(goal.blink).max(0.0);

        // Change between standing and sitting at the lowest point of a quick crouch.
        if goal.art != self.rig.art && self.changing.is_none() {
            self.changing = Some(now);
        }
        let mut shown = self.rig;
        if let Some(start) = self.changing {
            let t = (now - start) / CHANGE;
            if t > 0.5 {
                self.rig.art = goal.art;
                shown.art = goal.art;
            }
            if t > 1.0 {
                self.changing = None;
            } else {
                shown.stretch *= 1.0 - 0.3 * (t as f32 * PI).sin();
            }
        }

        if let Some(person) = self.person {
            ui.painter().add(person.paint(rect, scale, shown));
        }
        if mood.asking {
            self.bubble(ui, rect, "!");
        } else if mood.thinking {
            self.bubble(ui, rect, ["·", "··", "···"][(now * 2.5) as usize % 3]);
        }
        // Breathing needs fewer frames than acting.
        let lively = playing.is_some() || self.changing.is_some() || mood.talking || phase < 0.2;
        ui.ctx()
            .request_repaint_after(Duration::from_millis(if lively { 16 } else { 33 }));
        response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    /// A small speech bubble beside her head.
    fn bubble(&self, ui: &Ui, window: Rect, text: &str) {
        let p = ui.painter();
        let c = window.center_bottom() + vec2(-72.0, -self.body().y - 2.0);
        p.circle_filled(c + vec2(15.0, 13.0), 4.0, Color32::WHITE);
        p.circle(c, 15.0, Color32::WHITE, Stroke::new(1.5, Color32::BLACK));
        p.text(
            c,
            Align2::CENTER_CENTER,
            text,
            FontId::new(18.0, bold()),
            Color32::BLACK,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput};

    /// Plays one list of events per frame and counts the clicks the avatar reports.
    fn clicks(frames: &[&[Event]]) -> usize {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx);
        let mut avatar = Avatar::default();
        let mut count = 0;
        let start: [&[Event]; 2] = [&[], &[]];
        for (i, events) in start.iter().chain(frames).chain(&start).enumerate() {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                time: Some(1.0 + i as f64 * 0.05),
                events: events.to_vec(),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                count += avatar.show(ui, Mood::default()) as usize;
            });
            output.textures_delta.clear();
        }
        count
    }

    fn button(x: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: pos2(x, 58.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn every_click_counts_once() {
        let moved = Event::PointerMoved(pos2(58.0, 58.0));
        let (down, up) = (button(58.0, true), button(58.0, false));
        assert_eq!(
            clicks(&[&[moved.clone()], &[down.clone()], &[up.clone()]]),
            1
        );
        assert_eq!(clicks(&[&[moved.clone(), down.clone(), up.clone()]]), 1);
        let twice = [moved, down.clone(), up.clone()];
        assert_eq!(clicks(&[&twice, &[], &[], &[down], &[up]]), 2);
    }

    #[test]
    fn dragging_is_not_a_click() {
        let moved = |x| Event::PointerMoved(pos2(x, 58.0));
        let frames: [&[Event]; 4] = [
            &[moved(58.0)],
            &[button(58.0, true)],
            &[moved(90.0)],
            &[button(90.0, false)],
        ];
        assert_eq!(clicks(&frames), 0);
    }
}
