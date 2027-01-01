//! The standing girl: follows the mouse, blinks, acts and shows when Claude is working.

use super::acting::{Action, Mood, Rig, pose};
use super::person::{Person, VIEW_HEIGHT};
use super::theme::bold;
use crate::windows;
use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Rect, Sense, Stroke, Ui, Vec2, ViewportCommand, pos2, vec2,
};
use std::time::Duration;

pub const SIZE: Vec2 = vec2(220.0, 430.0);
/// The part of the window her body fills when she stands still.
pub const BODY: Vec2 = vec2(104.0, 368.0);
/// Moves she makes on her own, in turn, when nothing else happens.
const IDLE: [Action; 5] = [
    Action::LookAround,
    Action::Stretch,
    Action::Wave,
    Action::Shrug,
    Action::Dance,
];
const IDLE_GAP: f64 = 14.0;

#[derive(Default)]
pub struct Avatar {
    /// Missing only in tests, which have no graphics card context.
    person: Option<Person>,
    rig: Rig,
    action: Option<(Action, f64)>,
    last_action_end: f64,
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
    }

    fn next_idle(&mut self) -> Action {
        self.idle_turn += 1;
        IDLE[(self.idle_turn - 1) % IDLE.len()]
    }

    /// Draws Sali and returns true when clicked. Dragging moves the window.
    pub fn show(&mut self, ui: &mut Ui, mood: Mood) -> bool {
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

        let mut look = [0.0; 2];
        let mut hovered = response.hovered();
        if let (Some(window), Some((x, y))) = (window, windows::cursor()) {
            let mouse = pos2(x as f32, y as f32) / scale;
            let eyes = pos2(window.center().x, window.bottom() - BODY.y * 0.9);
            let away = (mouse - eyes) / 420.0;
            look = [away.x.tanh() * 0.75, away.y.tanh() * 0.42];
            // Clicks beside her body go to whatever is behind this window.
            let feet = window.center_bottom();
            let body = Rect::from_min_max(
                feet - vec2(BODY.x / 2.0, BODY.y),
                feet + vec2(BODY.x / 2.0, 0.0),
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
            self.rig.body[0] %= std::f32::consts::TAU;
            if self.rig.body[0] > std::f32::consts::PI {
                self.rig.body[0] -= std::f32::consts::TAU;
            }
        }
        let busy = mood.asking || mood.thinking || mood.talking;
        if response.secondary_clicked() {
            let action = self.next_idle();
            self.play(action, now);
        } else if self.action.is_none() && !busy {
            if hovered && !self.hovered {
                self.play(Action::Wave, now);
            } else if now - self.last_action_end > IDLE_GAP {
                let action = self.next_idle();
                self.play(action, now);
            }
        }
        self.hovered = hovered;

        let playing = self.action.map(|(a, start)| (a, (now - start) as f32));
        let time = (now % 3600.0) as f32;
        let goal = pose(time, look, mood, playing);
        self.rig.ease_to(goal, 1.0 - (-dt * 11.0).exp());
        let phase = (now % 4.3) as f32;
        self.rig.blink = (1.0 - (phase - 0.09).abs() / 0.09).max(goal.blink).max(0.0);
        self.rig.time = time;

        if let Some(person) = self.person {
            ui.painter().add(person.paint(rect, scale, self.rig));
        }
        if mood.asking {
            bubble(ui, rect, "!");
        } else if mood.thinking {
            bubble(ui, rect, ["·", "··", "···"][(now * 2.5) as usize % 3]);
        }
        // Breathing needs fewer frames than acting.
        let frame = if playing.is_some() || mood.talking {
            33
        } else {
            60
        };
        ui.ctx().request_repaint_after(Duration::from_millis(frame));
        response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
}

/// A small speech bubble beside the head.
fn bubble(ui: &Ui, window: Rect, text: &str) {
    let p = ui.painter();
    let metre = window.height() / VIEW_HEIGHT;
    let c = window.center_bottom() + vec2(-0.27, -1.82) * metre;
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
