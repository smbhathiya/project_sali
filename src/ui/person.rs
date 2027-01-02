//! Draws Sali's character artwork with the graphics card using lazy on-demand texture loading
//! (zero Girl textures decoded while running the default Liquid Pill) and cached uniform locations.

use super::acting::Rig;
use eframe::egui::{PaintCallback, Rect};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex};

/// Height of the visible area in art pixels, with room above her head for jumps & waving hands.
const VIEW_HEIGHT: f32 = 1700.0 * 490.0 / 440.0;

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

    /// Her picture for a pose.
    pub fn art(self, pose: Art) -> Art {
        match self {
            Self::Sali => pose,
            Self::Molly => match pose {
                Art::Wave | Art::SitWave => Art::MollyWave,
                Art::Sit | Art::SitCozy | Art::Coffee => Art::MollySit,
                Art::Sleep => Art::MollySleep,
                Art::Landed => Art::MollyLanded,
                Art::ReadBook => Art::MollySketch,
                Art::ListenMusic => Art::MollyMusic,
                Art::WorkLaptop => Art::MollyLaptop,
                Art::DragDangle | Art::Scared => Art::MollyScared,
                Art::Fall => Art::MollyFall,
                Art::Molly
                | Art::MollyWave
                | Art::MollySit
                | Art::MollyLanded
                | Art::MollyScared
                | Art::MollyFall
                | Art::MollySketch
                | Art::MollyMusic
                | Art::MollyLaptop
                | Art::MollySleep => pose,
                _ => Art::Molly,
            },
        }
    }

    /// Has she a picture of waving while she sits?
    pub fn waves_sitting(self) -> bool {
        self == Self::Sali
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Art {
    #[default]
    Stand,
    StandRelax,
    Wave,
    ListenMusic,
    Sit,
    SitCozy,
    SitWave,
    ReadBook,
    WorkLaptop,
    Back,
    DragDangle,
    Scared,
    Fall,
    Landed,
    /// Molly's dedicated poses.
    Molly,
    MollyWave,
    MollySit,
    MollyScared,
    MollyFall,
    MollySketch,
    MollyMusic,
    MollyLaptop,
    MollyLanded,
    /// Sali without her forearms. Those hold her coffee, and move on their own.
    Coffee,
    /// Asleep on the ground, with a pillow and a blanket.
    Sleep,
    MollySleep,
}

/// Hair that hangs down has no bun to bounce.
const NO_BUN: [f32; 3] = [-2000.0, -2000.0, 1.0];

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
    pub const COUNT: usize = 26;
    #[cfg(test)]
    pub const ALL: [Self; Self::COUNT] = [
        Self::Stand,
        Self::StandRelax,
        Self::Wave,
        Self::ListenMusic,
        Self::Sit,
        Self::SitCozy,
        Self::SitWave,
        Self::ReadBook,
        Self::WorkLaptop,
        Self::Back,
        Self::DragDangle,
        Self::Scared,
        Self::Fall,
        Self::Landed,
        Self::Molly,
        Self::MollyWave,
        Self::MollySit,
        Self::MollyScared,
        Self::MollyFall,
        Self::MollySketch,
        Self::MollyMusic,
        Self::MollyLaptop,
        Self::MollyLanded,
        Self::Coffee,
        Self::Sleep,
        Self::MollySleep,
    ];

    pub fn is_sitting(self) -> bool {
        matches!(
            self,
            Self::Sit
                | Self::SitCozy
                | Self::SitWave
                | Self::ReadBook
                | Self::WorkLaptop
                | Self::Coffee
                | Self::Sleep
                | Self::MollySleep
                | Self::MollySit
                | Self::MollySketch
                | Self::MollyLaptop
        )
    }

    pub fn is_low(self) -> bool {
        self.is_sitting() || matches!(self, Self::Landed | Self::MollyLanded)
    }

    /// How big the iris is that is drawn into her eyes, compared with the eye. 0 where the
    /// picture has its own.
    fn iris(self) -> f32 {
        match self {
            Self::Back => 0.0,
            // Her eyes are wide open.
            Self::Scared | Self::Fall => 0.66,
            _ if matches!(
                self,
                Self::Molly
                    | Self::MollyWave
                    | Self::MollySit
                    | Self::MollyScared
                    | Self::MollyFall
                    | Self::MollySketch
                    | Self::MollyMusic
                    | Self::MollyLaptop
                    | Self::MollySleep
                    | Self::MollyLanded
            ) =>
            {
                0.0
            }
            _ => 0.78,
        }
    }

    /// 0 on her feet, 1 on the floor, 2 lying down. She needs a moment between them.
    pub fn depth(self) -> u8 {
        match self {
            Self::Sleep | Self::MollySleep => 2,
            _ => self.is_low() as u8,
        }
    }

    pub fn png(self) -> &'static [u8] {
        match self {
            Self::Stand => include_bytes!("../../assets/stand.png"),
            Self::StandRelax => include_bytes!("../../assets/stand_relax.png"),
            Self::Wave => include_bytes!("../../assets/wave.png"),
            Self::ListenMusic => include_bytes!("../../assets/listen_music.png"),
            Self::Sit => include_bytes!("../../assets/sit.png"),
            Self::SitCozy => include_bytes!("../../assets/sit_cozy.png"),
            Self::SitWave => include_bytes!("../../assets/sit_wave.png"),
            Self::ReadBook => include_bytes!("../../assets/read_book.png"),
            Self::WorkLaptop => include_bytes!("../../assets/work_laptop.png"),
            Self::Back => include_bytes!("../../assets/back.png"),
            Self::DragDangle => include_bytes!("../../assets/drag_dangle.png"),
            Self::Scared => include_bytes!("../../assets/scared.png"),
            Self::Fall => include_bytes!("../../assets/fall.png"),
            Self::Landed => include_bytes!("../../assets/landed.png"),
            Self::Molly => include_bytes!("../../assets/molly.png"),
            Self::MollyWave => include_bytes!("../../assets/molly_wave.png"),
            Self::MollySit => include_bytes!("../../assets/molly_sit.png"),
            Self::MollyScared => include_bytes!("../../assets/molly_scared.png"),
            Self::MollyFall => include_bytes!("../../assets/molly_fall.png"),
            Self::MollySketch => include_bytes!("../../assets/molly_sketch.png"),
            Self::MollyMusic => include_bytes!("../../assets/molly_music.png"),
            Self::MollyLaptop => include_bytes!("../../assets/molly_laptop.png"),
            Self::Coffee => include_bytes!("../../assets/coffee.png"),
            Self::Sleep => include_bytes!("../../assets/sleep.png"),
            Self::MollySleep => include_bytes!("../../assets/molly_sleep.png"),
            Self::MollyLanded => include_bytes!("../../assets/molly_landed.png"),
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
                eye_bias: [-0.20, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.255,
                    [499.2, 296.3, 35.5, 22.3, 598.1, 264.5, 25.7, 24.3],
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
                eye_bias: [-0.20, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.255,
                    [498.0, 294.8, 36.3, 23.3, 598.1, 263.9, 25.6, 23.8],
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
                eye_bias: [-0.20, 0.06],
                wave_pivot: [736.0, 545.0, 185.0, 1.0],
                face: Some((
                    -0.255,
                    [498.0, 294.8, 36.3, 23.3, 598.1, 263.9, 25.6, 23.8],
                    [574.0, 350.0, 45.0, 12.5],
                )),
            },
            Self::ListenMusic => Layout {
                ground: [505.0, 1516.0],
                scale: 1.085,
                hips_y: 855.0,
                neck: [530.0, 442.0],
                bun: [395.0, 108.0, 118.0],
                skin_color: [0.986, 0.764, 0.653],
                eye_bias: [-0.20, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.243,
                    [519.5, 301.4, 36.2, 22.0, 617.7, 270.5, 25.2, 23.1],
                    [577.0, 356.0, 41.0, 11.5],
                )),
            },
            Self::Molly => Layout {
                ground: [500.0, 1517.0],
                scale: 1.12,
                hips_y: 660.0,
                neck: [540.0, 312.0],
                // Her hair hangs down, so there is no bun to bounce.
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.30, 0.0],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.335,
                    [485.0, 169.0, 26.0, 18.5, 567.0, 139.0, 22.0, 18.0],
                    [551.0, 208.0, 37.0, 10.5],
                )),
            },
            Self::MollyWave => Layout {
                ground: [460.0, 1517.0],
                scale: 1.1,
                hips_y: 670.0,
                neck: [478.0, 316.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [0.0, 0.0],
                wave_pivot: [670.0, 495.0, 225.0, 1.0],
                face: Some((
                    0.022,
                    [437.0, 176.0, 23.0, 16.5, 524.0, 178.5, 23.0, 17.0],
                    [480.0, 240.0, 39.0, 11.0],
                )),
            },
            Self::MollySit => Layout {
                ground: [512.0, 1459.0],
                scale: 0.8,
                hips_y: 1120.0,
                neck: [492.0, 588.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.20, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.254,
                    [441.0, 390.0, 36.0, 25.0, 563.0, 357.0, 30.0, 25.0],
                    [520.0, 464.0, 52.0, 14.0],
                )),
            },
            Self::MollyScared => Layout {
                ground: [512.0, 1491.0],
                scale: 1.03,
                hips_y: 690.0,
                neck: [514.0, 368.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [0.0, 0.0],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.042,
                    [478.0, 216.0, 26.0, 20.0, 570.0, 218.0, 24.0, 20.0],
                    [518.0, 294.0, 30.0, 16.0],
                )),
            },
            Self::MollyFall => Layout {
                ground: [512.0, 1488.0],
                scale: 1.03,
                hips_y: 810.0,
                neck: [495.0, 528.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [0.05, 0.12],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.275,
                    [500.0, 377.0, 31.0, 25.0, 591.0, 399.0, 25.0, 22.0],
                    [522.0, 472.0, 30.0, 20.0],
                )),
            },
            Self::MollySketch => Layout {
                ground: [512.0, 1459.0],
                scale: 0.8,
                hips_y: 1120.0,
                neck: [505.0, 610.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.12, -0.02],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.122,
                    [489.0, 386.0, 36.0, 24.0, 613.0, 402.0, 33.0, 24.0],
                    [530.0, 495.0, 52.0, 14.0],
                )),
            },
            Self::MollyMusic => Layout {
                ground: [480.0, 1515.0],
                scale: 1.1,
                hips_y: 670.0,
                neck: [495.0, 314.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.22, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.253,
                    [446.0, 172.0, 25.0, 17.5, 523.0, 144.0, 20.0, 18.0],
                    [506.0, 218.0, 36.0, 11.0],
                )),
            },
            Self::MollyLaptop => Layout {
                ground: [512.0, 1458.0],
                scale: 0.83,
                hips_y: 1120.0,
                neck: [468.0, 622.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.16, 0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.163,
                    [457.0, 411.0, 35.0, 25.0, 574.0, 432.0, 30.0, 24.0],
                    [506.0, 520.0, 52.0, 14.0],
                )),
            },
            Self::MollyLanded => Layout {
                eye_bias: [0.0, 0.0],
                face: Some((-0.254, [432.0, 370.0, 35.0, 29.0, 551.0, 338.0, 31.0, 28.0], [511.9, 456.9, 40.8, 21.8])),
                ..Self::MollySit.layout()
            },
            Self::Sit => Layout {
                ground: [512.0, 1456.0],
                scale: 0.83,
                hips_y: 1170.0,
                neck: [500.0, 685.0],
                bun: [485.0, 155.0, 145.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.018,
                    [438.9, 486.7, 41.3, 28.7, 583.2, 483.5, 41.5, 28.4],
                    [500.5, 584.0, 67.0, 15.0],
                )),
            },
            Self::SitCozy => Layout {
                ground: [515.0, 1460.0],
                scale: 0.8,
                hips_y: 1180.0,
                neck: [472.0, 675.0],
                bun: [555.0, 155.0, 150.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.268,
                    [431.6, 462.1, 41.3, 28.3, 569.7, 507.1, 41.8, 26.6],
                    [474.0, 566.0, 62.0, 15.0],
                )),
            },
            Self::SitWave => Layout {
                ground: [512.0, 1456.0],
                scale: 0.83,
                hips_y: 1170.0,
                neck: [500.0, 685.0],
                bun: [485.0, 155.0, 145.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.06],
                wave_pivot: [232.0, 825.0, 275.0, -1.0],
                face: Some((
                    -0.018,
                    [438.4, 487.4, 40.9, 28.8, 583.3, 484.1, 41.3, 27.8],
                    [500.5, 584.0, 67.0, 15.0],
                )),
            },
            // Her head lies to the left, so the face is turned by about 70 degrees.
            Self::Sleep => Layout {
                ground: [512.0, 1488.0],
                scale: 1.092,
                hips_y: 1480.0,
                neck: [800.0, 1150.0],
                bun: NO_BUN,
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -1.205,
                    [353.4, 1300.1, 31.4, 21.8, 392.3, 1197.5, 31.6, 21.6],
                    [439.5, 1284.4, 51.0, 11.4],
                )),
            },
            Self::MollySleep => Layout {
                scale: 1.088,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.20, -0.04],
                face: Some((
                    -1.406,
                    [297.3, 1305.6, 26.5, 18.4, 311.6, 1213.8, 22.0, 18.4],
                    [370.6, 1274.7, 38.2, 10.3],
                )),
                ..Self::Sleep.layout()
            },
            Self::Coffee => Layout {
                wave_pivot: [0.0; 4],
                ..Self::SitWave.layout()
            },
            Self::ReadBook => Layout {
                ground: [512.0, 1456.0],
                scale: 0.895,
                hips_y: 1220.0,
                neck: [514.0, 725.0],
                bun: [495.0, 240.0, 130.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.007,
                    [442.5, 559.3, 38.4, 26.3, 578.0, 555.9, 38.7, 26.6],
                    [514.0, 636.0, 53.0, 13.5],
                )),
            },
            Self::WorkLaptop => Layout {
                ground: [512.0, 1456.0],
                scale: 0.9,
                hips_y: 1220.0,
                neck: [512.0, 725.0],
                bun: [492.0, 242.0, 128.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.008,
                    [425.3, 562.1, 38.9, 24.2, 561.5, 556.8, 38.8, 23.7],
                    [512.0, 637.0, 51.0, 13.5],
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
                scale: 1.045,
                hips_y: 865.0,
                neck: [535.0, 475.0],
                bun: [415.0, 118.0, 130.0],
                skin_color: [0.960, 0.735, 0.620],
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.108,
                    [513.3, 338.0, 34.5, 25.9, 617.5, 324.2, 27.5, 24.5],
                    [580.0, 405.0, 28.0, 12.0],
                )),
            },
            Self::Scared => Layout {
                ground: [514.0, 1465.0],
                scale: 0.985,
                hips_y: 885.0,
                neck: [518.0, 520.0],
                bun: [435.0, 145.0, 130.0],
                skin_color: [0.960, 0.735, 0.620],
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.02,
                    [497.4, 380.6, 34.0, 27.0, 605.9, 384.6, 27.3, 27.4],
                    [538.0, 472.0, 44.0, 22.0],
                )),
            },
            Self::Fall => Layout {
                ground: [525.0, 1480.0],
                scale: 1.015,
                hips_y: 900.0,
                neck: [520.0, 575.0],
                bun: [435.0, 185.0, 145.0],
                skin_color: [0.960, 0.735, 0.620],
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.040,
                    [481.9, 466.6, 31.8, 28.2, 581.0, 478.8, 23.7, 28.2],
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
                eye_bias: [0.0, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.015,
                    [442.5, 473.4, 38.7, 29.2, 574.8, 466.1, 37.5, 28.5],
                    [500.0, 558.0, 40.0, 16.0],
                )),
            },
        }
    }
}

