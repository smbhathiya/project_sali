//! The default Professional Avatar: an interactive top-center Liquid-Glass Pill (Dynamic Island)
//! with viscoelastic surface tension, magnetic cursor bulge, click ripples and fluid aurora core.

use super::acting::{Action, Mood};
use super::theme::{self, icon};
use crate::windows;
use eframe::egui::{
    Align2, Color32, Context, CursorIcon, PaintCallback, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
    ViewportCommand, pos2, vec2,
};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::sync::Arc;
use std::time::Duration;

/// Transparent window canvas at top-center, giving the liquid pill room to stretch & ripple.
pub const SIZE: Vec2 = vec2(280.0, 96.0);

/// Radius of the microphone button.
const MICROPHONE: f32 = 11.0;

const VERTEX: &str = "#version 330
out vec2 uv;
void main() {
    uv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2) * 2.0 - 1.0;
    gl_Position = vec4(uv, 0.0, 1.0);
}";

#[derive(Clone, Copy)]
struct Uniforms {
    half_win: Option<glow::UniformLocation>,
    px_size: Option<glow::UniformLocation>,
    pill_half: Option<glow::UniformLocation>,
    offset: Option<glow::UniformLocation>,
    skew_vel: Option<glow::UniformLocation>,
    cursor: Option<glow::UniformLocation>,
    cursor_pull: Option<glow::UniformLocation>,
    ripple: Option<glow::UniformLocation>,
    ripple_amp: Option<glow::UniformLocation>,
    time: Option<glow::UniformLocation>,
    hover: Option<glow::UniformLocation>,
    talk: Option<glow::UniformLocation>,
    think: Option<glow::UniformLocation>,
    ask: Option<glow::UniformLocation>,
    worry: Option<glow::UniformLocation>,
}

#[derive(Clone, Copy)]
pub struct LiquidShader {
    program: glow::Program,
    vertices: glow::VertexArray,
    u: Uniforms,
}

#[derive(Clone, Copy)]
struct FrameParams {
    half_win: [f32; 2],
    px_size: f32,
    pill_half: [f32; 2],
    offset: [f32; 2],
    skew_vel: [f32; 2],
    cursor: [f32; 2],
    cursor_pull: f32,
    ripple: f32,
    ripple_amp: f32,
    time: f32,
    hover: f32,
    talk: f32,
    think: f32,
    ask: f32,
    worry: f32,
}

/// Builds a program that runs `fragment` over the whole painted area.
///
/// # Safety
/// The OpenGL context must be current.
pub unsafe fn program(gl: &glow::Context, fragment: &str) -> Result<glow::Program, String> {
    // SAFETY: the caller made the context current.
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [
            (glow::VERTEX_SHADER, VERTEX),
            (glow::FRAGMENT_SHADER, fragment),
        ] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, source);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        Ok(program)
    }
}

impl LiquidShader {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        // SAFETY: called on the window thread while its OpenGL context is current.
        unsafe {
            let program = program(gl, include_str!("liquid.frag"))?;
            let loc = |name| gl.get_uniform_location(program, name);
            let u = Uniforms {
                half_win: loc("half_win"),
                px_size: loc("px_size"),
                pill_half: loc("pill_half"),
                offset: loc("offset"),
                skew_vel: loc("skew_vel"),
                cursor: loc("cursor"),
                cursor_pull: loc("cursor_pull"),
                ripple: loc("ripple"),
                ripple_amp: loc("ripple_amp"),
                time: loc("time"),
                hover: loc("hover"),
                talk: loc("talk"),
                think: loc("think"),
                ask: loc("ask"),
                worry: loc("worry"),
            };
            Ok(Self {
                program,
                vertices: gl.create_vertex_array()?,
                u,
            })
        }
    }

    fn paint(self, rect: Rect, p: FrameParams) -> PaintCallback {
        let u = self.u;
        let draw = move |gl: &glow::Context| {
            // SAFETY: egui invokes this with its OpenGL context current.
            unsafe {
                gl.use_program(Some(self.program));
                gl.bind_vertex_array(Some(self.vertices));
                for (loc, [x, y]) in [
                    (u.half_win, p.half_win),
                    (u.pill_half, p.pill_half),
                    (u.offset, p.offset),
                    (u.skew_vel, p.skew_vel),
                    (u.cursor, p.cursor),
                ] {
                    gl.uniform_2_f32(loc.as_ref(), x, y);
                }
                for (loc, val) in [
                    (u.px_size, p.px_size),
                    (u.cursor_pull, p.cursor_pull),
                    (u.ripple, p.ripple),
                    (u.ripple_amp, p.ripple_amp),
                    (u.time, p.time),
                    (u.hover, p.hover),
                    (u.talk, p.talk),
                    (u.think, p.think),
                    (u.ask, p.ask),
                    (u.worry, p.worry),
                ] {
                    gl.uniform_1_f32(loc.as_ref(), val);
                }
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
        };
        PaintCallback {
            rect,
            callback: Arc::new(CallbackFn::new(move |_, painter| draw(painter.gl()))),
        }
    }
}

