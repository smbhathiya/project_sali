//! Sali on the desktop: natural head-and-eye cursor tracking, hover & idle hand-waving,
//! comfortable seated interactions (no forced standing on click!), multiple standing/sitting
//! poses, collar-dangling/scared drag reactions, and clear free-fall crash-landings.

use super::acting::{Action, Mood, Rig, landing_time, pose};
use super::person::{Art, Character, Person};
use super::props::{self, Place};
use super::theme::{self, bold};
use crate::windows;
use eframe::egui::{
    Align2, Context, CursorIcon, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2,
    ViewportCommand, pos2, vec2,
};
use std::f32::consts::{PI, TAU};
use std::time::Duration;

/// How big she is. Her window and everything around her follow from this.
const SCALE: f32 = 0.85;
/// Her window at normal size. It is wide enough for her arms and legs when she falls.
pub const SIZE: Vec2 = vec2(290.0 * SCALE, 440.0 * SCALE);
/// So much of her window may leave the screen at the sides, because it is empty there.
pub const EDGE: f32 = 65.0 * SCALE;
/// How big you can make her.
pub const SIZES: std::ops::RangeInclusive<f32> = 0.6..=1.6;

/// Small, natural idle micro-actions & cozy hobbies for Sali.
const SALI_IDLES: [Action; 18] = [
    Action::Wave,
    Action::Groove,
    Action::ReadBook,
    Action::Coffee,
    Action::Giggle,
    Action::Stars,
    Action::ListenMusic,
    Action::Walk,
    Action::Sneeze,
    Action::Balloon,
    Action::WorkLaptop,
    Action::Tickle,
    Action::Dance,
    Action::Pose,
    Action::Snow,
    Action::Kiss,
    Action::Daydream,
    Action::Nap,
];
/// Breezy, artistic idle rhythm tailored for Molly.
const MOLLY_IDLES: [Action; 16] = [
    Action::Sway,
    Action::ListenMusic,
    Action::Wave,
    Action::Snow,
    Action::ReadBook,
    Action::Dance,
    Action::Stars,
    Action::Walk,
    Action::Daydream,
    Action::Bow,
    Action::WorkLaptop,
    Action::Groove,
    Action::Balloon,
    Action::Kiss,
    Action::Nap,
    Action::Sneeze,
];
/// Upbeat, sunny summer-girl idle rhythm tailored for Chloe (walking, sassy dance, posing, grooving!).
const CHLOE_IDLES: [Action; 20] = [
    Action::Dance,
    Action::Walk,
    Action::Wave,
    Action::Balloon,
    Action::Pose,
    Action::Workout,
    Action::Kiss,
    Action::Stars,
    Action::Groove,
    Action::ListenMusic,
    Action::Giggle,
    Action::Snow,
    Action::Party,
    Action::Cheer,
    Action::Bow,
    Action::ReadBook,
    Action::Twirl,
    Action::Jump,
    Action::WorkLaptop,
    Action::Daydream,
];
/// Fun active showcase moves triggered on right-click (Sali).
const SALI_SHOWCASE: [Action; 21] = [
    Action::Dance,
    Action::Kiss,
    Action::ListenMusic,
    Action::Coffee,
    Action::Stars,
    Action::ReadBook,
    Action::Party,
    Action::Balloon,
    Action::WorkLaptop,
    Action::Groove,
    Action::Bow,
    Action::Walk,
    Action::Pose,
    Action::Tickle,
    Action::Snow,
    Action::Workout,
    Action::Giggle,
    Action::Wave,
    Action::Sneeze,
    Action::Cheer,
    Action::Nap,
];
/// Character-matched showcase order for Molly.
const MOLLY_SHOWCASE: [Action; 18] = [
    Action::Dance,
    Action::ListenMusic,
    Action::Stars,
    Action::ReadBook,
    Action::Balloon,
    Action::WorkLaptop,
    Action::Kiss,
    Action::Groove,
    Action::Bow,
    Action::Walk,
    Action::Wave,
    Action::Party,
    Action::Snow,
    Action::Daydream,
    Action::Sneeze,
    Action::Cheer,
    Action::Workout,
    Action::Nap,
];
/// Character-matched showcase order for Chloe.
const CHLOE_SHOWCASE: [Action; 21] = [
    Action::Dance,
    Action::Party,
    Action::Walk,
    Action::Workout,
    Action::Stars,
    Action::Pose,
    Action::Kiss,
    Action::Groove,
    Action::ListenMusic,
    Action::Balloon,
    Action::Giggle,
    Action::Cheer,
    Action::Twirl,
    Action::Bow,
    Action::Jump,
    Action::ReadBook,
    Action::Greet,
    Action::Snow,
    Action::WorkLaptop,
    Action::Sneeze,
    Action::Nap,
];

