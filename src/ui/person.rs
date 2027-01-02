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
    /// The one in the pink gingham top with sunglasses and short wavy hair.
    Chloe,
}

impl Character {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sali => "Sali",
            Self::Molly => "Molly",
            Self::Chloe => "Chloe",
        }
    }

    /// Her picture for a pose.
    pub fn art(self, pose: Art) -> Art {
        match self {
            Self::Sali => pose,
            Self::Molly => match pose {
                Art::Wave | Art::SitWave => Art::MollyWave,
                Art::Sit | Art::SitCozy | Art::Coffee | Art::CoffeeSip => Art::MollySit,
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
                | Art::MollyLaptop => pose,
                _ => Art::Molly,
            },
            Self::Chloe => match pose {
                Art::Stand | Art::StandRelax | Art::Back => Art::Chloe,
                Art::Sit | Art::Coffee | Art::CoffeeSip => Art::ChloeSit,
                Art::SitCozy => Art::ChloeSitCozy,
                Art::SitWave => Art::ChloeSitWave,
                Art::ReadBook => Art::ChloeReadBook,
                Art::WorkLaptop => Art::ChloeWorkLaptop,
                Art::ListenMusic => Art::ChloeListenMusic,
                Art::DragDangle => Art::ChloeDragDangle,
                Art::Fall => Art::ChloeFall,
                Art::Landed => Art::ChloeLanded,
                Art::Wave => Art::ChloeWave,
                Art::Scared => Art::ChloeScared,
                _ => pose,
            },
        }
    }

    /// Has she a picture of waving while she sits?
    pub fn waves_sitting(self) -> bool {
        self != Self::Molly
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
    /// Chloe, standing.
    Chloe,
    MollyLanded,
    /// Sali with her mug, in her lap and at her lips.
    Coffee,
    CoffeeSip,
    /// Chloe's own pictures of the poses above.
    ChloeSit,
    ChloeSitCozy,
    ChloeSitWave,
    ChloeReadBook,
    ChloeWorkLaptop,
    ChloeListenMusic,
    ChloeDragDangle,
    ChloeFall,
    ChloeLanded,
    ChloeWave,
    ChloeScared,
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
    pub const COUNT: usize = 37;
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
        Self::Chloe,
        Self::MollyLanded,
        Self::Coffee,
        Self::CoffeeSip,
        Self::ChloeSit,
        Self::ChloeSitCozy,
        Self::ChloeSitWave,
        Self::ChloeReadBook,
        Self::ChloeWorkLaptop,
        Self::ChloeListenMusic,
        Self::ChloeDragDangle,
        Self::ChloeFall,
        Self::ChloeLanded,
        Self::ChloeWave,
        Self::ChloeScared,
    ];

    /// The pose that this picture shows, whoever is in it.
    pub fn shape(self) -> Self {
        match self {
            Self::ChloeSit => Self::Sit,
            Self::ChloeSitCozy => Self::SitCozy,
            Self::ChloeSitWave => Self::SitWave,
            Self::ChloeReadBook => Self::ReadBook,
            Self::ChloeWorkLaptop => Self::WorkLaptop,
            Self::ChloeListenMusic => Self::ListenMusic,
            Self::ChloeDragDangle => Self::DragDangle,
            Self::ChloeFall => Self::Fall,
            Self::ChloeLanded => Self::Landed,
            Self::ChloeWave => Self::Wave,
            Self::ChloeScared => Self::Scared,
            _ => self,
        }
    }

    pub fn is_sitting(self) -> bool {
        matches!(
            self.shape(),
            Self::Sit
                | Self::SitCozy
                | Self::SitWave
                | Self::ReadBook
                | Self::WorkLaptop
                | Self::Coffee
                | Self::CoffeeSip
                | Self::MollySit
                | Self::MollySketch
                | Self::MollyLaptop
        )
    }

    pub fn is_low(self) -> bool {
        self.is_sitting() || matches!(self.shape(), Self::Landed | Self::MollyLanded)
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
            Self::Chloe => include_bytes!("../../assets/chloe.png"),
            Self::Coffee => include_bytes!("../../assets/coffee.png"),
            Self::CoffeeSip => include_bytes!("../../assets/coffee_sip.png"),
            Self::MollyLanded => include_bytes!("../../assets/molly_landed.png"),
            Self::ChloeSit => include_bytes!("../../assets/chloe_sit.png"),
            Self::ChloeSitCozy => include_bytes!("../../assets/chloe_sit_cozy.png"),
            Self::ChloeSitWave => include_bytes!("../../assets/chloe_sit_wave.png"),
            Self::ChloeReadBook => include_bytes!("../../assets/chloe_read_book.png"),
            Self::ChloeWorkLaptop => include_bytes!("../../assets/chloe_work_laptop.png"),
            Self::ChloeListenMusic => include_bytes!("../../assets/chloe_listen_music.png"),
            Self::ChloeDragDangle => include_bytes!("../../assets/chloe_drag_dangle.png"),
            Self::ChloeFall => include_bytes!("../../assets/chloe_fall.png"),
            Self::ChloeLanded => include_bytes!("../../assets/chloe_landed.png"),
            Self::ChloeWave => include_bytes!("../../assets/chloe_wave.png"),
            Self::ChloeScared => include_bytes!("../../assets/chloe_scared.png"),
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
                eye_bias: [-0.30, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.255,
                    [500.0, 295.0, 37.0, 23.0, 603.0, 264.0, 30.0, 23.0],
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
                eye_bias: [-0.30, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.255,
                    [498.0, 290.0, 38.0, 25.0, 602.0, 260.0, 31.0, 23.5],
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
                eye_bias: [-0.30, -0.04],
                wave_pivot: [736.0, 545.0, 185.0, 1.0],
                face: Some((
                    -0.255,
                    [498.0, 290.0, 38.0, 25.0, 602.0, 260.0, 31.0, 23.5],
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
                eye_bias: [-0.28, -0.05],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.243,
                    [516.0, 302.0, 38.0, 23.0, 621.0, 270.0, 29.0, 23.0],
                    [577.0, 356.0, 41.0, 11.5],
                )),
            },
            Self::Molly => Layout {
                ground: [500.0, 1517.0],
                scale: 1.0,
                hips_y: 660.0,
                neck: [540.0, 312.0],
                // Her hair hangs down, so there is no bun to bounce.
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.30, 0.0],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.335,
                    [485.0, 170.0, 25.5, 17.0, 564.5, 142.0, 21.0, 16.0],
                    [551.0, 208.0, 37.0, 10.5],
                )),
            },
            Self::MollyWave => Layout {
                ground: [460.0, 1517.0],
                scale: 0.98,
                hips_y: 670.0,
                neck: [478.0, 316.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [0.0, 0.0],
                wave_pivot: [670.0, 495.0, 225.0, 1.0],
                face: Some((
                    0.022,
                    [436.0, 175.0, 25.5, 17.0, 524.0, 177.0, 25.5, 17.0],
                    [480.0, 240.0, 39.0, 11.0],
                )),
            },
            Self::MollySit => Layout {
                ground: [512.0, 1459.0],
                scale: 0.68,
                hips_y: 1120.0,
                neck: [492.0, 588.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.20, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.254,
                    [440.0, 393.0, 35.5, 24.5, 559.0, 361.0, 32.5, 23.5],
                    [520.0, 464.0, 52.0, 14.0],
                )),
            },
            Self::MollyScared => Layout {
                ground: [512.0, 1491.0],
                scale: 0.92,
                hips_y: 690.0,
                neck: [514.0, 368.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [0.0, 0.0],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.042,
                    [473.0, 213.0, 28.0, 21.5, 565.0, 217.0, 27.0, 21.5],
                    [518.0, 294.0, 30.0, 16.0],
                )),
            },
            Self::MollyFall => Layout {
                ground: [512.0, 1488.0],
                scale: 0.91,
                hips_y: 810.0,
                neck: [495.0, 528.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [0.05, 0.12],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.275,
                    [501.0, 379.0, 31.0, 23.5, 590.0, 405.0, 26.0, 22.5],
                    [522.0, 472.0, 30.0, 20.0],
                )),
            },
            Self::MollySketch => Layout {
                ground: [512.0, 1459.0],
                scale: 0.700,
                hips_y: 1120.0,
                neck: [505.0, 610.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.12, -0.02],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.122,
                    [479.0, 394.0, 37.0, 25.5, 596.0, 409.0, 33.0, 25.5],
                    [530.0, 495.0, 52.0, 14.0],
                )),
            },
            Self::MollyMusic => Layout {
                ground: [480.0, 1515.0],
                scale: 0.985,
                hips_y: 670.0,
                neck: [495.0, 314.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.22, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.253,
                    [446.0, 169.0, 24.5, 16.5, 529.0, 147.0, 22.0, 15.5],
                    [506.0, 218.0, 36.0, 11.0],
                )),
            },
            Self::MollyLaptop => Layout {
                ground: [512.0, 1458.0],
                scale: 0.680,
                hips_y: 1120.0,
                neck: [468.0, 622.0],
                bun: NO_BUN,
                skin_color: [0.965, 0.690, 0.575],
                eye_bias: [-0.16, 0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.163,
                    [463.0, 413.0, 39.0, 26.5, 584.0, 435.0, 31.5, 24.5],
                    [506.0, 520.0, 52.0, 14.0],
                )),
            },
            Self::Chloe => Layout {
                ground: [495.0, 1518.0],
                scale: 1.0,
                hips_y: 700.0,
                neck: [555.0, 326.0],
                bun: NO_BUN,
                skin_color: [0.976, 0.742, 0.630],
                eye_bias: [-0.28, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.291,
                    [516.0, 181.0, 30.0, 21.0, 591.0, 158.0, 23.0, 20.0],
                    [586.0, 228.0, 36.0, 11.0],
                )),
            },
            Self::ChloeSit => Layout {
                bun: NO_BUN,
                eye_bias: [-0.28, -0.04],
                face: Some((-0.186, [427.8, 500.9, 45.0, 31.5, 543.3, 478.3, 34.5, 30.0], [524.8, 581.9, 54.0, 16.5])),
                ..Self::Sit.layout()
            },
            Self::ChloeSitCozy => Layout {
                bun: NO_BUN,
                eye_bias: [-0.28, -0.04],
                face: Some((-0.012, [414.0, 483.7, 45.0, 31.5, 531.6, 481.5, 34.5, 30.0], [495.5, 580.4, 54.0, 16.5])),
                ..Self::SitCozy.layout()
            },
            Self::ChloeSitWave => Layout {
                bun: NO_BUN,
                eye_bias: [-0.28, -0.04],
                face: Some((-0.186, [427.8, 500.9, 45.0, 31.5, 543.3, 478.3, 34.5, 30.0], [524.8, 581.9, 54.0, 16.5])),
                ..Self::SitWave.layout()
            },
            Self::ChloeReadBook => Layout {
                bun: NO_BUN,
                eye_bias: [-0.28, -0.04],
                face: Some((-0.116, [454.2, 532.0, 43.5, 30.4, 567.1, 518.0, 33.4, 29.0], [542.3, 616.7, 52.2, 15.9])),
                ..Self::ReadBook.layout()
            },
            Self::ChloeWorkLaptop => Layout {
                bun: NO_BUN,
                eye_bias: [-0.28, -0.04],
                face: Some((-0.116, [454.2, 532.0, 43.5, 30.4, 567.1, 518.0, 33.4, 29.0], [542.3, 616.7, 52.2, 15.9])),
                ..Self::WorkLaptop.layout()
            },
            Self::ChloeListenMusic => Layout {
                bun: NO_BUN,
                eye_bias: [-0.22, -0.04],
                face: Some((-0.288, [511.0, 191.1, 25.2, 17.0, 595.7, 165.5, 22.7, 16.0], [574.5, 239.4, 37.1, 11.3])),
                ..Self::Chloe.layout()
            },
            Self::ChloeDragDangle => Layout {
                bun: NO_BUN,
                eye_bias: [0.0, 0.0],
                face: Some((0.147, [515.4, 312.4, 32.2, 24.7, 620.2, 328.0, 31.0, 24.7], [557.2, 410.4, 34.5, 18.4])),
                ..Self::DragDangle.layout()
            },
            Self::ChloeFall => Layout {
                bun: NO_BUN,
                eye_bias: [0.05, 0.12],
                face: Some((0.275, [493.4, 464.7, 35.6, 27.0, 595.7, 494.6, 29.9, 25.9], [517.5, 571.6, 34.5, 23.0])),
                ..Self::Fall.layout()
            },
            Self::ChloeLanded => Layout {
                bun: NO_BUN,
                eye_bias: [0.0, 0.0],
                face: Some((0.042, [440.7, 443.5, 42.0, 32.2, 578.7, 449.5, 40.5, 32.2], [508.2, 565.0, 45.0, 24.0])),
                ..Self::Landed.layout()
            },
            Self::ChloeScared => Layout {
                bun: NO_BUN,
                eye_bias: [0.0, 0.0],
                face: Some((0.077, [492.5, 343.4, 33.0, 25.4, 600.9, 351.9, 31.9, 25.4], [542.3, 440.8, 35.4, 18.9])),
                ..Self::Scared.layout()
            },
            Self::ChloeWave => Layout {
                // Her elbow, and how far it is to her fingers.
                wave_pivot: [744.0, 585.0, 300.0, 1.0],
                ..Self::Chloe.layout()
            },
            Self::MollyLanded => Layout {
                eye_bias: [0.0, 0.0],
                face: Some((-0.254, [421.3, 369.4, 38.1, 29.2, 542.5, 338.1, 36.7, 29.2], [511.9, 456.9, 40.8, 21.8])),
                ..Self::MollySit.layout()
            },
            Self::Sit => Layout {
                ground: [512.0, 1456.0],
                scale: 0.83,
                hips_y: 1170.0,
                neck: [500.0, 685.0],
                bun: [485.0, 155.0, 145.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [0.0, 0.0],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.018,
                    [438.0, 485.0, 41.0, 29.0, 583.0, 482.0, 41.0, 29.0],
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
                eye_bias: [0.0, -0.03],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.268,
                    [430.0, 463.0, 38.0, 29.0, 571.0, 504.0, 41.0, 29.0],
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
                eye_bias: [0.0, 0.0],
                wave_pivot: [232.0, 825.0, 275.0, -1.0],
                face: Some((
                    -0.018,
                    [438.0, 485.0, 41.0, 29.0, 583.0, 482.0, 41.0, 29.0],
                    [500.5, 584.0, 67.0, 15.0],
                )),
            },
            Self::Coffee | Self::CoffeeSip => Self::ReadBook.layout(),
            Self::ReadBook => Layout {
                ground: [512.0, 1456.0],
                scale: 0.895,
                hips_y: 1220.0,
                neck: [514.0, 725.0],
                bun: [495.0, 240.0, 130.0],
                skin_color: [0.954, 0.730, 0.616],
                eye_bias: [-0.12, 0.06],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.007,
                    [442.0, 555.0, 40.0, 28.0, 577.0, 554.0, 40.0, 28.0],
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
                eye_bias: [-0.12, 0.05],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.008,
                    [425.0, 560.0, 39.0, 27.0, 565.0, 555.0, 40.0, 27.0],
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
                eye_bias: [0.10, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    -0.108,
                    [512.0, 339.0, 36.0, 25.0, 616.0, 326.0, 29.0, 25.0],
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
                eye_bias: [0.0, -0.04],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.02,
                    [497.0, 381.0, 35.0, 27.0, 608.0, 382.0, 31.0, 28.0],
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
                eye_bias: [0.0, 0.10],
                wave_pivot: [0.0; 4],
                face: Some((
                    0.040,
                    [481.0, 467.0, 33.0, 28.0, 585.0, 477.0, 28.0, 28.0],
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
                    [441.0, 474.0, 39.0, 29.0, 576.0, 466.0, 39.0, 29.0],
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
