//! Draws Sali's artwork with the graphics card.

use super::acting::Rig;
use eframe::egui::{PaintCallback, Rect};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::sync::Arc;

/// Height of the visible area in art pixels, with room above her head for jumps.
const VIEW_HEIGHT: f32 = 1700.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Art {
    #[default]
    Stand,
    Sit,
    Back,
}

/// Where things are in one picture, in pixels of the 1024 x 1536 original.
struct Layout {
    ground: [f32; 2],
    scale: f32,
    neck: [f32; 2],
    skin: [f32; 2],
    /// Face angle, then centre and half size of both eyes and the mouth.
    face: Option<(f32, [f32; 8], [f32; 4])>,
}

impl Art {
    fn png(self) -> &'static [u8] {
        match self {
            Self::Stand => include_bytes!("../../assets/stand.png"),
            Self::Sit => include_bytes!("../../assets/sit.png"),
            Self::Back => include_bytes!("../../assets/back.png"),
        }
    }

    fn layout(self) -> Layout {
        match self {
            Self::Stand => Layout {
                ground: [490.0, 1510.0],
                scale: 1.0,
                neck: [535.0, 290.0],
                skin: [519.0, 196.0],
                face: Some((
                    -0.29,
                    [490.0, 193.0, 21.0, 15.0, 549.0, 176.0, 16.0, 14.0],
                    [538.0, 231.0, 27.0, 9.0],
                )),
            },
            Self::Sit => Layout {
                ground: [520.0, 1515.0],
                scale: 0.57,
                neck: [545.0, 510.0],
                skin: [566.0, 322.0],
                face: Some((
                    -0.27,
                    [503.0, 324.0, 36.0, 25.0, 614.0, 291.0, 28.0, 24.0],
                    [592.0, 395.0, 48.0, 15.0],
                )),
            },
            Self::Back => Layout {
                ground: [485.0, 1485.0],
                scale: 1.0,
                neck: [510.0, 300.0],
                skin: [0.0, 0.0],
                face: None,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub struct Person {
    program: glow::Program,
    vertices: glow::VertexArray,
    art: [glow::Texture; 3],
}

const VERTEX: &str = "#version 330
out vec2 uv;
void main() {
    uv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2) * 2.0 - 1.0;
    gl_Position = vec4(uv, 0.0, 1.0);
}";

/// SAFETY: the OpenGL context must be current on this thread.
unsafe fn load(gl: &glow::Context, art: Art) -> Result<glow::Texture, String> {
    let image = image::load_from_memory(art.png()).map_err(|e| e.to_string())?;
    let mut image = image.into_rgba8();
    // Multiply by alpha first, so that soft edges don't pick up stray colours.
    for p in image.pixels_mut() {
        let a = p[3] as u32;
        for c in &mut p.0[..3] {
            *c = (*c as u32 * a / 255) as u8;
        }
    }
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            image.width() as i32,
            image.height() as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(image.as_raw())),
        );
        gl.generate_mipmap(glow::TEXTURE_2D);
        for (name, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
        }
        Ok(texture)
    }
}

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
            let art = [
                load(gl, Art::Stand)?,
                load(gl, Art::Sit)?,
                load(gl, Art::Back)?,
            ];
            Ok(Self {
                program,
                vertices: gl.create_vertex_array()?,
                art,
            })
        }
    }

    pub fn paint(self, rect: Rect, pixels_per_point: f32, rig: Rig) -> PaintCallback {
        let half = VIEW_HEIGHT / 2.0;
        let pixel = VIEW_HEIGHT / (rect.height() * pixels_per_point);
        let half_view = [half * rect.width() / rect.height(), half];
        // Turned away from us, we see her back.
        let facing = rig.turn.cos();
        let art = if facing < 0.0 && rig.art == Art::Stand {
            Art::Back
        } else {
            rig.art
        };
        let turn = if facing.abs() < 0.06 {
            0.06
        } else {
            facing.abs()
        };
        let at_art = art.layout();
        let draw = move |gl: &glow::Context| {
            // SAFETY: egui calls this with its context current and restores its own state after.
            unsafe {
                gl.use_program(Some(self.program));
                gl.bind_vertex_array(Some(self.vertices));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.art[art as usize]));
                let at = |name| gl.get_uniform_location(self.program, name);
                gl.uniform_1_i32(at("art").as_ref(), 0);
                for (name, [x, y]) in [
                    ("half_view", half_view),
                    ("ground", at_art.ground),
                    ("neck", at_art.neck),
                    ("skin", at_art.skin),
                    ("look", rig.look),
                ] {
                    gl.uniform_2_f32(at(name).as_ref(), x, y);
                }
                let (angle, eyes, mouth) = at_art.face.unwrap_or_default();
                gl.uniform_4_f32_slice(at("eyes").as_ref(), &eyes);
                gl.uniform_4_f32_slice(at("mouth").as_ref(), &mouth);
                for (name, value) in [
                    ("has_face", at_art.face.is_some() as u8 as f32),
                    ("face_angle", angle),
                    ("scale", at_art.scale),
                    ("turn", turn),
                    ("pixel", pixel),
                    ("shift", rig.shift),
                    ("lift", rig.lift),
                    ("lean", rig.lean),
                    ("stretch", rig.stretch),
                    ("tilt", rig.tilt),
                    ("breath", rig.breath),
                    ("blink", rig.blink),
                    ("talk", rig.talk),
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