/// What a click on the pill hit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Body,
    Microphone,
}

pub struct Liquid {
    shader: Option<LiquidShader>,
    pill_half: [f32; 2],
    half_vel: [f32; 2],
    offset: [f32; 2],
    offset_vel: [f32; 2],
    cursor_rel: [f32; 2],
    cursor_pull: f32,
    hover: f32,
    talk: f32,
    think: f32,
    ask: f32,
    worry: f32,
    ripple_at: Option<f64>,
    passthrough: bool,
    /// Show the microphone. The PC has one.
    pub microphone: bool,
    /// The microphone is on for "Hey Sali", and a thin ring says so.
    pub waits: bool,
    /// How loud you are, from 0 to 1.
    pub level: f32,
    woke_at: Option<f64>,

    /// Interactive drag: stretches with liquid tension first, then detaches smoothly if pulled far.
    dragging: bool,
    os_drag: bool,
    detached: bool,
    grab_offset: Vec2,
    win_pos: Option<Pos2>,
    drag_vel: [f32; 2],
}

impl Default for Liquid {
    fn default() -> Self {
        Self {
            shader: None,
            pill_half: [64.0, 17.0],
            half_vel: [0.0; 2],
            offset: [0.0; 2],
            offset_vel: [0.0; 2],
            cursor_rel: [0.0; 2],
            cursor_pull: 0.0,
            hover: 0.0,
            talk: 0.0,
            think: 0.0,
            ask: 0.0,
            worry: 0.0,
            ripple_at: None,
            passthrough: false,
            microphone: false,
            waits: false,
            level: 0.0,
            woke_at: None,
            dragging: false,
            os_drag: false,
            detached: false,
            grab_offset: Vec2::ZERO,
            win_pos: None,
            drag_vel: [0.0; 2],
        }
    }
}

impl Liquid {
    pub fn new(shader: LiquidShader) -> Self {
        Self {
            shader: Some(shader),
            ..Default::default()
        }
    }

    pub fn trigger_ripple(&mut self, now: f64, impulse_y: f32) {
        self.ripple_at = Some(now);
        self.half_vel[0] += 130.0;
        self.half_vel[1] -= 55.0;
        self.offset_vel[1] += impulse_y;
    }

    pub fn play(&mut self, action: Action, now: f64) {
        let bounce = match action {
            Action::Jump | Action::Greet => -140.0,
            Action::Dance | Action::Spin => 110.0,
            _ => 70.0,
        };
        self.trigger_ripple(now, bounce);
        if matches!(action, Action::Spin | Action::Dance) {
            self.offset_vel[0] += 135.0;
        }
    }

    /// Current visual pill bounds size, for docking the speech-bubble panel cleanly beneath it.
    pub fn pill_size(&self) -> Vec2 {
        vec2(self.pill_half[0] * 2.0, self.pill_half[1] * 2.0)
    }

    /// The microphone at the right end, for a window with its middle at `center`.
    fn microphone(&self, center: Pos2) -> Pos2 {
        center + Vec2::from(self.offset) + vec2(self.pill_half[0] - MICROPHONE - 4.0, 0.0)
    }

    fn hit(&self, center: Pos2, at: Option<Pos2>) -> Hit {
        match at {
            Some(at) if self.microphone && at.distance(self.microphone(center)) <= MICROPHONE + 3.0 => Hit::Microphone,
            _ => Hit::Body,
        }
    }

    /// Nothing is painted behind it: the pill itself is its button.
    fn paint_microphone(&self, ui: &Ui, listening: bool, pointed: bool, now: f64) {
        let at = self.microphone(ui.max_rect().center());
        let p = ui.painter();
        if listening {
            let ink = if pointed { Color32::WHITE } else { Color32::from_rgb(0xBF, 0xE3, 0xFF) };
            return theme::wave(p, at, vec2(19.0, 20.0), self.level, now, ink);
        }
        let ink = if pointed { Color32::WHITE } else { Color32::from_gray(200) };
        let size = if pointed { 15.5 } else { 14.0 };
        p.text(at, Align2::CENTER_CENTER, icon::MIC, theme::icon_font(size), ink);
        if self.waits {
            let breath = (now * 1.6).sin() as f32 * 0.5 + 0.5;
            let ring = Color32::from_rgb(0xBF, 0xE3, 0xFF).gamma_multiply(0.35 + 0.4 * breath);
            p.circle_stroke(at, MICROPHONE, Stroke::new(1.2, ring));
        }
    }