const IDLE_GAP: f64 = 7.5;
const HOVER_WAVE_COOLDOWN: f64 = 3.6;
const CHANGE: f64 = 0.28;
/// Floaty cartoon gravity so her wind-blown falling animation is clearly visible all the way down!
const GRAVITY: f32 = 1360.0;
const MAX_FALL_SPEED: f32 = 960.0;
/// How fast she comes down when you let her go just above the floor.
const GENTLE_SPEED: f32 = 190.0;

/// Whether you put her down, `height` above the floor, or dropped her.
fn is_gentle(height: f32, speed: f32) -> bool {
    height < 110.0 && speed < 420.0
}

const BLINK_GAPS: [f64; 6] = [3.4, 4.9, 2.7, 5.6, 3.8, 4.3];

pub struct Avatar {
    pub character: Character,
    /// How big you want her, 1 is normal.
    pub zoom: f32,
    person: Option<Person>,
    rig: Rig,
    hair_vel: [f32; 2],
    prev_head_x: f32,
    prev_lift: f32,
    action: Option<(Action, f64)>,
    last_action_end: f64,
    last_hover_wave: f64,
    hovers: usize,
    changing: Option<(f64, Art, Art)>,

    /// Natural autonomous posture state: sitting is completely fine when clicked or hovered!
    seated: bool,
    alt_pose: bool,
    next_posture_shift: f64,
    next_variant_shift: f64,

    idle_turn: usize,
    showcase_turn: usize,
    hovered: bool,
    passthrough: bool,

    next_blink: f64,
    blink_step: usize,
    last_cursor_px: Option<(i32, i32)>,
    cursor_moved_at: f64,
    attention: f32,
    prev_aim_x: f32,

    press_anchor: Option<(Pos2, Pos2, bool)>,
    was_down: bool,
    carrying: bool,
    carry_panicked: bool,
    os_drag: bool,
    grab_offset: Vec2,
    carry_pos: Option<Pos2>,
    drag_vel: [f32; 2],
    swing: f32,
    swing_vel: f32,

    falling: bool,
    /// You put her down instead of dropping her.
    gently: bool,
    fall_pos: Pos2,
    fall_vel: [f32; 2],
    landed: Option<(f64, f32)>,
    walk_origin_x: Option<f32>,

    last_mouse_x: Option<f32>,
    pat_charge: f32,
    pat_until: f64,
}

impl Default for Avatar {
    fn default() -> Self {
        Self {
            character: Character::default(),
            zoom: 1.0,
            person: None,
            rig: Rig::default(),
            hair_vel: [0.0; 2],
            prev_head_x: 0.0,
            prev_lift: 0.0,
            action: None,
            last_action_end: 0.0,
            last_hover_wave: -10.0,
            hovers: 0,
            changing: None,
            seated: false,
            alt_pose: false,
            next_posture_shift: 0.0,
            next_variant_shift: 0.0,
            idle_turn: 0,
            showcase_turn: 0,
            hovered: false,
            passthrough: false,
            next_blink: 0.0,
            blink_step: 0,
            last_cursor_px: None,
            cursor_moved_at: 0.0,
            attention: 1.0,
            prev_aim_x: 0.0,
            press_anchor: None,
            was_down: false,
            carrying: false,
            carry_panicked: false,
            os_drag: false,
            grab_offset: Vec2::ZERO,
            carry_pos: None,
            drag_vel: [0.0; 2],
            swing: 0.0,
            swing_vel: 0.0,
            falling: false,
            gently: false,
            fall_pos: Pos2::ZERO,
            fall_vel: [0.0; 2],
            landed: None,
            walk_origin_x: None,
            last_mouse_x: None,
            pat_charge: 0.0,
            pat_until: 0.0,
        }
    }
}

impl Avatar {
    pub fn new(person: Person) -> Self {
        Self {
            person: Some(person),
            ..Default::default()
        }
    }

    pub fn play(&mut self, action: Action, now: f64) {
        if action.requires_standing() {
            self.seated = false;
            self.next_posture_shift = now + 26.0;
        } else if action.requires_sitting() {
            self.seated = true;
            self.next_posture_shift = now + 38.0;
        }
        self.action = Some((action, now));
        self.rig.turn = 0.0;
    }

    fn next_small_idle(&mut self) -> Action {
        self.idle_turn = self.idle_turn.wrapping_add(1);
        let list: &[Action] = match self.character {
            Character::Sali => &SALI_IDLES,
            Character::Molly => &MOLLY_IDLES,
            Character::Chloe => &CHLOE_IDLES,
        };
        list[(self.idle_turn - 1) % list.len()]
    }

    fn next_showcase(&mut self) -> Action {
        self.showcase_turn = self.showcase_turn.wrapping_add(1);
        let list: &[Action] = match self.character {
            Character::Sali => &SALI_SHOWCASE,
            Character::Molly => &MOLLY_SHOWCASE,
            Character::Chloe => &CHLOE_SHOWCASE,
        };
        list[(self.showcase_turn - 1) % list.len()]
    }

    fn art(&self) -> Art {
        self.character.art(self.rig.art)
    }

    fn scale(&self) -> f32 {
        SCALE * self.zoom
    }

