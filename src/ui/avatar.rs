//! Sali on the desktop: natural head-and-eye cursor tracking, 60-FPS interactive pick-up
//! dangling physics, real gravity free-fall back to the floor, head-pats and low-power rest.

use super::acting::{Action, Mood, Rig, pose};
use super::person::{Art, Person};
use super::theme::{self, bold};
use crate::windows;
use eframe::egui::{
    Align2, Context, CursorIcon, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2,
    ViewportCommand, pos2, vec2,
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
/// Seconds without attention before she sits down comfortably where she is.
const REST_AFTER: f64 = 6.0;
/// Seconds to sit down or stand up.
const CHANGE: f64 = 0.34;
/// Gravity acceleration in egui points / sec^2 when dropped above the floor.
const GRAVITY: f32 = 2850.0;
const BLINK_GAPS: [f64; 6] = [3.4, 4.9, 2.7, 5.6, 3.8, 4.3];

#[derive(Default)]
pub struct Avatar {
    /// Missing only in tests, which have no graphics card context.
    person: Option<Person>,
    rig: Rig,
    hair_vel: [f32; 2],
    prev_head_x: f32,
    prev_lift: f32,
    action: Option<(Action, f64)>,
    last_action_end: f64,
    changing: Option<f64>,
    needed: f64,
    idle_turn: usize,
    hovered: bool,
    passthrough: bool,

    /// Natural organic blink scheduler & human gaze attention relaxation.
    next_blink: f64,
    blink_step: usize,
    last_cursor_px: Option<(i32, i32)>,
    cursor_moved_at: f64,
    attention: f32,
    prev_aim_x: f32,

    /// 60-FPS direct pick-up carrying & pendulum swing physics.
    carrying: bool,
    os_drag: bool,
    grab_offset: Vec2,
    carry_pos: Option<Pos2>,
    drag_vel: [f32; 2],
    swing: f32,
    swing_vel: f32,

    /// Real gravity free-fall back to the floor after release.
    falling: bool,
    fall_pos: Pos2,
    fall_vel: [f32; 2],
    landed: Option<(f64, f32)>,

    /// Affectionate head-patting detector.
    last_mouse_x: Option<f32>,
    pat_charge: f32,
    pat_until: f64,
}

impl Avatar {
    pub fn new(person: Person) -> Self {
        Self {
            person: Some(person),
            attention: 1.0,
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
            Art::Sit => vec2(146.0, 248.0),
            _ => vec2(130.0, 394.0),
        }
    }

    /// Height of her mouth above the bottom of her window, in egui points.
    pub fn mouth_above_feet(&self) -> f32 {
        match self.rig.art {
            Art::Sit => 154.0,
            _ => 303.0,
        }
    }

    /// True while she is being carried in the air or falling back down to the floor.
    pub fn in_air(&self) -> bool {
        self.carrying || self.falling
    }

    /// Keeps the window empty while she is hidden; clicks go through it.
    pub fn hide(&mut self, ctx: &Context) {
        if !self.passthrough {
            self.passthrough = true;
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(true));
        }
    }

    fn update_blink(&mut self, now: f64) -> (f32, bool) {
        if self.next_blink == 0.0 {
            self.next_blink = now + 1.6;
        }
        let double = self.blink_step % BLINK_GAPS.len() == 4;
        let span = if double { 0.38 } else { 0.17 };
        if now >= self.next_blink + span {
            let gap = BLINK_GAPS[self.blink_step % BLINK_GAPS.len()];
            self.blink_step = self.blink_step.wrapping_add(1);
            self.next_blink = now + gap;
        }
        let single = |t: f32| -> f32 {
            if !(0.0..0.17).contains(&t) {
                0.0
            } else if t < 0.055 {
                (t / 0.055 * PI * 0.5).sin()
            } else {
                ((1.0 - (t - 0.055) / 0.115) * PI * 0.5).sin()
            }
        };
        let dt_b = (now - self.next_blink) as f32;
        let val = if dt_b < 0.0 {
            0.0
        } else if double {
            single(dt_b).max(single(dt_b - 0.21))
        } else {
            single(dt_b)
        };
        let imminent = now + 0.12 >= self.next_blink && now <= self.next_blink + span + 0.04;
        (val, imminent)
    }

    fn step_hair(&mut self, dt: f32) {
        let head_x = self.rig.head_look[0] * 14.0
            + self.rig.tilt * 44.0
            + self.rig.lean * 95.0
            + self.rig.hip * 0.38
            + self.rig.turn.sin() * 14.0;
        let lift = self.rig.lift + (self.rig.stretch - 1.0) * 180.0;
        let inv_dt = 1.0 / dt.max(0.004);
        let impulse_x = ((head_x - self.prev_head_x) * inv_dt * 0.045).clamp(-6.5, 6.5);
        let impulse_y = ((lift - self.prev_lift) * inv_dt * 0.020).clamp(-5.5, 5.5);
        self.prev_head_x = head_x;
        self.prev_lift = lift;

        self.hair_vel[0] -= impulse_x;
        self.hair_vel[1] += impulse_y;
        if self.falling {
            // Wind streams her messy bun & curls upward while she falls!
            self.hair_vel[1] -= 22.0 * dt;
        }

        let step = dt.min(0.033);
        for i in 0..2 {
            let accel = -182.0 * self.rig.hair[i] - 10.8 * self.hair_vel[i];
            self.hair_vel[i] += accel * step;
            self.rig.hair[i] = (self.rig.hair[i] + self.hair_vel[i] * step).clamp(-1.35, 1.35);
        }
    }

    /// Usable monitor work area around `at`, in egui points.
    fn monitor_area(scale: f32, at: Pos2) -> Rect {
        match windows::work_area((at.x * scale) as i32, (at.y * scale) as i32) {
            Some([l, t, r, b]) => Rect::from_min_max(
                pos2(l as f32 / scale, t as f32 / scale),
                pos2(r as f32 / scale, b as f32 / scale),
            ),
            None => Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0)),
        }
    }

    /// Draws Sali and returns true when clicked. Dragging picks her up and drops her with gravity.
    pub fn show(&mut self, ui: &mut Ui, mut mood: Mood) -> bool {
        let rect = ui.max_rect();
        let response = ui.interact(rect, ui.scope_id().with("person"), Sense::click_and_drag());
        let scale = ui.ctx().pixels_per_point();
        let (now, dt, window, pressed, local_ptr) = ui.input(|i| {
            (
                i.time,
                i.stable_dt.clamp(0.001, 0.06),
                i.viewport().outer_rect,
                i.pointer.any_down(),
                i.pointer.interact_pos(),
            )
        });
        let cursor_px = windows::cursor();
        let desktop_mouse = cursor_px.map(|(x, y)| pos2(x as f32, y as f32) / scale);

        // 1. Pick her up when dragged! We move the window directly via OuterPosition so she
        // animates at full 60 FPS while dangling and falls back to the floor when released.
        if response.drag_started_by(PointerButton::Primary) {
            self.carrying = true;
            self.falling = false;
            self.landed = None;
            self.action = None;
            self.os_drag = windows::primary_mouse_down();
            let win_min = window.map_or(Pos2::ZERO, |w| w.min);
            let ptr = desktop_mouse
                .unwrap_or_else(|| win_min + local_ptr.map_or(SIZE * 0.5, |p| p.to_vec2()));
            // Nudge grab point slightly downward so she visibly pops UP off the floor into your hand!
            self.grab_offset = ptr - win_min + vec2(0.0, 12.0);
            self.carry_pos = Some(ptr - self.grab_offset);
            self.drag_vel = [0.0, -240.0];
            self.hair_vel[1] += 3.2;
            if self.passthrough {
                self.passthrough = false;
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::MousePassthrough(false));
            }
            if let Some(pos) = self.carry_pos {
                ui.ctx().send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            }
        }

        if self.carrying {
            let held = if self.os_drag {
                windows::primary_mouse_down()
            } else {
                pressed
            };
            if held {
                let prev = self.carry_pos.or_else(|| window.map(|w| w.min)).unwrap_or(Pos2::ZERO);
                let target = if let Some(mouse) = desktop_mouse.filter(|_| self.os_drag) {
                    mouse - self.grab_offset
                } else if let Some(lp) = local_ptr {
                    prev + lp.to_vec2() - self.grab_offset
                } else {
                    prev
                };
                let raw_vx = (target.x - prev.x) / dt;
                let raw_vy = (target.y - prev.y) / dt;
                let blend = 1.0 - (-dt * 20.0).exp();
                self.drag_vel[0] += (raw_vx - self.drag_vel[0]) * blend;
                self.drag_vel[1] += (raw_vy - self.drag_vel[1]) * blend;
                self.carry_pos = Some(target);
                if target.distance(prev) > 0.25 {
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::OuterPosition(target));
                }

                // Damped hanging-pendulum integration for her dangling legs & body!
                let drive = (-self.drag_vel[0] / 460.0).clamp(-1.6, 1.6);
                let s_acc = (drive - self.swing) * 46.0 - self.swing_vel * 5.6;
                self.swing_vel += s_acc * dt;
                self.swing = (self.swing + self.swing_vel * dt).clamp(-1.25, 1.25);
            } else {
                // Released! Drop her back down to the floor with real gravity at this X spot.
                self.carrying = false;
                let drop_at = self
                    .carry_pos
                    .or_else(|| window.map(|w| w.min))
                    .unwrap_or(Pos2::ZERO);
                let scr = Self::monitor_area(scale, drop_at + SIZE * 0.5);
                let floor_y = scr.bottom() - SIZE.y;
                let clamped_x = drop_at
                    .x
                    .clamp(scr.left() - 40.0, (scr.right() - SIZE.x + 40.0).max(scr.left()));

                if drop_at.y < floor_y - 2.0 {
                    self.falling = true;
                    self.fall_pos = pos2(clamped_x, drop_at.y);
                    self.fall_vel = [
                        (self.drag_vel[0] * 0.35).clamp(-480.0, 480.0),
                        self.drag_vel[1].max(-180.0),
                    ];
                } else {
                    let on_floor = pos2(clamped_x, floor_y);
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::OuterPosition(on_floor));
                    self.landed = Some((now, 0.45));
                    self.blink_step = 4;
                    self.next_blink = now + 0.05;
                }
                self.drag_vel = [0.0; 2];
                self.swing = 0.0;
                self.swing_vel = 0.0;
            }
        } else if self.falling {
            let scr = Self::monitor_area(scale, self.fall_pos + SIZE * 0.5);
            let floor_y = scr.bottom() - SIZE.y;
            let min_x = scr.left() - 40.0;
            let max_x = (scr.right() - SIZE.x + 40.0).max(min_x);

            self.fall_vel[1] = (self.fall_vel[1] + GRAVITY * dt).min(2400.0);
            self.fall_vel[0] *= (-dt * 3.2).exp();
            self.fall_pos.x = (self.fall_pos.x + self.fall_vel[0] * dt).clamp(min_x, max_x);
            self.fall_pos.y += self.fall_vel[1] * dt;

            if self.fall_pos.y >= floor_y {
                self.fall_pos.y = floor_y;
                self.falling = false;
                let impact = (self.fall_vel[1] / 950.0).clamp(0.45, 1.30);
                self.landed = Some((now, impact));
                self.hair_vel[1] += 5.2 * impact;
                self.blink_step = 4;
                self.next_blink = now + 0.05;
            }
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::OuterPosition(self.fall_pos));
        }

        if let Some((t0, impact)) = self.landed {
            let elapsed = (now - t0) as f32;
            if elapsed < 1.15 {
                mood.landing = Some((elapsed, impact));
            } else {
                self.landed = None;
            }
        }

        // Compute height above the floor so her floor contact shadow fades out while lifted high.
        let current_pos = if self.carrying {
            self.carry_pos.or_else(|| window.map(|w| w.min))
        } else if self.falling {
            Some(self.fall_pos)
        } else {
            window.map(|w| w.min)
        };
        mood.ground_shadow = if let Some(pos) = current_pos {
            let scr = Self::monitor_area(scale, pos + SIZE * 0.5);
            let height_above_floor = (scr.bottom() - SIZE.y - pos.y).max(0.0);
            (1.0 - height_above_floor / 95.0).clamp(0.0, 1.0)
        } else {
            1.0
        };

        // 2. Human cursor-watching with natural idle relaxation & gaze-shift reflex blink.
        let body = self.body();
        let mut look = [0.0; 2];
        let mut hovered = response.hovered();
        let mut mouse_near = false;

        if let Some((cx, cy)) = cursor_px {
            let moved = self
                .last_cursor_px
                .is_none_or(|(px, py)| (cx - px).abs() + (cy - py).abs() >= 3);
            if moved {
                self.cursor_moved_at = now;
                self.last_cursor_px = Some((cx, cy));
            }
        }

        if let (Some(window), Some(mouse)) = (window, desktop_mouse) {
            let feet = window.center_bottom();
            let head_anchor = feet - vec2(0.0, body.y * 0.78);
            let hit_box = Rect::from_min_max(
                feet - vec2(body.x / 2.0, body.y),
                feet + vec2(body.x / 2.0, 0.0),
            );
            hovered = hit_box.contains(mouse);
            mouse_near = mouse.distance(head_anchor) < 320.0;

            // Relax gaze softly back toward the user when the cursor sits parked > 2.8s.
            let idle_cursor = now - self.cursor_moved_at;
            let target_att = if hovered || idle_cursor < 2.8 {
                1.0
            } else {
                0.22
            };
            self.attention += (target_att - self.attention) * (1.0 - (-dt * 3.5).exp());

            let away = (mouse - head_anchor) / vec2(320.0, 290.0);
            let micro_x = (now as f32 * 0.83).sin() * 0.018;
            let micro_y = (now as f32 * 1.17).cos() * 0.014;
            let raw_x = away.x.tanh() * self.attention + micro_x;
            let raw_y = away.y.tanh() * self.attention + micro_y;
            look = [raw_x.clamp(-1.0, 1.0), raw_y.clamp(-0.92, 0.92)];

            // Humans naturally blink when turning their head across a wide gaze jump!
            if (look[0] - self.prev_aim_x).abs() > 0.75 && now + 0.25 < self.next_blink {
                self.next_blink = now + 0.02;
            }
            self.prev_aim_x = look[0];

            // Gentle horizontal mouse petting across the top of her head/bun.
            let head_zone = Rect::from_min_max(
                feet - vec2(body.x * 0.52, body.y + 10.0),
                feet + vec2(body.x * 0.52, -body.y * 0.58),
            );
            if !self.in_air() && !pressed && head_zone.contains(mouse) {
                if let Some(prev_x) = self.last_mouse_x {
                    let dx = (mouse.x - prev_x).abs();
                    if (1.0..48.0).contains(&dx) {
                        self.pat_charge = (self.pat_charge + dx).min(160.0);
                        if self.pat_charge > 78.0 {
                            self.pat_until = now + 1.5;
                        }
                    }
                }
                self.last_mouse_x = Some(mouse.x);
            } else {
                self.last_mouse_x = None;
            }

            let passthrough = !hovered && !pressed && !self.in_air();
            if passthrough != self.passthrough {
                self.passthrough = passthrough;
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::MousePassthrough(passthrough));
            }
        }
        self.pat_charge = (self.pat_charge - dt * 52.0).max(0.0);
        if now < self.pat_until {
            mood.patting = ((self.pat_until - now) as f32 / 0.45).clamp(0.0, 1.0);
        }

        if self.carrying {
            mood.carrying = Some((self.drag_vel, self.swing));
        } else if self.falling {
            mood.falling = Some(self.fall_vel);
        }

        if let Some((action, start)) = self.action
            && now - start > action.seconds() as f64
        {
            self.action = None;
            self.last_action_end = now;
        }
        let busy = mood.asking
            || mood.thinking
            || mood.talking
            || self.in_air()
            || mood.landing.is_some()
            || mood.patting > 0.05;
        if busy || hovered || self.action.is_some() || !mood.resting {
            self.needed = now;
        }
        mood.resting = now - self.needed > REST_AFTER;

        if !self.in_air() && response.secondary_clicked() {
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
        let mut goal = pose((now % 3600.0) as f32, look, mood, playing);
        if hovered && !self.in_air() {
            goal.blush = goal.blush.max(0.28);
            goal.smile = goal.smile.max(0.38);
        }
        if goal.turn == 0.0 && self.rig.turn > PI {
            self.rig.turn -= TAU;
        }
        self.rig.ease_to(&goal, dt);
        self.step_hair(dt);

        let (auto_blink, blink_soon) = self.update_blink(now);
        self.rig.blink = auto_blink.max(goal.blink).clamp(0.0, 1.0);

        if self.in_air() {
            self.rig.art = Art::Stand;
            self.changing = None;
        } else if goal.art != self.rig.art && self.changing.is_none() {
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
                shown.stretch *= 1.0 - 0.28 * (t as f32 * PI).sin();
            }
        }

        if let Some(person) = self.person {
            ui.painter().add(person.paint(rect, scale, shown));
        }

        if mood.asking {
            self.bubble(ui, rect, "!");
        } else if mood.thinking {
            self.bubble(ui, rect, ["·", "··", "···"][(now * 2.5) as usize % 3]);
        } else if mood.patting > 0.2 {
            self.emote(ui, rect, "♥", now);
        } else if matches!(self.action, Some((Action::Dance, _))) {
            self.emote(ui, rect, "♪", now);
        } else if mood.landing.is_some_and(|(t, _)| t < 0.75) {
            self.emote(ui, rect, "✦", now);
        }

        // Adaptive low-CPU / low-GPU frame pacing:
        let settled = self.rig.settled(&goal);
        let active = self.in_air()
            || playing.is_some()
            || self.changing.is_some()
            || mood.talking
            || mood.thinking
            || mood.landing.is_some()
            || mood.patting > 0.05
            || blink_soon
            || !settled;
        let delay_ms = if active {
            16
        } else if !mood.resting || hovered || mouse_near {
            45
        } else {
            100
        };
        ui.ctx()
            .request_repaint_after(Duration::from_millis(delay_ms));

        let cursor = if self.carrying {
            CursorIcon::Grabbing
        } else {
            CursorIcon::PointingHand
        };
        response.on_hover_cursor(cursor).clicked() && !self.in_air()
    }

    fn bubble(&self, ui: &Ui, window: Rect, text: &str) {
        let p = ui.painter();
        let c = theme::colors(ui);
        let at = window.center_bottom() + vec2(-72.0, -self.body().y - 2.0);
        p.circle_filled(at + vec2(14.0, 12.0), 3.5, c.card);
        p.circle(at, 15.0, c.card, Stroke::new(1.2, c.accent));
        p.text(
            at,
            Align2::CENTER_CENTER,
            text,
            FontId::new(17.0, bold()),
            c.accent,
        );
    }

    fn emote(&self, ui: &Ui, window: Rect, symbol: &str, now: f64) {
        let p = ui.painter();
        let c = theme::colors(ui);
        let bob = (now as f32 * 5.0).sin() * 4.0;
        let at = window.center_bottom() + vec2(66.0, -self.body().y + 18.0 + bob);
        p.circle(at, 13.5, c.card, Stroke::new(1.2, c.line));
        p.text(
            at,
            Align2::CENTER_CENTER,
            symbol,
            FontId::new(15.0, bold()),
            c.accent,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, ViewportId};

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
    fn lifting_up_and_releasing_falls_back_to_floor_with_gravity() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx);
        let mut avatar = Avatar::default();
        let mut clicked = 0;
        let high_spot = pos2(320.0, 80.0);

        let moved = |x, y| Event::PointerMoved(pos2(x, y));
        let btn = |x, y, pressed| Event::PointerButton {
            pos: pos2(x, y),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let drag_frames: [Vec<Event>; 5] = [
            vec![moved(60.0, 60.0)],
            vec![btn(60.0, 60.0, true)],
            vec![moved(95.0, 30.0)],
            vec![moved(120.0, 15.0)],
            vec![btn(120.0, 15.0, false)],
        ];
        let mut saw_carry = false;
        let mut saw_fall = false;
        let mut saw_land = false;

        for (i, events) in drag_frames
            .iter()
            .cloned()
            .chain((0..75).map(|_| Vec::new()))
            .enumerate()
        {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                time: Some(1.0 + i as f64 * 0.03),
                events,
                ..Default::default()
            };
            input
                .viewports
                .entry(ViewportId::ROOT)
                .or_default()
                .outer_rect = Some(Rect::from_min_size(high_spot, SIZE));
            let mut output = ctx.run_ui(input, |ui| {
                clicked += avatar.show(ui, Mood::default()) as usize;
                saw_carry |= avatar.carrying;
                saw_fall |= avatar.falling;
                saw_land |= avatar.landed.is_some();
            });
            output.textures_delta.clear();
        }
        assert_eq!(clicked, 0);
        assert!(saw_carry, "avatar should dangle when lifted");
        assert!(saw_fall, "avatar should free-fall with gravity when released high up");
        assert!(saw_land, "avatar should land and bounce on the floor");
    }
}
