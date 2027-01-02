//! Draws Sali's character artwork with the graphics card using lazy on-demand texture loading
//! (zero Girl textures decoded while running the default Liquid Pill) and cached uniform locations.

use super::acting::Rig;
use eframe::egui::{PaintCallback, Rect};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex};

/// Height of the visible area in art pixels, with room above her head for jumps & waving hands.
const VIEW_HEIGHT: f32 = 1700.0;

/// Who stands on the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Character {
    #[default]
    Sali,
    /// The one with the white flower in her hair.
    Molly,
}

impl Character {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sali => "Sali",
            Self::Molly => "Molly",
        }
    }

    /// Her picture for a pose. Molly has one picture, so she stays on her feet and only moves.
    pub fn art(self, pose: Art) -> Art {
        match self {
            Self::Sali => pose,
            Self::Molly => Art::Molly,
        }
    }

    pub fn can_sit(self) -> bool {
        self.art(Art::Sit).is_sitting()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Art {
    #[default]
    Stand,
    StandRelax,
    Wave,
    Sit,
    SitCozy,
    SitWave,
    Back,
    DragDangle,
    Scared,
    Fall,
    Landed,
    /// Molly, standing.
    Molly,
}

/// Where anatomical & facial landmarks sit in the 1024 x 1536 reference coordinate space.
struct Layout {
    ground: [f32; 2],
    /// Makes her head as big as in the standing picture.
    scale: f32,
    hips_y: f32,
    neck: [f32; 2],
    bun: [f32; 3],
    skin_color: [f32; 3],
    eye_bias: [f32; 2],
    wave_pivot: [f32; 4],
    /// Face angle (radians), then centre & half-size of both eyes and the mouth.
    face: Option<(f32, [f32; 8], [f32; 4])>,
}

impl Art {
    pub const COUNT: usize = 12;
    #[cfg(test)]
    pub const ALL: [Self; Self::COUNT] = [
        Self::Stand,
        Self::StandRelax,
        Self::Wave,
        Self::Sit,
        Self::SitCozy,
        Self::SitWave,
        Self::Back,
        Self::DragDangle,
        Self::Scared,
        Self::Fall,
        Self::Landed,
        Self::Molly,
    ];

    pub fn is_sitting(self) -> bool {
        matches!(self, Self::Sit | Self::SitCozy | Self::SitWave)
    }

    pub fn is_low(self) -> bool {
        matches!(self, Self::Sit | Self::SitCozy | Self::SitWave | Self::Landed)
    }

    pub fn png(self) -> &'static [u8] {
        match self {
            Self::Stand => include_bytes!("../../assets/stand.png"),
            Self::StandRelax => include_bytes!("../../assets/stand_relax.png"),
            Self::Wave => include_bytes!("../../assets/wave.png"),
            Self::Sit => include_bytes!("../../assets/sit.png"),
            Self::SitCozy => include_bytes!("../../assets/sit_cozy.png"),
            Self::SitWave => include_bytes!("../../assets/sit_wave.png"),
            Self::Back => include_bytes!("../../assets/back.png"),
            Self::DragDangle => include_bytes!("../../assets/drag_dangle.png"),
            Self::Scared => include_bytes!("../../assets/scared.png"),
            Self::Fall => include_bytes!("../../assets/fall.png"),
            Self::Landed => include_bytes!("../../assets/landed.png"),
            Self::Molly => include_bytes!("../../assets/molly.png"),
        }
    }

    fn layout(self) -> Layout {
        match self {
            Self::Stand => Layout {
                ground: [485.0, 1516.0],
                scale: 1.0,
                hips_y: 850.0,
                neck: [524.0, 442.0],
                bun: [350.0, 102.0, 125.0],
                skin_color: [0.986, 0.764, 0.653],
                eye_bias: [-0.34, -0.05],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.255,
                    [493.0, 286.0, 40.0, 25.5, 606.0, 256.0, 33.0, 24.5],
                    [574.0, 350.0, 45.0, 12.5],
                )),
            },
            Self::StandRelax => Layout {
                ground: [480.0, 1516.0],
                scale: 1.0,
                hips_y: 850.0,
                neck: [524.0, 442.0],
                bun: [350.0, 102.0, 125.0],
                skin_color: [0.986, 0.764, 0.653],
                eye_bias: [-0.34, -0.05],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.255,
                    [493.0, 286.0, 40.0, 25.5, 606.0, 256.0, 33.0, 24.5],
                    [574.0, 350.0, 45.0, 12.5],
                )),
            },
            Self::Wave => Layout {
                ground: [485.0, 1516.0],
                scale: 1.0,
                hips_y: 850.0,
                neck: [524.0, 442.0],
                bun: [350.0, 102.0, 125.0],
                skin_color: [0.986, 0.764, 0.653],
                eye_bias: [-0.34, -0.05],
                wave_pivot: [736.0, 545.0, 185.0, 1.0],
                face: Some((
                    -0.255,
                    [493.0, 286.0, 40.0, 25.5, 606.0, 256.0, 33.0, 24.5],
                    [574.0, 350.0, 45.0, 12.5],
                )),
            },
            Self::Molly => Layout {
                ground: [500.0, 1517.0],
                scale: 1.0,
                hips_y: 660.0,
                neck: [540.0, 312.0],
                // Her hair hangs down, so there is no bun to bounce.
                bun: [-2000.0, -2000.0, 1.0],
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.34, 0.0],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.335,
                    [484.5, 169.0, 26.5, 17.5, 566.0, 141.0, 22.0, 16.5],
                    [551.0, 208.0, 37.0, 10.5],
                )),
            },
            Self::Sit => Layout {
                ground: [512.0, 1456.0],
                scale: 0.80,
                hips_y: 1170.0,
                neck: [500.0, 685.0],
                bun: [485.0, 155.0, 145.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.0],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.018,
                    [416.0, 478.0, 49.0, 33.0, 581.0, 476.0, 49.0, 33.0],
                    [500.5, 584.0, 67.0, 15.0],
                )),
            },
            Self::SitCozy => Layout {
                ground: [515.0, 1460.0],
                scale: 0.80,
                hips_y: 1180.0,
                neck: [472.0, 675.0],
                bun: [555.0, 155.0, 150.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [-0.22, -0.10],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.268,
                    [426.0, 456.0, 49.0, 34.0, 579.0, 498.0, 47.0, 33.0],
                    [474.0, 566.0, 62.0, 15.0],
                )),
            },
            Self::SitWave => Layout {
                ground: [512.0, 1456.0],
                scale: 0.80,
                hips_y: 1170.0,
                neck: [500.0, 685.0],
                bun: [485.0, 155.0, 145.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.0],
                wave_pivot: [232.0, 825.0, 275.0, -1.0],
                face: Some((
                    -0.018,
                    [416.0, 478.0, 49.0, 33.0, 581.0, 476.0, 49.0, 33.0],
                    [500.5, 584.0, 67.0, 15.0],
                )),
            },
            Self::Back => Layout {
                ground: [512.0, 1516.0],
                scale: 1.0,
                hips_y: 860.0,
                neck: [495.0, 445.0],
                bun: [600.0, 125.0, 145.0],
                skin_color: [0.0, 0.0, 0.0],
                eye_bias: [0.0, 0.0],
                wave_pivot: [0.0; 4],
                face: None,
            },
            Self::DragDangle => Layout {
                ground: [512.0, 1490.0],
                scale: 1.07,
                hips_y: 865.0,
                neck: [535.0, 475.0],
                bun: [415.0, 118.0, 130.0],
                skin_color: [0.960, 0.735, 0.620],
                eye_bias: [0.12, -0.05],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.108,
                    [504.0, 335.0, 41.0, 29.0, 614.0, 323.0, 35.0, 28.0],
                    [580.0, 405.0, 28.0, 12.0],
                )),
            },
            Self::Scared => Layout {
                ground: [514.0, 1465.0],
                scale: 1.08,
                hips_y: 885.0,
                neck: [518.0, 520.0],
                bun: [435.0, 145.0, 130.0],
                skin_color: [0.960, 0.735, 0.620],
                eye_bias: [0.0, -0.05],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.02,
                    [478.0, 382.0, 43.0, 33.0, 596.0, 385.0, 38.0, 32.0],
                    [538.0, 472.0, 44.0, 22.0],
                )),
            },
            Self::Fall => Layout {
                ground: [525.0, 1480.0],
                scale: 1.12,
                hips_y: 900.0,
                neck: [520.0, 575.0],
                bun: [435.0, 185.0, 145.0],
                skin_color: [0.960, 0.735, 0.620],
                eye_bias: [0.0, 0.12],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.04,
                    [482.0, 448.0, 44.0, 35.0, 598.0, 455.0, 38.0, 33.0],
                    [540.0, 535.0, 44.0, 24.0],
                )),
            },
            Self::Landed => Layout {
                ground: [512.0, 1454.0],
                scale: 0.87,
                hips_y: 1120.0,
                neck: [498.0, 635.0],
                bun: [455.0, 175.0, 140.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.0],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.015,
                    [434.0, 462.0, 46.0, 33.0, 566.0, 460.0, 46.0, 33.0],
                    [500.0, 558.0, 40.0, 16.0],
                )),
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Uniforms {
    art: Option<glow::UniformLocation>,
    half_view: Option<glow::UniformLocation>,
    pixel: Option<glow::UniformLocation>,
    ground: Option<glow::UniformLocation>,
    scale: Option<glow::UniformLocation>,
    hips_y: Option<glow::UniformLocation>,
    neck: Option<glow::UniformLocation>,
    bun: Option<glow::UniformLocation>,
    skin_color: Option<glow::UniformLocation>,
    shift: Option<glow::UniformLocation>,
    hip: Option<glow::UniformLocation>,
    lift: Option<glow::UniformLocation>,
    lean: Option<glow::UniformLocation>,
    stretch: Option<glow::UniformLocation>,
    turn: Option<glow::UniformLocation>,
    turn_sin: Option<glow::UniformLocation>,
    tilt_rot: Option<glow::UniformLocation>,
    look: Option<glow::UniformLocation>,
    head_look: Option<glow::UniformLocation>,
    breath: Option<glow::UniformLocation>,
    hair: Option<glow::UniformLocation>,
    has_face: Option<glow::UniformLocation>,
    face_rot: Option<glow::UniformLocation>,
    eye_bias: Option<glow::UniformLocation>,
    eyes: Option<glow::UniformLocation>,
    mouth: Option<glow::UniformLocation>,
    blink: Option<glow::UniformLocation>,
    talk: Option<glow::UniformLocation>,
    vowel: Option<glow::UniformLocation>,
    smile: Option<glow::UniformLocation>,
    brow: Option<glow::UniformLocation>,
    blush: Option<glow::UniformLocation>,
    ground_shadow: Option<glow::UniformLocation>,
    wave_pivot: Option<glow::UniformLocation>,
    arm_wave: Option<glow::UniformLocation>,
}