const CUP_ARM: &[u8] = include_bytes!("../../assets/coffee_arm.png");

/// Where her elbow is, how far forearm and wrist are turned, and the height of the cup:
/// 0 in front of her, 1 at her lips. The other arm is the mirror image.
fn cup_pose(sip: f32) -> [f32; 5] {
    let (rest, lips) = ([164.8, 617.8, 0.8029, -0.2793, 474.0], [174.4, 569.8, 0.6981, -0.1745, 417.0]);
    std::array::from_fn(|i| rest[i] + (lips[i] - rest[i]) * sip)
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
    iris: Option<glow::UniformLocation>,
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
    cup_arm: Option<glow::UniformLocation>,
    cup_y: Option<glow::UniformLocation>,
    cup_pose: Option<glow::UniformLocation>,
}

#[derive(Clone)]
pub struct Person {
    program: glow::Program,
    vertices: glow::VertexArray,
    /// The last one is a forearm and the coffee.
    art: Arc<Mutex<[Option<glow::Texture>; Art::COUNT + 1]>>,
    u: Uniforms,
}

const VERTEX: &str = "#version 330
out vec2 uv;
void main() {
    uv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2) * 2.0 - 1.0;
    gl_Position = vec4(uv, 0.0, 1.0);
}";

/// SAFETY: the OpenGL context must be current on this thread.
unsafe fn load(gl: &glow::Context, png: &[u8]) -> Result<glow::Texture, String> {
    let image = image::load_from_memory(png).map_err(|e| e.to_string())?;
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
                iris: loc("iris"),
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
                cup_arm: loc("cup_arm"),
                cup_y: loc("cup_y"),
                cup_pose: loc("cup_pose"),
            };
            Ok(Self {
                program,
                vertices: gl.create_vertex_array()?,
                art: Arc::new(Mutex::new([None; Art::COUNT + 1])),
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
        let art = if facing < 0.0
            && matches!(
                rig.art,
                Art::Stand | Art::StandRelax | Art::Wave | Art::ListenMusic
            )
        {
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
        let cup_pose = cup_pose(rig.sip);
        let u = self.u;
        let program = self.program;
        let vertices = self.vertices;
        let textures = Arc::clone(&self.art);

        let draw = move |gl: &glow::Context| {
            // SAFETY: egui calls this with its context current and restores its own state after.
            unsafe {
                let mut slots = textures.lock().unwrap();
                let mut texture = |slot: usize, png: &[u8]| {
                    if slots[slot].is_none() {
                        slots[slot] = load(gl, png).ok();
                    }
                    slots[slot]
                };
                let Some(tex) = texture(art as usize, art.png()) else { return };
                let cup = (art == Art::Coffee).then(|| texture(Art::COUNT, CUP_ARM)).flatten();
                drop(slots);

                gl.use_program(Some(program));
                gl.bind_vertex_array(Some(vertices));
                gl.active_texture(glow::TEXTURE1);
                gl.bind_texture(glow::TEXTURE_2D, cup);
                gl.uniform_1_i32(u.cup_arm.as_ref(), 1);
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
                gl.uniform_4_f32_slice(u.cup_pose.as_ref(), &cup_pose[..4]);

                for (loc, value) in [
                    (u.has_face, has_face),
                    (u.iris, art.iris()),
                    (u.cup_y, if cup.is_some() { cup_pose[4] } else { 0.0 }),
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
                    // Her mouth stays as it was painted, also while she speaks.
                    (u.talk, 0.0),
                    (u.vowel, rig.vowel),
                    (u.smile, 0.0),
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