    /// Somebody said "Hey Sali": light runs out from the pill.
    pub fn wake(&mut self, now: f64) {
        self.trigger_ripple(now, -60.0);
        self.half_vel[0] += 260.0;
        self.woke_at = Some(now);
    }

    fn paint_wake(&mut self, ui: &Ui, now: f64) {
        const TIME: f32 = 1.1;
        let Some(at) = self.woke_at else { return };
        let age = (now - at) as f32 / TIME;
        if age >= 1.0 {
            self.woke_at = None;
            return;
        }
        let center = ui.max_rect().center() + Vec2::from(self.offset);
        let colors = [(0x7C, 0xC8, 0xFF), (0xB7, 0x9C, 0xFF), (0xFF, 0xA9, 0xD6)];
        for (i, (r, g, b)) in colors.into_iter().enumerate() {
            let part = age * 1.35 - i as f32 * 0.16;
            if !(0.0..1.0).contains(&part) {
                continue;
            }
            let out = 1.0 - (1.0 - part).powi(3);
            let pill = Rect::from_center_size(center, self.pill_size()).expand(out * 20.0);
            let color = Color32::from_rgb(r, g, b).gamma_multiply((1.0 - part) * 0.9);
            let line = Stroke::new(3.2 - 2.0 * part, color);
            let round = pill.height() * 0.5;
            ui.painter().rect_stroke(pill, round, line, StrokeKind::Middle);
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// True if the user dragged the liquid pill away from its default top-center dock.
    pub fn is_detached(&self) -> bool {
        self.detached
    }

    pub fn reset_dock(&mut self) {
        self.detached = false;
        self.win_pos = None;
    }

    pub fn hide(&mut self, ctx: &Context) -> bool {
        if !self.passthrough {
            self.passthrough = true;
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(true));
            return true;
        }
        false
    }

    /// Top-center dock position on `screen`.
    pub fn top_center_home(screen: Rect) -> Pos2 {
        pos2(screen.center().x - SIZE.x * 0.5, screen.top() + 2.0)
    }

    /// Draws the interactive Liquid Pill; returns what was clicked, and whether the
    /// passthrough changed.
    pub fn show(&mut self, ui: &mut Ui, mood: Mood, panel_open: bool) -> (Option<Hit>, bool) {
        let rect = ui.max_rect();
        let response = ui.interact(rect, ui.scope_id().with("liquid_pill"), Sense::click_and_drag());
        let scale = ui.ctx().pixels_per_point();
        let really = super::is_held(ui);
        let (now, dt, window, pressed, local_ptr) = ui.input(|i| {
            (
                i.time,
                i.stable_dt.clamp(0.001, 0.06),
                i.viewport().outer_rect,
                i.pointer.any_down() && really,
                i.pointer.interact_pos(),
            )
        });
        let desktop_mouse = windows::cursor().map(|(x, y)| pos2(x as f32, y as f32) / scale);
        let mut passthrough_changed = false;

        // Interactive liquid drag: stretches like surface tension near its dock, or detaches smoothly!
        if response.drag_started_by(PointerButton::Primary) && really {
            self.dragging = true;
            self.os_drag = windows::primary_mouse_down();
            let win_min = window.map_or(Pos2::ZERO, |w| w.min);
            let ptr = desktop_mouse
                .unwrap_or_else(|| win_min + local_ptr.map_or(SIZE * 0.5, |p| p.to_vec2()));
            self.grab_offset = ptr - win_min;
            self.win_pos = Some(win_min);
            self.trigger_ripple(now, 45.0);
            if self.passthrough {
                self.passthrough = false;
                passthrough_changed = true;
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::MousePassthrough(false));
            }
        }

        if self.dragging {
            let held = if self.os_drag {
                windows::primary_mouse_down()
            } else {
                pressed
            };
            if held {
                let cur_win = self.win_pos.or_else(|| window.map(|w| w.min)).unwrap_or(Pos2::ZERO);
                let desired = if let Some(mouse) = desktop_mouse.filter(|_| self.os_drag) {
                    mouse - self.grab_offset
                } else if let Some(lp) = local_ptr {
                    cur_win + lp.to_vec2() - self.grab_offset
                } else {
                    cur_win
                };

                // Check distance from top-center dock for elastic surface-tension snap!
                let scr = match windows::work_area(
                    ((desired.x + SIZE.x * 0.5) * scale) as i32,
                    ((desired.y + SIZE.y * 0.5) * scale) as i32,
                ) {
                    Some([l, t, r, b]) => Rect::from_min_max(
                        pos2(l as f32 / scale, t as f32 / scale),
                        pos2(r as f32 / scale, b as f32 / scale),
                    ),
                    None => Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0)),
                };
                let home = Self::top_center_home(scr);
                let pull_vec = desired - home;

                if !self.detached && pull_vec.length() < 34.0 {
                    // Viscoelastic tether: window stays docked while the liquid stretches toward cursor!
                    self.offset[0] = (pull_vec.x * 0.72).clamp(-26.0, 26.0);
                    self.offset[1] = (pull_vec.y * 0.72).clamp(-18.0, 22.0);
                    self.drag_vel = [pull_vec.x * 8.0, pull_vec.y * 8.0];
                } else {
                    if !self.detached {
                        self.detached = true;
                        self.trigger_ripple(now, -60.0);
                    }
                    let raw_vx = (desired.x - cur_win.x) / dt;
                    let raw_vy = (desired.y - cur_win.y) / dt;
                    let k = 1.0 - (-dt * 18.0).exp();
                    self.drag_vel[0] += (raw_vx - self.drag_vel[0]) * k;
                    self.drag_vel[1] += (raw_vy - self.drag_vel[1]) * k;
                    self.win_pos = Some(desired);
                    if desired.distance(cur_win) > 0.25 {
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::OuterPosition(desired));
                    }
                }
            } else {
                self.dragging = false;
                // Snap back into the top-center dock if dropped nearby!
                if let Some(pos) = self.win_pos.or_else(|| window.map(|w| w.min)) {
                    let scr = match windows::work_area(
                        ((pos.x + SIZE.x * 0.5) * scale) as i32,
                        ((pos.y + SIZE.y * 0.5) * scale) as i32,
                    ) {
                        Some([l, t, r, b]) => Rect::from_min_max(
                            pos2(l as f32 / scale, t as f32 / scale),
                            pos2(r as f32 / scale, b as f32 / scale),
                        ),
                        None => Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1040.0)),
                    };
                    let home = Self::top_center_home(scr);
                    if pos.distance(home) < 56.0 {
                        self.detached = false;
                        self.win_pos = None;
                        ui.ctx().send_viewport_cmd(ViewportCommand::OuterPosition(home));
                    }
                }
                self.trigger_ripple(now, -75.0);
                self.drag_vel = [0.0; 2];
            }
        }

        // Cursor proximity & magnetic meniscus pull
        let mut hovered = response.hovered();
        let mut target_pull = 0.0;
        if let (Some(win), Some(mouse)) = (window, desktop_mouse) {
            let center = win.center() + vec2(self.offset[0], self.offset[1]);
            let rel = mouse - win.center();
            self.cursor_rel = [rel.x, rel.y];
            let dx = (mouse.x - center.x).abs() - self.pill_half[0];
            let dy = (mouse.y - center.y).abs() - self.pill_half[1];
            let edge_dist = vec2(dx.max(0.0), dy.max(0.0)).length() + dx.max(dy).min(0.0);

            hovered = edge_dist < 8.0;
            if edge_dist < 38.0 {
                target_pull = (1.0 - (edge_dist + 8.0) / 46.0).clamp(0.0, 1.0);
            }
            let passthrough = !hovered && !pressed && !self.dragging;
            if passthrough != self.passthrough {
                self.passthrough = passthrough;
                passthrough_changed = true;
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::MousePassthrough(passthrough));
            }
        }

        // Spring-damped capsule morphing (expands fluidly on hover, chat, or open panel)
        let active_state = hovered || panel_open || mood.asking;
        let goal_half = if mood.talking || mood.thinking || mood.listening {
            [92.0, 20.5]
        } else if active_state {
            [84.0, 19.5]
        } else {
            [62.0, 16.5]
        };

        let step = dt.min(0.033);
        for i in 0..2 {
            let acc = (goal_half[i] - self.pill_half[i]) * 210.0 - self.half_vel[i] * 17.5;
            self.half_vel[i] += acc * step;
            self.pill_half[i] += self.half_vel[i] * step;

            if !self.dragging || self.detached {
                let o_acc = -self.offset[i] * 240.0 - self.offset_vel[i] * 15.0;
                self.offset_vel[i] += o_acc * step;
                self.offset[i] += self.offset_vel[i] * step;
            }
        }

        let ease = |v: &mut f32, target: f32, speed: f32| {
            *v += (target - *v) * (1.0 - (-dt * speed).exp());
        };
        ease(&mut self.cursor_pull, target_pull, 16.0);
        ease(&mut self.hover, if hovered || panel_open { 1.0 } else { 0.0 }, 12.0);
        ease(&mut self.talk, if mood.talking || mood.listening { 1.0 } else { 0.0 }, 14.0);
        ease(&mut self.think, if mood.thinking { 1.0 } else { 0.0 }, 10.0);
        ease(&mut self.ask, if mood.asking { 1.0 } else { 0.0 }, 12.0);
        ease(&mut self.worry, mood.worry, 6.0);

        let (ripple, ripple_amp) = if let Some(t0) = self.ripple_at {
            let age = (now - t0) as f32;
            if age < 0.85 {
                (age / 0.85, 1.0 - age / 0.85)
            } else {
                self.ripple_at = None;
                (0.0, 0.0)
            }
        } else {
            (0.0, 0.0)
        };

        if let Some(shader) = self.shader {
            let params = FrameParams {
                half_win: [rect.width() * 0.5, rect.height() * 0.5],
                px_size: 1.0 / scale,
                pill_half: self.pill_half,
                offset: self.offset,
                skew_vel: self.drag_vel,
                cursor: self.cursor_rel,
                cursor_pull: self.cursor_pull,
                ripple,
                ripple_amp,
                time: (now % 3600.0) as f32,
                hover: self.hover,
                talk: self.talk,
                think: self.think,
                ask: self.ask,
                worry: self.worry,
            };
            ui.painter().add(shader.paint(rect, params));
        }

        let center = rect.center();
        let pointed = hovered && self.hit(center, response.hover_pos()) == Hit::Microphone;
        if self.microphone {
            self.paint_microphone(ui, mood.listening, pointed, now);
        }
        self.paint_wake(ui, now);

        let hit = self.hit(center, response.interact_pointer_pos());
        let right_clicked = response.secondary_clicked();
        let clicked = response
            .on_hover_cursor(if self.dragging {
                CursorIcon::Grabbing
            } else {
                CursorIcon::PointingHand
            })
            .clicked()
            && !self.dragging;
        if clicked {
            self.trigger_ripple(now, 55.0);
        }
        if right_clicked && !self.dragging {
            self.trigger_ripple(now, -90.0);
            self.offset_vel[0] += 110.0;
        }

        // Ultra-low CPU/GPU adaptive frame pacing:
        // - 60 FPS (16 ms) while hovered, dragging, rippling, morphing, talking or thinking
        // - 10 FPS (100 ms) when resting quietly at top-center (~0.0% CPU & GPU!)
        let springs_moving = self.half_vel[0].abs() > 0.5
            || self.half_vel[1].abs() > 0.5
            || self.offset[0].abs() > 0.3
            || self.offset[1].abs() > 0.3
            || self.cursor_pull > 0.02
            || ripple_amp > 0.01;
        let lively = self.dragging
            || hovered
            || mood.talking
            || mood.listening
            || mood.thinking
            || mood.asking
            || self.woke_at.is_some()
            || springs_moving;
        ui.ctx()
            .request_repaint_after(Duration::from_millis(if lively { 16 } else { 100 }));

        (clicked.then_some(hit), passthrough_changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_microphone_is_only_at_the_right_end() {
        let mut pill = Liquid::default();
        let center = pos2(140.0, 48.0);
        let end = center + vec2(pill.pill_half[0] - 14.0, 0.0);
        assert_eq!(pill.hit(center, Some(end)), Hit::Body, "no microphone");
        pill.microphone = true;
        for half in [[62.0, 16.5], [92.0, 20.5]] {
            pill.pill_half = half;
            let end = center + vec2(half[0] - 14.0, 0.0);
            assert_eq!(pill.hit(center, Some(end)), Hit::Microphone);
            assert_eq!(pill.hit(center, Some(center)), Hit::Body);
            let left = center - vec2(half[0] - 14.0, 0.0);
            assert_eq!(pill.hit(center, Some(left)), Hit::Body);
            assert!(half[0] - MICROPHONE - 4.0 + MICROPHONE < half[0]);
        }
        assert_eq!(pill.hit(center, None), Hit::Body);
    }
}