#[derive(Clone)]
pub struct Person {
    program: glow::Program,
    vertices: glow::VertexArray,
    art: Arc<Mutex<[Option<glow::Texture>; Art::COUNT]>>,
    u: Uniforms,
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
            let loc = |name| gl.get_uniform_location(program, name);
            let u = Uniforms {
                art: loc("art"),
                half_view: loc("half_view"),
                pixel: loc("pixel"),
                ground: loc("ground"),
                scale: loc("scale"),
                hips_y: loc("hips_y"),
                neck: loc("neck"),
                bun: loc("bun"),
                skin_color: loc("skin_color"),
                shift: loc("shift"),
                hip: loc("hip"),
                lift: loc("lift"),
                lean: loc("lean"),
                stretch: loc("stretch"),
                turn: loc("turn"),
                turn_sin: loc("turn_sin"),
                tilt_rot: loc("tilt_rot"),
                look: loc("look"),
                head_look: loc("head_look"),
                breath: loc("breath"),
                hair: loc("hair"),
                has_face: loc("has_face"),
                face_rot: loc("face_rot"),
                eye_bias: loc("eye_bias"),
                eyes: loc("eyes"),
                mouth: loc("mouth"),
                blink: loc("blink"),
                talk: loc("talk"),
                vowel: loc("vowel"),
                smile: loc("smile"),
                brow: loc("brow"),
                blush: loc("blush"),
                ground_shadow: loc("ground_shadow"),
                wave_pivot: loc("wave_pivot"),
                arm_wave: loc("arm_wave"),
            };
            Ok(Self {
                program,
                vertices: gl.create_vertex_array()?,
                art: Arc::new(Mutex::new([None; Art::COUNT])),
                u,
            })
        }
    }

    pub fn paint(&self, rect: Rect, pixels_per_point: f32, rig: Rig) -> PaintCallback {
        let half = VIEW_HEIGHT / 2.0;
        let pixel = VIEW_HEIGHT / (rect.height() * pixels_per_point);
        let half_view = [half * rect.width() / rect.height(), half];
        let facing = rig.turn.cos();
        let turn_sin = rig.turn.sin();
        let art = if facing < 0.0 && matches!(rig.art, Art::Stand | Art::StandRelax | Art::Wave) {
            Art::Back
        } else {
            rig.art
        };
        let turn = facing.abs().max(0.06);
        let at_art = art.layout();
        let (angle, eyes, mouth) = at_art.face.unwrap_or_default();
        let tilt_rot = [(-rig.tilt).cos(), (-rig.tilt).sin()];
        let face_rot = [angle.cos(), angle.sin()];
        let has_face = if at_art.face.is_some() { 1.0 } else { 0.0 };
        let u = self.u;
        let program = self.program;
        let vertices = self.vertices;
        let textures = Arc::clone(&self.art);

        let draw = move |gl: &glow::Context| {
            // SAFETY: egui calls this with its context current and restores its own state after.
            unsafe {
                let mut slots = textures.lock().unwrap();
                let tex = match slots[art as usize] {
                    Some(t) => t,
                    None => {
                        let Ok(loaded) = load(gl, art) else { return };
                        slots[art as usize] = Some(loaded);
                        loaded
                    }
                };
                drop(slots);

                gl.use_program(Some(program));
                gl.bind_vertex_array(Some(vertices));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.uniform_1_i32(u.art.as_ref(), 0);

                for (loc, [x, y]) in [
                    (u.half_view, half_view),
                    (u.ground, at_art.ground),
                    (u.neck, at_art.neck),
                    (u.tilt_rot, tilt_rot),
                    (u.look, rig.look),
                    (u.head_look, rig.head_look),
                    (u.hair, rig.hair),
                    (u.face_rot, face_rot),
                    (u.eye_bias, at_art.eye_bias),
                ] {
                    gl.uniform_2_f32(loc.as_ref(), x, y);
                }
                for (loc, [x, y, z]) in [
                    (u.bun, at_art.bun),
                    (u.skin_color, at_art.skin_color),
                ] {
                    gl.uniform_3_f32(loc.as_ref(), x, y, z);
                }
                gl.uniform_4_f32_slice(u.eyes.as_ref(), &eyes);
                gl.uniform_4_f32_slice(u.mouth.as_ref(), &mouth);
                gl.uniform_4_f32_slice(u.wave_pivot.as_ref(), &at_art.wave_pivot);

                for (loc, value) in [
                    (u.has_face, has_face),
                    (u.scale, at_art.scale),
                    (u.hips_y, at_art.hips_y),
                    (u.turn, turn),
                    (u.turn_sin, turn_sin),
                    (u.pixel, pixel),
                    (u.shift, rig.shift),
                    (u.hip, rig.hip),
                    (u.lift, rig.lift),
                    (u.lean, rig.lean),
                    (u.stretch, rig.stretch),
                    (u.breath, rig.breath),
                    (u.blink, rig.blink),
                    (u.talk, rig.talk),
                    (u.vowel, rig.vowel),
                    (u.smile, rig.smile),
                    (u.brow, rig.brow),
                    (u.blush, rig.blush),
                    (u.ground_shadow, rig.ground_shadow),
                    (u.arm_wave, rig.arm_wave),
                ] {
                    gl.uniform_1_f32(loc.as_ref(), value);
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