    /// The size of her window.
    pub fn size(&self) -> Vec2 {
        SIZE * self.zoom
    }

    pub fn edge(&self) -> f32 {
        EDGE * self.zoom
    }

    pub fn body(&self) -> Vec2 {
        self.scale()
            * match self.art().shape() {
                Art::Sit | Art::SitCozy | Art::SitWave => vec2(200.0, 318.0),
                Art::ReadBook | Art::WorkLaptop | Art::Coffee | Art::CoffeeSip => vec2(178.0, 286.0),
                Art::MollySit | Art::MollySketch | Art::MollyLaptop => vec2(176.0, 252.0),
                Art::MollyLanded => vec2(176.0, 252.0),
                Art::Landed => vec2(206.0, 310.0),
                Art::DragDangle => vec2(144.0, 398.0),
                Art::Scared | Art::Fall | Art::MollyScared | Art::MollyFall => {
                    vec2(198.0, 365.0)
                }
                Art::Wave | Art::MollyWave => vec2(162.0, 392.0),
                Art::ListenMusic => vec2(150.0, 404.0),
                Art::Molly | Art::MollyMusic | Art::Chloe => vec2(144.0, 392.0),
                _ => vec2(138.0, 392.0),
            }
    }

    pub fn mouth_above_feet(&self) -> f32 {
        self.scale()
            * match self.art().shape() {
                Art::Sit | Art::SitCozy | Art::SitWave => 196.0,
                Art::ReadBook | Art::WorkLaptop | Art::Coffee | Art::CoffeeSip => 180.0,
                Art::MollySit | Art::MollyLanded | Art::MollySketch | Art::MollyLaptop => 170.0,
                Art::Landed => 202.0,
                Art::Molly | Art::MollyWave | Art::MollyMusic | Art::Chloe => 332.0,
                _ => 302.0,
            }
    }

    /// How far her hair reaches to each side of her mouth.
    pub fn head(&self) -> f32 {
        70.0 * self.scale()
    }

    /// Doesn't sit down or stand up while you read what she says, so that it stays in its place.
    pub fn keep_still(&mut self, now: f64) {
        self.next_posture_shift = self.next_posture_shift.max(now + 3.0);
    }

    pub fn in_air(&self) -> bool {
        self.carrying || self.falling
    }

