//! The liquid-glass surface behind everything in the panel.

use super::liquid;
use eframe::egui::{PaintCallback, Pos2, Ui, Vec2};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Glass {
    program: glow::Program,
    vertices: glow::VertexArray,
}

impl Glass {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        // SAFETY: called on the window thread while its OpenGL context is current.
        unsafe {
            Ok(Self {
                program: liquid::program(gl, include_str!("glass.frag"))?,
                vertices: gl.create_vertex_array()?,
            })
        }
    }

    /// Fills the window except for `margin`. The tail goes from inside the body to its tip.
    pub fn paint(&self, ui: &Ui, margin: f32, tail: Option<(Pos2, Pos2)>, worry: f32) {
        let rect = ui.max_rect();
        let half = rect.size() / 2.0;
        let body = half - Vec2::splat(margin);
        let [from, tip] = tail.map_or([Vec2::ZERO; 2], |(from, tip)| {
            [from - rect.center(), tip - rect.center()]
        });
        let glass = *self;
        let (time, pixel) = (
            (ui.input(|i| i.time) % 3600.0) as f32,
            1.0 / ui.ctx().pixels_per_point(),
        );
        let dark = ui.visuals().dark_mode;
        let draw = move |gl: &glow::Context| {
            // SAFETY: egui calls this with its OpenGL context current.
            unsafe {
                gl.use_program(Some(glass.program));
                gl.bind_vertex_array(Some(glass.vertices));
                let at = |name| gl.get_uniform_location(glass.program, name);
                gl.uniform_2_f32(at("half_win").as_ref(), half.x, half.y);
                gl.uniform_2_f32(at("body").as_ref(), body.x, body.y);
                gl.uniform_4_f32(at("tail").as_ref(), from.x, from.y, tip.x, tip.y);
                for (name, value) in [
                    ("has_tail", if tail.is_some() { 1.0 } else { 0.0 }),
                    ("px_size", pixel),
                    ("time", time),
                    ("dark", if dark { 1.0 } else { 0.0 }),
                    ("worry", worry),
                ] {
                    gl.uniform_1_f32(at(name).as_ref(), value);
                }
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
        };
        ui.painter().add(PaintCallback {
            rect,
            callback: Arc::new(CallbackFn::new(move |_, painter| draw(painter.gl()))),
        });
    }
}
