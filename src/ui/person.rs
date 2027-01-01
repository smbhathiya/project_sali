//! Draws the 3D person with the graphics card.

use super::acting::{Rig, unit};
use eframe::egui::{PaintCallback, Rect, Vec2};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::sync::Arc;

/// Height of the visible area in metres, with room above her head for raised arms.
pub const VIEW_HEIGHT: f32 = 2.16;

#[derive(Clone, Copy)]
pub struct Person {
    program: glow::Program,
    vertices: glow::VertexArray,
}

const VERTEX: &str = "#version 330
out vec2 uv;
void main() {
    uv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2) * 2.0 - 1.0;
    gl_Position = vec4(uv, 0.0, 1.0);
}";

impl Person {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        // SAFETY: called on the window thread while its OpenGL context is current.
        unsafe {
            let program = gl.create_program()?;
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, include_str!("person.frag")),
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
            Ok(Self {
                program,
                vertices: gl.create_vertex_array()?,
            })
        }
    }

    pub fn paint(self, rect: Rect, pixels_per_point: f32, rig: Rig) -> PaintCallback {
        let half = Vec2::new(rect.width() / rect.height(), 1.0) * VIEW_HEIGHT / 2.0;
        let pixel = VIEW_HEIGHT / (rect.height() * pixels_per_point);
        let draw = move |gl: &glow::Context| {
            // SAFETY: egui calls this with its context current and restores its own state after.
            unsafe {
                gl.use_program(Some(self.program));
                gl.bind_vertex_array(Some(self.vertices));
                let at = |name| gl.get_uniform_location(self.program, name);
                gl.uniform_2_f32(at("half_size").as_ref(), half.x, half.y);
                gl.uniform_2_f32(at("look").as_ref(), rig.look[0], rig.look[1]);
                gl.uniform_2_f32(at("hips").as_ref(), rig.hips[0], rig.hips[1]);
                gl.uniform_3_f32_slice(at("body").as_ref(), &rig.body);
                for (name, pair) in [
                    ("elbow", rig.elbows()),
                    ("wrist", rig.wrist),
                    ("fingers", rig.fingers.map(unit)),
                    ("palm", rig.palm.map(unit)),
                    ("knee", rig.knees()),
                    ("ankle", rig.ankle),
                ] {
                    gl.uniform_3_f32_slice(at(name).as_ref(), pair.as_flattened());
                }
                gl.uniform_1_f32_slice(at("spread").as_ref(), &rig.spread);
                for (name, value) in [
                    ("pixel", pixel),
                    ("time", rig.time),
                    ("tilt", rig.tilt),
                    ("smile", rig.smile),
                    ("talk", rig.talk),
                    ("blink", rig.blink),
                ] {
                    gl.uniform_1_f32(at(name).as_ref(), value);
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