    pub fn hide(&mut self, ctx: &Context) -> bool {
        if !self.passthrough {
            self.passthrough = true;
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(true));
            return true;
        }
        false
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
            self.hair_vel[1] -= 26.0 * dt;
        }

        let step = dt.min(0.033);
        for i in 0..2 {
            let accel = -182.0 * self.rig.hair[i] - 10.8 * self.hair_vel[i];
            self.hair_vel[i] += accel * step;
            self.rig.hair[i] = (self.rig.hair[i] + self.hair_vel[i] * step).clamp(-1.35, 1.35);
        }
    }

    fn monitor_area(scale: f32, at: Pos2) -> Rect {
        match windows::work_area((at.x * scale) as i32, (at.y * scale) as i32) {
            Some([l, t, r, b]) => Rect::from_min_max(
                pos2(l as f32 / scale, t as f32 / scale),
                pos2(r as f32 / scale, b as f32 / scale),
            ),
            None => Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0)),
        }
    }

    fn begin_carry(
        &mut self,
        ui: &mut Ui,
        start_ptr: Pos2,
        win_min: Pos2,
        os_drag: bool,
        now: f64,
        passthrough_changed: &mut bool,
    ) {
        self.carrying = true;
        self.carry_panicked = true;
        self.falling = false;
        self.landed = None;
        self.walk_origin_x = None;
        self.action = None;
        self.changing = None;
        self.seated = false;
        self.next_posture_shift = now + 24.0;
        self.rig.art = Art::Scared;
        self.os_drag = os_drag;
        self.grab_offset = start_ptr - win_min + vec2(0.0, 10.0);
        self.carry_pos = Some(start_ptr - self.grab_offset);
        self.drag_vel = [0.0, -260.0];
        self.hair_vel[1] += 3.5;
        if self.passthrough {
            self.passthrough = false;
            *passthrough_changed = true;
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        }
    }

    /// Draws Sali; returns `(clicked, passthrough_toggled)`.
    pub fn show(&mut self, ui: &mut Ui, mut mood: Mood) -> (bool, bool) {
        let rect = ui.max_rect();
        let response = ui.interact(rect, ui.scope_id().with("person"), Sense::click_and_drag());
        let scale = ui.ctx().pixels_per_point();
        let pressed = super::is_held(ui) && ui.input(|i| i.pointer.primary_down());
        let (now, dt, window, local_ptr) = ui.input(|i| {
            (
                i.time,
                i.stable_dt.clamp(0.001, 0.05),
                i.viewport().outer_rect,
                i.pointer.interact_pos(),
            )
        });
        let cursor_px = windows::cursor();
        let desktop_mouse = cursor_px.map(|(x, y)| pos2(x as f32, y as f32) / scale);
        let mut passthrough_changed = false;

        // Initialize natural posture timers on first frame.
        if self.next_posture_shift == 0.0 {
            self.next_posture_shift = now + 18.0;
            self.next_variant_shift = now + 14.0;
        }

        let body = self.body();
        let hit_now = if let (Some(win), Some(mouse)) = (window, desktop_mouse) {
            let feet = win.center_bottom();
            let hit_box = Rect::from_min_max(
                feet - vec2(body.x * 0.55, body.y),
                feet + vec2(body.x * 0.55, 0.0),
            );
            hit_box.contains(mouse)
        } else {
            response.hovered()
        };

        let os_down = windows::primary_mouse_down();
        let any_down = pressed || (os_down && (hit_now || self.press_anchor.is_some()));
        let win_min = window.map_or(Pos2::ZERO, |w| w.min);
        let current_ptr = if os_down {
            desktop_mouse
                .unwrap_or_else(|| win_min + local_ptr.map_or(self.size() * 0.5, |p| p.to_vec2()))
        } else {
            win_min + local_ptr.map_or(self.size() * 0.5, |p| p.to_vec2())
        };

        if any_down && !self.was_down && (hit_now || pressed) && !self.carrying {
            self.press_anchor = Some((current_ptr, win_min, os_down));
        }
        if !any_down {
            self.press_anchor = None;
        }
        self.was_down = any_down;

        if !self.carrying {
            if response.drag_started_by(PointerButton::Primary) && any_down {
                let (p0, w0, os) = self
                    .press_anchor
                    .unwrap_or((current_ptr, win_min, os_down));
                self.begin_carry(ui, p0, w0, os, now, &mut passthrough_changed);
            } else if let Some((p0, w0, os)) = self.press_anchor
                && current_ptr.distance(p0) > 4.5
            {
                self.begin_carry(ui, p0, w0, os, now, &mut passthrough_changed);
            }
        }

        if self.carrying {
            let held = if self.os_drag { os_down } else { pressed };
            if held {
                let prev = self
                    .carry_pos
                    .or_else(|| window.map(|w| w.min))
                    .unwrap_or(Pos2::ZERO);
                let target = if let Some(mouse) = desktop_mouse.filter(|_| self.os_drag) {
                    mouse - self.grab_offset
                } else if let Some(lp) = local_ptr {
                    prev + lp.to_vec2() - self.grab_offset
                } else {
                    prev
                };
                let raw_vx = (target.x - prev.x) / dt;
                let raw_vy = (target.y - prev.y) / dt;
                let blend = 1.0 - (-dt * 18.0).exp();
                self.drag_vel[0] += (raw_vx - self.drag_vel[0]) * blend;
                self.drag_vel[1] += (raw_vy - self.drag_vel[1]) * blend;
                self.carry_pos = Some(target);
                if target.distance(prev) > 0.25 {
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::OuterPosition(target));
                }

                // Hysteresis switch between panicked flailing (`Scared`) when yanked fast/upward
                // and limp collar-dangling (`DragDangle`) when held gently suspended!
                let speed = (self.drag_vel[0].powi(2) + self.drag_vel[1].powi(2)).sqrt();
                if speed > 290.0 || self.drag_vel[1] < -130.0 {
                    self.carry_panicked = true;
                } else if speed < 150.0 && self.drag_vel[1] > -45.0 {
                    self.carry_panicked = false;
                }

                let drive = (-self.drag_vel[0] / 440.0).clamp(-1.6, 1.6);
                let s_acc = (drive - self.swing) * 48.0 - self.swing_vel * 5.4;
                self.swing_vel += s_acc * dt;
                self.swing = (self.swing + self.swing_vel * dt).clamp(-1.25, 1.25);
            } else {
                // Released! Drop her back down to the floor with clear cartoon free-fall (`Art::Fall`)!
                self.carrying = false;
                self.press_anchor = None;
                let drop_at = self
                    .carry_pos
                    .or_else(|| window.map(|w| w.min))
                    .unwrap_or(Pos2::ZERO);
                let scr = Self::monitor_area(scale, drop_at + self.size() * 0.5);
                let floor_y = scr.bottom() - self.size().y;
                let clamped_x = drop_at
                    .x
                    .clamp(scr.left() - self.edge(), (scr.right() - self.size().x + self.edge()).max(scr.left()));

                if drop_at.y < floor_y - 3.0 {
                    self.falling = true;
                    let speed = self.drag_vel[0].hypot(self.drag_vel[1]);
                    self.gently = is_gentle((floor_y - drop_at.y) / self.zoom, speed);
                    self.rig.art = if self.gently { Art::DragDangle } else { Art::Fall };
                    self.fall_pos = pos2(clamped_x, drop_at.y);
                    // Clamp initial downward speed so she visibly falls through the air instead
                    // of flashing instantaneously to the bottom!
                    self.fall_vel = [
                        (self.drag_vel[0] * 0.30).clamp(-380.0, 380.0),
                        self.drag_vel[1].clamp(-160.0, 140.0),
                    ];
                } else {
                    let on_floor = pos2(clamped_x, floor_y);
                    self.rig.art = Art::Stand;
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::OuterPosition(on_floor));
                    self.play(Action::Bow, now);
                }
                self.drag_vel = [0.0; 2];
                self.swing = 0.0;
                self.swing_vel = 0.0;
            }
        } else if self.falling {
            let scr = Self::monitor_area(scale, self.fall_pos + self.size() * 0.5);
            let floor_y = scr.bottom() - self.size().y;
            let min_x = scr.left() - self.edge();
            let max_x = (scr.right() - self.size().x + self.edge()).max(min_x);

            self.fall_vel[1] = if self.gently {
                GENTLE_SPEED
            } else {
                (self.fall_vel[1] + GRAVITY * dt).min(MAX_FALL_SPEED)
            };
            self.fall_vel[0] *= (-dt * 2.8).exp();
            self.fall_pos.x = (self.fall_pos.x + self.fall_vel[0] * dt).clamp(min_x, max_x);
            self.fall_pos.y += self.fall_vel[1] * dt;

            if self.fall_pos.y >= floor_y {
                self.fall_pos.y = floor_y;
                self.falling = false;
                if self.gently {
                    // On her feet, with a thank-you.
                    self.play(Action::Bow, now);
                } else {
                    // Any noticeable drop triggers the dedicated splayed-legs `Art::Landed` crash pose!
                    let impact = (self.fall_vel[1] / 620.0).clamp(0.55, 1.30);
                    self.landed = Some((now, impact));
                    self.seated = false;
                    self.next_posture_shift = now + 24.0;
                    self.hair_vel[1] += 5.5 * impact;
                    self.blink_step = 4;
                    self.next_blink = now + 0.04;
                }
            }
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::OuterPosition(self.fall_pos));
        }

        if let Some((t0, impact)) = self.landed {
            let elapsed = (now - t0) as f32;
            if elapsed < landing_time(impact) {
                mood.landing = Some((elapsed, impact));
            } else {
                self.landed = None;
            }
        }

        let current_pos = if self.carrying {
            self.carry_pos.or_else(|| window.map(|w| w.min))
        } else if self.falling {
            Some(self.fall_pos)
        } else {
            window.map(|w| w.min)
        };
        mood.ground_shadow = if let Some(pos) = current_pos {
            let scr = Self::monitor_area(scale, pos + self.size() * 0.5);
            let height_above_floor = (scr.bottom() - self.size().y - pos.y).max(0.0);
            (1.0 - height_above_floor / 95.0).clamp(0.0, 1.0)
        } else {
            1.0
        };

        let mut look = [0.0; 2];
        let mut hovered = hit_now;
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
            mouse_near = mouse.distance(head_anchor) < 340.0;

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

            if (look[0] - self.prev_aim_x).abs() > 0.75 && now + 0.25 < self.next_blink {
                self.next_blink = now + 0.02;
            }
            self.prev_aim_x = look[0];

            let head_zone = Rect::from_min_max(
                feet - vec2(body.x * 0.52, body.y + 10.0),
                feet + vec2(body.x * 0.52, -body.y * 0.58),
            );
            if !self.in_air() && !any_down && head_zone.contains(mouse) {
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

            let passthrough = !hovered && !any_down && !self.in_air();
            if passthrough != self.passthrough {
                self.passthrough = passthrough;
                passthrough_changed = true;
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::MousePassthrough(passthrough));
            }
        } else {
            hovered = response.hovered();
        }
        self.pat_charge = (self.pat_charge - dt * 52.0).max(0.0);
        if now < self.pat_until {
            mood.patting = ((self.pat_until - now) as f32 / 0.45).clamp(0.0, 1.0);
        }

        if self.carrying {
            mood.carrying = Some((self.drag_vel, self.swing, self.carry_panicked));
        } else if self.falling && self.gently {
            // Still held, until her feet are on the floor.
            mood.carrying = Some(([0.0; 2], 0.0, false));
        } else if self.falling {
            mood.falling = Some(self.fall_vel);
        }

        if let Some((action, start)) = self.action
            && now - start > action.seconds() as f64
        {
            if action == Action::Walk
                && let (Some(ox), Some(win)) = (self.walk_origin_x.take(), window)
            {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::OuterPosition(pos2(ox, win.min.y)));
            }
            self.action = None;
            self.last_action_end = now;
        }

        // Smooth desktop floor strolling during `Action::Walk`!
        if let (Some((Action::Walk, start)), Some(win)) = (self.action, window)
            && !self.in_air()
        {
            let origin_x = *self.walk_origin_x.get_or_insert(win.min.x);
            let t = ((now - start) as f32 / Action::Walk.seconds()).clamp(0.0, 1.0);
            let scr = Self::monitor_area(scale, win.center());
            let min_x = scr.left() - self.edge() * 0.5;
            let max_x = (scr.right() - self.size().x + self.edge() * 0.5).max(min_x);
            let walk_x = (origin_x + 56.0 * (t * TAU).sin()).clamp(min_x, max_x);
            if (walk_x - win.min.x).abs() > 0.4 {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::OuterPosition(pos2(walk_x, win.min.y)));
            }
        } else if !matches!(self.action, Some((Action::Walk, _))) {
            self.walk_origin_x = None;
        }

        // Autonomous natural posture & pose-variant life:
        // Clicking or hovering her does NOT force her to stand up! She sits or stands naturally,
        // shifting comfortably between pose variants (`Stand`/`StandRelax` and `Sit`/`SitCozy`).
        let busy = mood.asking
            || mood.thinking
            || mood.talking
            || mood.listening
            || self.in_air()
            || mood.landing.is_some()
            || mood.patting > 0.05;

        if !self.in_air() && mood.landing.is_none() && self.action.is_none() && self.changing.is_none() {
            if now >= self.next_variant_shift {
                self.alt_pose = !self.alt_pose;
                self.next_variant_shift = now + if self.seated { 22.0 } else { 17.0 };
            }
            if mood.sleepy && !busy {
                self.seated = true;
            } else if now >= self.next_posture_shift && !hovered {
                self.seated = !self.seated;
                self.next_posture_shift = now + if self.seated { 36.0 } else { 22.0 };
            }
        }
        mood.character = self.character;
        mood.resting = self.seated;
        mood.alt_pose = self.alt_pose;

        // Right-click triggers fun active showcase moves; hovering triggers a real visual hand-wave
        // (from her current sitting OR standing posture!); idle triggers subtle small actions & waves!
        if !self.in_air() && response.secondary_clicked() {
            let action = self.next_showcase();
            self.play(action, now);
        } else if self.action.is_none() && !busy {
            if hovered && !self.hovered && now - self.last_hover_wave > HOVER_WAVE_COOLDOWN {
                self.last_hover_wave = now;
                self.hovers += 1;
                let tickles = self.character == Character::Sali && self.hovers.is_multiple_of(3);
                self.play(if tickles { Action::Tickle } else { Action::Wave }, now);
            } else if !mood.sleepy && now - self.last_action_end > IDLE_GAP {
                let action = self.next_small_idle();
                self.play(action, now);
            }
        }
        self.hovered = hovered;

        let playing = self.action.map(|(a, start)| (a, (now - start) as f32));
        let mut goal = pose((now % 3600.0) as f32, look, mood, playing);
        if hovered && !self.in_air() {
            goal.blush = goal.blush.max(0.28);
            goal.smile = goal.smile.max(0.40);
        }
        if goal.turn == 0.0 && self.rig.turn > PI {
            self.rig.turn -= TAU;
        }
        self.rig.ease_to(&goal, dt);
        self.step_hair(dt);

        let (auto_blink, blink_soon) = self.update_blink(now);
        self.rig.blink = auto_blink.max(goal.blink).clamp(0.0, 1.0);

        // Instant pose transitions for air/landing/same-posture variants; crouch transition only
        // when standing up from sitting or sitting down from standing!
        let desired_art = if self.carrying {
            if self.carry_panicked {
                Art::Scared
            } else {
                Art::DragDangle
            }
        } else if self.falling {
            Art::Fall
        } else {
            goal.art
        };

        let aerial_or_impact = matches!(
            self.rig.art,
            Art::Scared | Art::DragDangle | Art::Fall
        ) || matches!(
            desired_art,
            Art::Scared | Art::DragDangle | Art::Fall
        );

        let mut shown = self.rig;
        if aerial_or_impact {
            self.rig.art = desired_art;
            shown.art = desired_art;
            self.changing = None;
        } else {
            match self.changing {
                Some((start, from_art, to_art)) => {
                    if desired_art.is_low() != to_art.is_low() {
                        self.changing = Some((now, self.rig.art, desired_art));
                    } else {
                        self.changing = Some((start, from_art, desired_art));
                    }
                }
                None => {
                    if self.rig.art.is_low() != desired_art.is_low() {
                        self.changing = Some((now, self.rig.art, desired_art));
                    } else {
                        self.rig.art = desired_art;
                        shown.art = desired_art;
                    }
                }
            }

            if let Some((start, from_art, to_art)) = self.changing {
                let t = (now - start) / CHANGE;
                if t >= 1.0 {
                    self.rig.art = to_art;
                    shown.art = to_art;
                    self.changing = None;
                } else {
                    let current = if t < 0.5 { from_art } else { to_art };
                    self.rig.art = current;
                    shown.art = current;
                    shown.stretch *= 1.0 - 0.14 * (t as f32 * PI).sin();
                }
            }
        }

        shown.art = self.character.art(shown.art);
        if let Some(person) = &self.person {
            ui.painter().add(person.paint(rect, scale, shown));
        }

        if let Some((action, t)) = playing {
            let feet = rect.center_bottom() - vec2(0.0, 3.0 * self.scale());
            let place = Place {
                mouth: feet - vec2(0.0, self.mouth_above_feet()),
                top: feet - vec2(0.0, self.body().y - 8.0 * self.scale()),
                feet,
                scale: self.scale(),
            };
            props::draw(ui.painter(), action, t, &place);
        }

        if self.carrying {
            self.emote(ui, rect, if self.carry_panicked { "!!" } else { "?!" }, now);
        } else if self.falling && !self.gently {
            self.emote(ui, rect, "!!", now);
        } else if mood.asking {
            self.bubble(ui, rect, "!");
        } else if mood.thinking {
            self.bubble(ui, rect, ["·", "··", "···"][(now * 2.5) as usize % 3]);
        } else if mood.landing.is_some_and(|(t, imp)| imp > 0.48 && t < 1.55) {
            self.emote(ui, rect, "?!", now);
        }

        let settled = self.rig.settled(&goal);
        let active = self.in_air()
            || self.press_anchor.is_some()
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
        } else if hovered || mouse_near {
            36
        } else {
            75
        };
        ui.ctx()
            .request_repaint_after(Duration::from_millis(delay_ms));

        let cursor = if self.carrying {
            CursorIcon::Grabbing
        } else {
            CursorIcon::PointingHand
        };
        let clicked = response.on_hover_cursor(cursor).clicked() && !self.in_air();
        (clicked, passthrough_changed)
    }

    fn bubble(&self, ui: &Ui, window: Rect, text: &str) {
        let p = ui.painter();
        let c = theme::colors(ui);
        let at = window.center_bottom() + vec2(-72.0 * self.scale(), -self.body().y - 2.0);
        p.circle_filled(at + vec2(14.0, 12.0), 3.5, c.paper);
        p.circle(at, 15.0, c.paper, Stroke::new(1.2, c.accent));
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
        let at = window.center_bottom() + vec2(66.0 * self.scale(), -self.body().y + 18.0 + bob);
        p.circle(at, 13.5, c.paper, Stroke::new(1.2, c.line));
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
                count += avatar.show(ui, Mood::default()).0 as usize;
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
    fn clicking_while_sitting_keeps_her_comfortably_seated() {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx);
        let mut avatar = Avatar::default();
        avatar.seated = true;
        avatar.rig.art = Art::Sit;

        let moved = Event::PointerMoved(pos2(100.0, 250.0));
        let down = Event::PointerButton {
            pos: pos2(100.0, 250.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let up = Event::PointerButton {
            pos: pos2(100.0, 250.0),
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        };
        let mut clicked = false;
        for (i, events) in [vec![moved], vec![down], vec![up], vec![]].into_iter().enumerate() {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                time: Some(5.0 + i as f64 * 0.04),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                clicked |= avatar.show(ui, Mood::default()).0;
            });
            output.textures_delta.clear();
        }
        assert!(clicked);
        assert!(avatar.seated && avatar.rig.art.is_sitting());
    }

    #[test]
    fn lifting_up_shows_drag_pose_and_releasing_falls_into_crash_landed_pose() {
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
            vec![moved(110.0, 120.0)],
            vec![btn(110.0, 120.0, true)],
            vec![moved(115.0, 70.0)],
            vec![moved(120.0, 30.0)],
            vec![btn(120.0, 30.0, false)],
        ];
        let mut saw_drag_pose = false;
        let mut saw_fall = false;
        let mut saw_crash_land = false;

        for (i, events) in drag_frames
            .iter()
            .cloned()
            .chain((0..140).map(|_| Vec::new()))
            .enumerate()
        {
            let at = high_spot
                + [
                    vec2(110.0, 120.0),
                    vec2(110.0, 120.0),
                    vec2(115.0, 70.0),
                    vec2(120.0, 30.0),
                ][i.min(3)];
            windows::PRETEND.set(Some(((at.x as i32, at.y as i32), (1..4).contains(&i))));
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
                clicked += avatar.show(ui, Mood::default()).0 as usize;
                saw_drag_pose |= avatar.carrying
                    && matches!(avatar.rig.art, Art::Scared | Art::DragDangle);
                saw_fall |= avatar.falling && avatar.rig.art == Art::Fall;
                saw_crash_land |= avatar.rig.art == Art::Landed;
            });
            output.textures_delta.clear();
        }
        windows::PRETEND.set(None);
        assert_eq!(clicked, 0);
        assert!(saw_drag_pose, "dragging must switch to scared or dangle pose");
        assert!(saw_fall, "dropping must switch to falling pose");
        assert!(saw_crash_land, "touchdown must show crash-landed pose, not sit.png");
    }

    #[test]
    fn she_always_falls_after_a_fast_drag() {
        lost_release(false);
    }

    #[test]
    fn a_quick_flick_does_not_leave_her_hanging() {
        lost_release(true);
    }

    fn lost_release(flick: bool) {
        let ctx = Context::default();
        crate::ui::theme::install(&ctx);
        let mut avatar = Avatar::default();
        let mut window = pos2(600.0, 500.0);
        let mut now = 1.0;
        let mut frame = |avatar: &mut Avatar, mouse: Pos2, down: bool, events: Vec<Event>| {
            windows::PRETEND.set(Some(((mouse.x as i32, mouse.y as i32), down)));
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                time: Some(now),
                events,
                ..Default::default()
            };
            now += 0.02;
            let root = input.viewports.entry(ViewportId::ROOT).or_default();
            root.outer_rect = Some(Rect::from_min_size(window, SIZE));
            let mut output = ctx.run_ui(input, |ui| {
                avatar.show(ui, Mood::default());
            });
            output.textures_delta.clear();
            for command in &output.viewport_output[&ViewportId::ROOT].commands {
                if let ViewportCommand::OuterPosition(at) = command {
                    window = *at;
                }
            }
            window
        };
        let local = pos2(120.0, 300.0);
        let start = window_point(pos2(600.0, 500.0), local);
        let press = Event::PointerButton {
            pos: local,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        frame(&mut avatar, start, false, vec![Event::PointerMoved(local)]);
        if flick {
            frame(&mut avatar, start, false, vec![press, Event::PointerGone]);
            for _ in 0..30 {
                frame(&mut avatar, start + vec2(300.0, 0.0), false, vec![]);
            }
            for i in 0..20 {
                let at = local + vec2(i as f32, 0.0);
                let mouse = window_point(pos2(600.0, 500.0), at);
                frame(&mut avatar, mouse, false, vec![Event::PointerMoved(at)]);
                assert!(!avatar.carrying, "nobody is holding her");
            }
            windows::PRETEND.set(None);
            return;
        }
        frame(&mut avatar, start, true, vec![press]);
        let high = start - vec2(0.0, 400.0);
        frame(&mut avatar, high, true, vec![Event::PointerGone]);
        let held = frame(&mut avatar, high, true, vec![]);
        assert!(avatar.carrying && held.y < 150.0);

        let mut landed = held;
        for _ in 0..160 {
            landed = frame(&mut avatar, high, false, vec![]);
        }
        assert!(!avatar.in_air() && landed.y > held.y + 100.0);

        for i in 0..30 {
            let at = local + vec2(i as f32, 0.0);
            let mouse = window_point(landed, at);
            frame(&mut avatar, mouse, false, vec![Event::PointerMoved(at)]);
            assert!(!avatar.in_air(), "nobody is holding her");
        }
        windows::PRETEND.set(None);
    }

    #[test]
    fn each_girl_uses_her_own_pictures() {
        let mut avatar = Avatar::default();
        avatar.character = Character::Molly;
        for (logical, expected) in [
            (Art::Stand, Art::Molly),
            (Art::Wave, Art::MollyWave),
            (Art::Sit, Art::MollySit),
            (Art::ReadBook, Art::MollySketch),
            (Art::ListenMusic, Art::MollyMusic),
            (Art::WorkLaptop, Art::MollyLaptop),
            (Art::Scared, Art::MollyScared),
            (Art::Fall, Art::MollyFall),
        ] {
            avatar.rig.art = logical;
            assert_eq!(avatar.art(), expected, "{logical:?}");
            let body = avatar.body();
            assert!(body.x < SIZE.x && body.y < SIZE.y - 20.0, "{expected:?}");
        }

        avatar.character = Character::Chloe;
        for (logical, expected) in [
            (Art::Stand, Art::Chloe),
            (Art::Wave, Art::ChloeWave),
            (Art::Scared, Art::ChloeScared),
            (Art::Fall, Art::ChloeFall),
            (Art::Sit, Art::ChloeSit),
        ] {
            avatar.rig.art = logical;
            assert_eq!(avatar.art(), expected, "{logical:?}");
            let body = avatar.body();
            assert!(body.x < SIZE.x && body.y < SIZE.y - 20.0, "{expected:?}");
        }
    }

    #[test]
    fn putting_her_down_is_not_dropping_her() {
        assert!(is_gentle(0.0, 0.0) && is_gentle(80.0, 200.0));
        assert!(!is_gentle(300.0, 0.0), "from high up she falls");
        assert!(!is_gentle(60.0, 900.0), "thrown");
    }

    #[test]
    fn every_pose_fits_her_window() {
        let mut avatar = Avatar::default();
        for art in Art::ALL {
            avatar.rig.art = art;
            let body = avatar.body();
            assert!(body.x < SIZE.x && body.y < SIZE.y - 20.0, "{art:?}");
        }
        for zoom in [*SIZES.start(), *SIZES.end()] {
            avatar.rig.art = Art::Fall;
            avatar.zoom = zoom;
            assert!(avatar.body().y < avatar.size().y && avatar.edge() * 2.0 < avatar.size().x);
        }
    }

    fn window_point(window: Pos2, local: Pos2) -> Pos2 {
        window + local.to_vec2()
    }
}
