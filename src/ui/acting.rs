//! Sali's body language, waving-hand greetings, subtle idle movements, multiple standing &
//! sitting poses, collar-dangling/scared drag reactions, and free-fall crash-landings.

use super::person::{Art, Character};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Greet,
    Wave,
    Walk,
    ReadBook,
    ListenMusic,
    WorkLaptop,
    Groove,
    Pose,
    Giggle,
    Daydream,
    Cheer,
    Twirl,
    Shy,
    Sway,
    Tilt,
    Dance,
    Jump,
    Spin,
    Stretch,
    Sit,
    LookAround,
    Nap,
    Kiss,
    Stars,
    Balloon,
    Party,
    Sneeze,
    Bow,
    Snow,
    Workout,
    Coffee,
    Tickle,
}

impl Action {
    pub const ALL: [(Self, &str); 32] = [
        (Self::Greet, "greet"),
        (Self::Wave, "wave"),
        (Self::Walk, "walk"),
        (Self::ReadBook, "read_book"),
        (Self::ListenMusic, "listen_music"),
        (Self::WorkLaptop, "work_laptop"),
        (Self::Groove, "groove"),
        (Self::Pose, "pose"),
        (Self::Giggle, "giggle"),
        (Self::Daydream, "daydream"),
        (Self::Cheer, "cheer"),
        (Self::Twirl, "twirl"),
        (Self::Shy, "shy"),
        (Self::Sway, "sway"),
        (Self::Tilt, "tilt"),
        (Self::Dance, "dance"),
        (Self::Jump, "jump"),
        (Self::Spin, "spin"),
        (Self::Stretch, "stretch"),
        (Self::Sit, "sit"),
        (Self::LookAround, "look_around"),
        (Self::Nap, "nap"),
        (Self::Kiss, "blow_kiss"),
        (Self::Stars, "watch_stars"),
        (Self::Balloon, "balloon"),
        (Self::Party, "party"),
        (Self::Sneeze, "sneeze"),
        (Self::Bow, "bow"),
        (Self::Snow, "snow"),
        (Self::Workout, "workout"),
        (Self::Coffee, "drink_coffee"),
        (Self::Tickle, "tickle"),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(a, _)| *a)
    }

    pub fn seconds(self) -> f32 {
        match self {
            Self::Greet => 2.2,
            Self::Wave => 2.3,
            Self::Walk => 4.6,
            Self::ReadBook => 11.0,
            Self::ListenMusic => 11.0,
            Self::WorkLaptop => 12.0,
            Self::Groove => 4.8,
            Self::Pose => 3.8,
            Self::Giggle => 2.6,
            Self::Daydream => 4.2,
            Self::Cheer => 2.4,
            Self::Twirl => 3.0,
            Self::Shy => 2.8,
            Self::Sway => 3.2,
            Self::Tilt => 2.4,
            Self::Dance => 7.6,
            Self::Jump => 1.25,
            Self::Spin => 2.4,
            Self::Stretch => 2.6,
            Self::Sit => 9.0,
            Self::LookAround => 3.6,
            Self::Nap => 10.0,
            Self::Kiss => 3.4,
            Self::Stars => 8.0,
            Self::Balloon => 8.0,
            Self::Party => 4.4,
            Self::Sneeze => 3.0,
            Self::Bow => 3.2,
            Self::Snow => 8.5,
            Self::Workout => 7.0,
            Self::Coffee => 15.0,
            Self::Tickle => 2.8,
        }
    }

    /// True for full-body moves that require standing up on her feet.
    pub fn requires_standing(self) -> bool {
        matches!(
            self,
            Self::Walk
                | Self::Groove
                | Self::Pose
                | Self::Cheer
                | Self::Twirl
                | Self::Dance
                | Self::Jump
                | Self::Spin
                | Self::ListenMusic
                | Self::Party
                | Self::Bow
                | Self::Workout
        )
    }

    /// True for cozy floor activities where she sits down comfortably.
    pub fn requires_sitting(self) -> bool {
        matches!(self, Self::Sit | Self::ReadBook | Self::WorkLaptop | Self::Nap | Self::Coffee)
    }
}

/// What Sali or Molly feels and experiences between scripted actions.
#[derive(Clone, Copy, Default)]
pub struct Mood {
    /// Which companion is acting, so Sali and Molly have distinct character-matched motions.
    pub character: Character,
    /// Whether she is currently sitting comfortably (clicking or hovering need not force standing!).
    pub resting: bool,
    /// Alternates between primary (`false`) and secondary (`true`) standing/sitting pose variants.
    pub alt_pose: bool,
    /// It is late at night. She dozes while nobody needs her.
    pub sleepy: bool,
    pub thinking: bool,
    pub asking: bool,
    pub talking: bool,
    /// The microphone is on.
    pub listening: bool,
    /// 0 relaxed, 1 strained.
    pub worry: f32,
    /// Being carried by the cursor: `([vx, vy], pendulum_swing, panicked)`.
    pub carrying: Option<([f32; 2], f32, bool)>,
    /// Falling back down to the floor under gravity: `[vx, vy]` in points/sec.
    pub falling: Option<[f32; 2]>,
    /// `(elapsed_seconds, impact_strength)` right after landing on the floor.
    pub landing: Option<(f32, f32)>,
    /// Affectionate head-pat intensity (`0..1`) when the user pets her head.
    pub patting: f32,
    /// `1.0` when standing on the floor, fading to `0.0` when lifted up into the air.
    pub ground_shadow: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rig {
    pub art: Art,
    pub look: [f32; 2],
    pub head_look: [f32; 2],
    pub tilt: f32,
    pub lean: f32,
    pub hip: f32,
    pub shift: f32,
    pub lift: f32,
    pub stretch: f32,
    pub turn: f32,
    pub breath: f32,
    pub hair: [f32; 2],
    pub blink: f32,
    pub talk: f32,
    pub vowel: f32,
    pub smile: f32,
    pub brow: f32,
    pub blush: f32,
    pub ground_shadow: f32,
    /// Real-time forearm rotation (radians) when waving hello in `Art::Wave` or `Art::SitWave`.
    pub arm_wave: f32,
}

impl Default for Rig {
    fn default() -> Self {
        Self {
            art: Art::Stand,
            look: [0.0; 2],
            head_look: [0.0; 2],
            tilt: 0.0,
            lean: 0.0,
            hip: 0.0,
            shift: 0.0,
            lift: 0.0,
            stretch: 1.0,
            turn: 0.0,
            breath: 0.0,
            hair: [0.0; 2],
            blink: 0.0,
            talk: 0.0,
            vowel: 0.0,
            smile: 0.18,
            brow: 0.0,
            blush: 0.0,
            ground_shadow: 1.0,
            arm_wave: 0.0,
        }
    }
}

impl Rig {
    pub fn ease_to(&mut self, goal: &Rig, dt: f32) {
        let fast = 1.0 - (-dt * 24.0).exp();
        let med = 1.0 - (-dt * 15.0).exp();
        let body = 1.0 - (-dt * 10.5).exp();
        let head = 1.0 - (-dt * 11.0).exp();
        let ease = |now: &mut f32, to: f32, k: f32| *now += (to - *now) * k;

        ease(&mut self.look[0], goal.look[0], fast);
        ease(&mut self.look[1], goal.look[1], fast);
        ease(&mut self.head_look[0], goal.head_look[0], head);
        ease(&mut self.head_look[1], goal.head_look[1], head);
        ease(&mut self.tilt, goal.tilt, head);
        ease(&mut self.lean, goal.lean, body);
        ease(&mut self.hip, goal.hip, body);
        ease(&mut self.shift, goal.shift, med);
        ease(&mut self.lift, goal.lift, med);
        ease(&mut self.stretch, goal.stretch, med);
        ease(&mut self.turn, goal.turn, med);
        ease(&mut self.breath, goal.breath, body);
        ease(&mut self.talk, goal.talk, fast);
        ease(&mut self.vowel, goal.vowel, med);
        ease(&mut self.smile, goal.smile, head);
        ease(&mut self.brow, goal.brow, med);
        ease(&mut self.blush, goal.blush, body);
        ease(&mut self.ground_shadow, goal.ground_shadow, fast);
        ease(&mut self.arm_wave, goal.arm_wave, fast);
    }

    pub fn settled(&self, goal: &Rig) -> bool {
        (self.look[0] - goal.look[0]).abs() < 0.015
            && (self.look[1] - goal.look[1]).abs() < 0.015
            && (self.head_look[0] - goal.head_look[0]).abs() < 0.02
            && (self.tilt - goal.tilt).abs() < 0.008
            && (self.lift - goal.lift).abs() < 0.8
            && (self.hip - goal.hip).abs() < 0.8
            && (self.arm_wave - goal.arm_wave).abs() < 0.01
            && self.hair[0].abs() < 0.04
            && self.hair[1].abs() < 0.04
    }
}

/// The pose to move towards. `action` carries seconds since it began; `look` points to the cursor.
pub fn pose(time: f32, look: [f32; 2], mood: Mood, action: Option<(Action, f32)>) -> Rig {
    let calm = 1.0 - mood.worry;
    let molly = mood.character == Character::Molly;
    let chloe = mood.character == Character::Chloe;
    let up_gaze = (-look[1]).max(0.0);
    let stand_art = if mood.alt_pose {
        Art::StandRelax
    } else {
        Art::Stand
    };
    let sit_art = if mood.alt_pose {
        Art::SitCozy
    } else {
        Art::Sit
    };

    // Distinct idle cadence per companion:
    // Sali = bubbly & upbeat, Molly = breezy & playful.
    let sway_speed = if molly {
        0.48
    } else {
        0.65
    };
    let mut r = Rig {
        art: if mood.resting { sit_art } else { stand_art },
        look,
        head_look: [look[0], look[1] * 0.94],
        tilt: look[0] * (if molly { 0.155 } else { 0.135 })
            - look[0] * look[1] * 0.035
            + (time * (if molly { 0.44 } else { 0.55 })).sin()
                * (if molly { 0.032 } else { 0.020 })
            + mood.worry * 0.045,
        lean: look[0] * 0.020 + (time * sway_speed).sin() * (if molly { 0.011 } else { 0.006 }),
        hip: -look[0] * 8.5 + (time * sway_speed).sin() * (if molly { 10.5 } else { 7.5 }) * calm,
        stretch: 1.0 + up_gaze * 0.010 - mood.worry * 0.012,
        breath: (time * (if molly { 1.38 } else { 1.55 } + mood.worry * 1.5)).sin(),
        smile: (if molly { 0.28 } else { 0.22 }) * calm - 0.32 * mood.worry,
        brow: up_gaze * 0.34 - 0.62 * mood.worry,
        blush: (if molly { 0.12 } else { 0.08 }) * calm,
        ground_shadow: if mood.ground_shadow == 0.0
            && mood.carrying.is_none()
            && mood.falling.is_none()
        {
            1.0
        } else {
            mood.ground_shadow
        },
        ..Default::default()
    };
    if mood.worry > 0.85 {
        r.look[1] = r.look[1].max(0.28);
        r.head_look[1] = r.head_look[1].max(0.24);
    }

    // Picked up off the ground: alternates dynamically between limp collar-dangling (`DragDangle`)
    // when held gently and full panicked flailing (`Scared`) when yanked quickly!
    if let Some(([vx, vy], swing, panicked)) = mood.carrying {
        let pull_up = (-vy / 950.0).clamp(-0.45, 1.0);
        if panicked {
            r.art = Art::Scared;
            r.lift = 24.0 + 11.0 * (time * 13.5).sin() + pull_up.max(0.0) * 16.0;
            r.lean = (swing * 0.058 + 0.014 * (time * 17.0).sin()).clamp(-0.070, 0.070);
            r.hip = swing * 22.0 + 16.0 * (time * 15.0).sin();
            r.shift = 3.5 * (time * 24.0).sin();
            r.tilt = -swing * 0.14 + 0.09 * (time * 13.0).cos();
            r.stretch = 1.0 + pull_up * 0.010 + 0.005 * (time * 16.0).sin();
            r.look = [
                ((vx / 340.0).tanh() * 0.55 + 0.35 * (time * 7.5).sin()).clamp(-0.85, 0.85),
                (0.22 + vy / 1100.0).clamp(-0.45, 0.45),
            ];
            r.head_look = [r.look[0] * 0.80, r.look[1] * 0.75];
            r.talk = 0.0;
            r.vowel = 0.0;
            r.smile = 0.0;
            r.brow = 0.0;
            r.blush = 0.68;
        } else {
            // Held suspended by her stretched sweater collar, swinging softly like a kitten!
            r.art = Art::DragDangle;
            r.lift = 16.0 + 5.0 * (time * 4.2).sin();
            r.lean = (swing * 0.056 + 0.010 * (time * 3.6).sin()).clamp(-0.074, 0.074);
            r.hip = swing * 22.0 + 7.0 * (time * 4.8).sin();
            r.tilt = -swing * 0.11 + 0.05 * (time * 3.6).cos();
            r.stretch = 1.006 + pull_up * 0.010;
            r.look = [
                (vx / 380.0).tanh() * 0.45,
                (0.18 + vy / 1200.0).clamp(-0.35, 0.42),
            ];
            r.head_look = [r.look[0] * 0.75, r.look[1] * 0.70];
            r.talk = 0.0;
            r.vowel = 0.0;
            r.smile = -0.10;
            r.brow = -0.25;
            r.blush = 0.72;
        }
        return r;
    }

    // Dropped in mid-air: dedicated wind-blown free-falling pose (`Art::Fall`)!
    if let Some([vx, vy]) = mood.falling {
        let fall = (vy / 900.0).clamp(0.0, 1.2);
        let drift = (-vx / 480.0).tanh();
        r.art = Art::Fall;
        r.lift = 10.0;
        r.stretch = 1.0 + fall * 0.014;
        r.lean = (drift * 0.016 + 0.007 * (time * 19.0).sin()).clamp(-0.023, 0.023);
        r.hip = drift * 7.0 + 6.0 * (time * 18.0).sin();
        r.shift = 2.0 * (time * 22.0).cos();
        r.tilt = -drift * 0.11 + 0.07 * (time * 15.0).sin();
        r.look = [(vx / 450.0).tanh() * 0.45, 0.38];
        r.head_look = [r.look[0], 0.30];
        r.talk = 0.0;
        r.vowel = 0.0;
        r.smile = 0.0;
        r.brow = 0.0;
        r.blush = 0.72;
        return r;
    }

    // Real floor crash-landing: uses dedicated splayed-legs `Art::Landed` (NEVER calm `sit.png`!),
    // thuds down with dizzy head shake, then hops back up!
    if let Some((t, impact)) = mood.landing
        && impact > SMALL_DROP
        && t < GETS_UP
    {
        let daze = 1.0 - smooth((t - 0.85) / 0.75);
        r.art = if t < 0.08 { Art::Fall } else { Art::Landed };
        r.lift = 14.0 * impact * bump(t, 0.12, 0.38);
        r.stretch = 1.0 - 0.11 * bump(t, -0.08, 0.22) - 0.04 * bump(t, 0.38, 0.62);
        r.tilt = 0.14 * (t * 7.5).sin() * daze;
        r.lean = 0.018 * (t * 7.5).cos() * daze;
        r.look = [0.52 * (t * 9.0).cos() * daze, 0.30 * (t * 9.0).sin() * daze];
        r.head_look = [0.38 * (t * 7.5).sin() * daze, 0.14 * daze];
        r.blink = bump(t, 0.10, 0.46).max(bump(t, 1.05, 1.35));
        r.talk = 0.0;
        r.smile = 0.0;
        r.brow = 0.0;
        r.blush = 0.85;
        return r;
    }

    if let Some((t, impact)) = mood.landing {
        let (t, amp) = if impact > SMALL_DROP {
            (t - GETS_UP, 0.28)
        } else {
            (t, impact.clamp(0.35, 1.25))
        };
        r.art = stand_art;
        r.lift = 28.0 * amp * bump(t, 0.20, 0.58);
        r.stretch = (1.0 - 0.10 * amp * bump(t, 0.0, 0.24) + 0.03 * amp * bump(t, 0.22, 0.58)
            - 0.035 * amp * bump(t, 0.58, 0.86))
        .clamp(0.86, 1.05);
        let glance = (t * TAU / 0.95).sin() * (1.0 - smooth(t / 1.1));
        r.look = [glance * 0.55, -0.08 * bump(t, 0.2, 0.8)];
        r.head_look = [glance * 0.72, -0.08];
        r.tilt = glance * 0.12 + 0.08 * bump(t, 0.08, 0.48);
        r.hip = -glance * 15.0;
        r.smile = 0.92;
        r.brow = 0.55 * (1.0 - smooth(t / 1.15));
        r.blush = 0.88 * (1.0 - 0.45 * smooth(t / 1.15));
        return r;
    }

    if mood.patting > 0.05 {
        let p = mood.patting.clamp(0.0, 1.0);
        let sway = (time * 4.4).sin();
        r.tilt = r.tilt * (1.0 - p) + sway * 0.11 * p;
        r.lean += sway * 0.014 * p;
        r.hip += -sway * 10.0 * p;
        r.stretch += 0.016 * (time * 8.8).sin().abs() * p;
        r.blink = (0.94 * p).max(r.blink);
        r.smile = r.smile * (1.0 - p) + 0.98 * p;
        r.brow = r.brow * (1.0 - p) + 0.42 * p;
        r.blush = r.blush.max(0.95 * p);
    }

    // Notice she can talk, ask, listen and even ponder while remaining comfortably seated!
    if mood.talking {
        let syllable = ((time * 11.5).sin() * 0.5 + 0.5) * ((time * 4.1).sin() * 0.35 + 0.65);
        let pause = ((time * 1.85).sin() * 0.5 + 0.5).powf(0.35);
        r.talk = (syllable * pause).clamp(0.0, 0.92);
        r.vowel = (time * 6.3).sin() * 0.85;
        r.tilt += (time * 2.3).sin() * 0.055;
        r.lean = (r.lean + (time * 1.8).sin() * 0.012).clamp(-0.07, 0.07);
        r.hip += (time * 1.8).cos() * 9.0;
        r.smile = r.smile.max(0.45);
        r.brow = 0.25 + 0.22 * (time * 3.1).sin();
    } else if mood.asking {
        r.stretch += 0.016 * (time * 6.5).sin();
        r.tilt += 0.085;
        r.hip = 10.0 * (time * 2.2).sin();
        r.brow = 0.78;
        r.smile = 0.38;
        r.blush = 0.32;
    } else if mood.listening {
        r.tilt += 0.075 + (time * 1.4).sin() * 0.025;
        r.brow = 0.48;
        r.smile = 0.42;
        r.blush = 0.22;
    } else if mood.thinking {
        let ponder = (time * 1.45).sin();
        r.hip = if mood.resting { 8.0 * ponder } else { 20.0 * ponder };
        r.lean = 0.020 * ponder;
        r.lift = if mood.resting { 0.0 } else { 5.0 * (time * 2.9).sin().abs() };
        r.tilt = 0.075 * (time * 1.45).cos();
        r.look = [0.45 * (time * 0.85).sin(), -0.38];
        r.head_look = [0.55 * (time * 0.85).sin(), -0.42];
        r.brow = -0.22 + 0.25 * (time * 1.45).cos();
        r.smile = 0.05;
    } else if mood.resting && mood.patting < 0.15 {
        r.breath = (time * 1.25).sin() * 0.85;
        r.smile = r.smile.max(0.26 * calm);
        if mood.sleepy {
            let awake = ((time * 0.21).sin() * 8.0 - 6.6).clamp(0.0, 1.0);
            let nod = (time * 0.55).sin() * 0.5 + 0.5;
            r.blink = r.blink.max(0.94 * (1.0 - awake));
            r.head_look = [0.10, 0.25 + 0.35 * nod * (1.0 - awake)];
            r.tilt = 0.05 + 0.05 * nod;
            r.breath = (time * 0.8).sin() * 1.1;
            r.smile = 0.18;
        }
    }

    let Some((action, t)) = action else { return r };
    match action {
        // Both Greet and Wave use her dedicated waving-hand artwork (standing OR sitting!)
        // and physically wave her raised forearm back-and-forth!
        Action::Greet | Action::Wave => {
            let dur = action.seconds();
            let env = bump(t, 0.0, dur);
            // Without a picture of waving while seated she stays seated, and nods instead.
            let nods = mood.resting && !mood.character.waves_sitting();
            if nods {
                r.head_look[1] += 0.55 * (t * 9.0).sin().max(0.0) * env;
            } else {
                r.art = if mood.resting { Art::SitWave } else { Art::Wave };
            }
            let wave_hz = if molly { 9.2 } else { 11.2 };
            r.arm_wave = (if molly { 0.25 } else { 0.22 }) * (t * wave_hz).sin() * env;
            if !mood.resting {
                r.lift = if action == Action::Greet {
                    if molly {
                        16.0 * bump(t, 0.10, 0.65)
                    } else {
                        28.0 * bump(t, 0.08, 0.48) + 14.0 * bump(t, 0.50, 0.86)
                    }
                } else if molly {
                    6.0 * bump(t, 0.14, 0.65)
                } else {
                    10.0 * bump(t, 0.12, 0.55)
                };
            }
            r.stretch = 1.0 + 0.016 * env;
            r.tilt = (if molly { 0.14 } else { 0.11 })
                * (t * (if molly { 3.8 } else { 4.8 })).sin()
                * env;
            r.hip = (if mood.resting { 6.0 } else if molly { 18.0 } else { 14.0 })
                * (t * (if molly { 3.8 } else { 4.8 })).sin()
                * env;
            r.smile = 0.94 * env + 0.22 * (1.0 - env);
            r.brow = 0.58 * env;
            r.blush = 0.72 * env;
        }
        // Cheerful rhythmic walking stroll across the desktop floor!
        Action::Walk => {
            r.art = stand_art;
            let env = bump(t, 0.0, 4.6);
            let dir = (t * TAU / 4.6).cos();
            let pace = if chloe { 2.4 } else { 1.95 };
            let step = t * TAU * pace;
            r.shift = (if chloe { 42.0 } else { 32.0 }) * (t * TAU / 4.6).sin() * env;
            r.lift = (if chloe { 19.0 } else { 14.0 }) * step.sin().abs() * env;
            r.hip = (if chloe { 24.0 } else { 17.0 }) * step.sin() * env;
            r.lean = (dir * (if chloe { 0.032 } else { 0.025 }) + 0.012 * step.cos()) * env;
            r.turn = (dir * 0.20 + 0.06 * step.sin()) * env;
            r.stretch = 1.0 - 0.028 * step.cos().max(0.0) * env;
            r.tilt = (dir * 0.08 + 0.055 * step.sin()) * env;
            r.look = [(dir * 0.45).clamp(-0.6, 0.6), -0.04];
            r.head_look = [(dir * 0.62).clamp(-0.7, 0.7) * env, -0.05];
            r.smile = 0.78 * env + 0.22;
            r.brow = 0.36 * env;
            r.blush = 0.44 * env;
        }
        Action::ReadBook => {
            let env = smooth(t / 0.5) * (1.0 - smooth((t - 10.4) / 0.6));
            r.art = Art::ReadBook;
            if molly {
                // Artistic sketching cadence: gentle pencil strokes + inspired upward glance!
                let stroke = (t * 6.5).sin() * 0.5 + (t * 13.0).sin() * 0.25;
                let inspect = bump(t % 4.4, 3.0, 4.1);
                r.tilt = (0.075 + 0.03 * (t * 1.4).sin() - 0.09 * inspect) * env;
                r.lean = (0.012 * (t * 1.1).sin() + 0.004 * stroke) * env;
                r.hip = 4.5 * (t * 1.1).sin() * env;
                r.look = [
                    (0.18 * (t * 2.2).sin() * (1.0 - inspect) + look[0] * 0.35 * inspect).clamp(-0.6, 0.6),
                    (0.32 * (1.0 - inspect) - 0.12 * inspect).clamp(-0.3, 0.45),
                ];
                r.head_look = [r.look[0] * 0.75, r.look[1] * 0.78];
                r.smile = 0.48 + 0.24 * inspect;
                r.brow = 0.22 + 0.28 * inspect;
                r.blush = 0.26 * env;
            } else {
                // Cozy reading: eyes scan smoothly across pages left-to-right, then turn page!
                let line_phase = (t % 2.1) / 2.1;
                let scan_x = -0.34 + 0.68 * smooth(line_phase / 0.85);
                let page_turn = bump(t % 4.6, 3.8, 4.5);
                r.tilt = (-0.04 + 0.045 * (t * 0.9).sin() + 0.06 * page_turn) * env;
                r.lean = (0.010 * (t * 0.8).sin() + 0.012 * page_turn) * env;
                r.hip = 4.0 * (t * 0.8).sin() * env;
                r.look = [
                    (scan_x * (1.0 - page_turn) + 0.25 * page_turn) * env,
                    (0.34 - 0.08 * page_turn) * env,
                ];
                r.head_look = [r.look[0] * 0.55, 0.28 * env];
                r.blink = (0.88 * bump(t % 4.6, 3.9, 4.18)).max(r.blink);
                r.smile = 0.44 + 0.18 * (t * 0.7).sin().max(0.0);
                r.brow = 0.18 + 0.18 * page_turn;
                r.blush = 0.24 * env;
            }
        }
        // Sali grooves upbeat with cream/rose-gold headphones; Molly sways dreamily with lavender ones!
        Action::ListenMusic => {
            let env = smooth(t / 0.55) * (1.0 - smooth((t - 10.3) / 0.7));
            r.art = Art::ListenMusic;
            if molly {
                // Breezy, flowing cafe-indie sway matching Molly's long wavy hair & style
                let groove = t * TAU * 0.62;
                let side = groove.sin();
                let dip = (groove * 2.0).sin().max(0.0);
                r.hip = 22.0 * side * env;
                r.lean = 0.036 * side * env;
                r.tilt = (-0.125 * side + 0.05 * (groove * 0.5).cos()) * env;
                r.stretch = 1.0 - 0.028 * dip * env + 0.010 * env;
                r.lift = 8.0 * (groove * 2.0 + PI).sin().max(0.0) * env;
                r.look = [
                    (side * 0.35 + look[0] * 0.35).clamp(-0.7, 0.7),
                    (-0.08 + 0.08 * dip).clamp(-0.3, 0.3),
                ];
                r.head_look = [side * 0.48 * env, -0.06 * env];
                r.blink = (0.90 * bump(t % 4.8, 1.4, 2.5)).max(r.blink);
                r.smile = 0.78 * env + 0.20;
                r.brow = 0.32 + 0.15 * dip;
                r.blush = 0.54 * env;
            } else {
                // Smooth, alluring headphone dance for Sali (no 360° flat spin — pure 2.5D depth!)
                let beat = t * TAU * 0.72;
                let sway = beat.sin();
                let roll = (beat * 2.0 - 0.6).sin();
                let dip = (beat * 2.0).cos().max(0.0);
                r.hip = (32.0 * sway + 8.0 * (beat * 2.0).sin()) * env;
                r.lean = (-0.044 * sway + 0.014 * roll) * env;
                r.turn = 0.22 * sway * env;
                r.tilt = (0.145 * sway + 0.055 * roll) * env;
                r.stretch = 1.0 - 0.046 * dip * env + 0.018 * env;
                r.lift = 12.0 * (beat * 2.0 + PI).cos().max(0.0) * env;
                r.look = [
                    (-sway * 0.34 + look[0] * 0.32).clamp(-0.65, 0.65),
                    (0.08 + 0.10 * dip).clamp(-0.25, 0.32),
                ];
                r.head_look = [-sway * 0.48 * env, 0.06 * env];
                r.blink = (0.86 * bump(t % 3.8, 1.4, 2.25)).max(r.blink);
                r.smile = 0.86 * env + 0.18;
                r.brow = 0.36 + 0.20 * roll;
                r.blush = 0.76 * env;
            }
        }
        // Sali focuses & types briskly on her laptop; Molly types in a relaxed creative flow!
        Action::WorkLaptop => {
            let env = smooth(t / 0.5) * (1.0 - smooth((t - 11.4) / 0.6));
            r.art = Art::WorkLaptop;
            let pause = bump(t % 5.2, 3.6, 4.9);
            let typing = (1.0 - pause) * env;
            let key_hz = if molly { 11.5 } else { 15.0 };
            let tap = (t * key_hz).sin();
            r.tilt = (if molly { 0.055 } else { -0.035 }
                + 0.028 * (t * 1.5).sin()
                + (if molly { -0.08 } else { 0.07 }) * pause)
                * env;
            r.lean = (0.008 * (t * 1.2).sin() + 0.003 * tap * typing) * env;
            r.hip = (4.0 * (t * 1.2).sin() + 1.8 * tap * typing) * env;
            r.stretch = 1.0 - 0.006 * tap.abs() * typing;
            let scan = (t * 2.6).sin() * 0.28;
            r.look = [
                (scan * (1.0 - pause) + look[0] * 0.45 * pause).clamp(-0.65, 0.65),
                (0.30 * (1.0 - pause) - 0.16 * pause).clamp(-0.35, 0.45),
            ];
            r.head_look = [r.look[0] * 0.65, r.look[1] * 0.72];
            r.smile = if molly { 0.46 + 0.20 * pause } else { 0.34 + 0.22 * pause };
            r.brow = if molly { 0.20 + 0.32 * pause } else { -0.06 + 0.42 * pause };
            r.blush = 0.22 * env;
        }
        // Smooth 3D S-curve torso-and-hip body wave!
        Action::Groove => {
            r.art = stand_art;
            let env = bump(t, 0.0, 4.8);
            let w = t * TAU * 0.82;
            let s = w.sin();
            let c = (w - 0.85).sin();
            r.hip = 29.0 * s * env;
            r.lean = -0.042 * c * env;
            r.turn = 0.24 * s * env;
            r.tilt = 0.14 * c * env;
            r.stretch = 1.0 - 0.040 * (w * 2.0).cos().max(0.0) * env + 0.015 * env;
            r.lift = 14.0 * (w * 2.0 + PI).cos().max(0.0) * env;
            r.breath = (w * 2.0).sin() * 1.15;
            r.look = [(s * 0.38).clamp(-0.6, 0.6), 0.04];
            r.head_look = [(s * 0.55) * env, 0.04 * env];
            r.smile = 0.84 * env + 0.20;
            r.brow = 0.38 + 0.18 * s.abs();
            r.blush = 0.64 * env;
        }
        // Strikes two playful camera/model poses left and right with a cute wink!
        Action::Pose => {
            r.art = stand_art;
            let p1 = bump(t, 0.08, 1.85);
            let p2 = bump(t, 1.90, 3.72);
            let side = p1 - p2;
            let env = (p1 + p2).min(1.0);
            r.hip = 28.0 * side;
            r.lean = -0.036 * side;
            r.turn = 0.25 * side;
            r.tilt = 0.165 * side;
            r.lift = 12.0 * bump(t, 0.05, 0.45) + 12.0 * bump(t, 1.85, 2.25);
            r.stretch = 1.0 + 0.022 * env;
            r.look = [(-side * 0.32 + look[0] * 0.35).clamp(-0.6, 0.6), -0.06 * env];
            r.head_look = [-side * 0.42, -0.08 * env];
            r.blink = (0.92 * bump(t, 0.85, 1.25)).max(r.blink);
            r.smile = 0.94 * env + 0.20;
            r.brow = 0.56 * env;
            r.blush = 0.78 * env;
        }
        // Cute bubbly laughing chuckle with happy squinting eyes & animated mouth!
        Action::Giggle => {
            let env = bump(t, 0.0, 2.6);
            let laugh = (t * 15.5).sin().abs();
            r.lift = (if mood.resting { 3.0 } else { 11.0 }) * laugh * env;
            r.stretch = 1.0 + 0.024 * (t * 15.5).sin() * env;
            r.tilt = 0.11 * (t * 3.6).sin() * env;
            r.hip = (if mood.resting { 5.0 } else { 12.0 }) * (t * 3.6).sin() * env;
            r.blink = (0.86 * bump(t, 0.25, 2.25)).max(r.blink);
            r.talk = (0.48 * laugh + 0.16) * bump(t, 0.15, 2.35);
            r.vowel = 0.82;
            r.smile = 0.98 * env + 0.22;
            r.brow = 0.52 * env;
            r.blush = 0.88 * env;
        }
        // Dreamy upward gaze, soft sighing breath, and gentle floating sway!
        Action::Daydream => {
            let env = bump(t, 0.0, 4.2);
            let drift = (t * TAU / 4.2).sin();
            r.tilt = 0.13 * drift * env;
            r.lean = 0.018 * drift * env;
            r.hip = (if mood.resting { 6.0 } else { 14.0 }) * drift * env;
            r.breath = (t * PI / 2.1).sin() * 1.25;
            r.stretch = 1.0 + 0.022 * bump(t, 0.6, 2.8);
            r.look = [0.28 * drift * env, -0.34 * env];
            r.head_look = [0.36 * drift * env, -0.38 * env];
            r.blink = (0.90 * bump(t, 1.8, 2.5)).max(r.blink);
            r.smile = 0.66 * env + 0.22;
            r.brow = 0.42 * env;
            r.blush = 0.48 * env;
        }
        // Joyful celebratory double-hop cheer!
        Action::Cheer => {
            r.art = stand_art;
            let env = bump(t, 0.0, 2.4);
            let h1 = bump(t, 0.14, 0.72);
            let h2 = bump(t, 0.88, 1.54);
            r.lift = 52.0 * h1 + 42.0 * h2;
            r.stretch = 1.0 - 0.08 * bump(t, 0.0, 0.18) - 0.07 * bump(t, 0.68, 0.92)
                + 0.025 * (h1 + h2).min(1.0);
            r.hip = 18.0 * (t * 6.5).sin() * env;
            r.tilt = 0.13 * (t * 5.2).sin() * env;
            r.look[1] = -0.22 * env;
            r.head_look[1] = -0.26 * env;
            r.talk = 0.50 * (h1 + h2).min(1.0);
            r.vowel = 0.85;
            r.smile = 0.98 * env + 0.18;
            r.brow = 0.72 * env;
            r.blush = 0.86 * env;
        }
        // Graceful 2.5D figure-8 dance glide (replaces flat 360° spin with rich 3D parallax!).
        Action::Twirl => {
            r.art = stand_art;
            let env = bump(t, 0.0, 3.0);
            let w = t * TAU / 1.5;
            let s = w.sin();
            r.shift = 30.0 * (t * TAU / 3.0).sin() * env;
            r.turn = 0.28 * s * env;
            r.lift = 20.0 * (w * 2.0).sin().abs() * env;
            r.hip = 26.0 * s * env;
            r.lean = -0.038 * s * env;
            r.tilt = 0.14 * (w + 0.6).sin() * env;
            r.look = [(s * 0.42).clamp(-0.6, 0.6), -0.06 * env];
            r.head_look = [s * 0.58 * env, -0.08 * env];
            r.smile = 0.92 * env + 0.20;
            r.brow = 0.52 * env;
            r.blush = 0.78 * env;
        }
        // Cute bashful blush, soft head-tilt & playful side-glance!
        Action::Shy => {
            let env = bump(t, 0.0, 2.8);
            let sway = (t * 2.6).sin() * env;
            r.tilt = (-0.15 + 0.05 * sway) * env;
            r.lean = 0.016 * sway;
            r.hip = -12.0 * sway;
            r.stretch = 1.0 - 0.025 * env;
            r.look = [0.42 * env, 0.18 * env];
            r.head_look = [0.24 * env, 0.16 * env];
            r.smile = 0.72 * env + 0.20;
            r.brow = 0.28 * env;
            r.blush = 0.96 * env;
        }
        // Small subtle idle move: gentle cozy humming sway (works both seated & standing).
        Action::Sway => {
            let env = bump(t, 0.0, 3.2);
            let s = (t * TAU / 1.6).sin() * env;
            r.tilt = s * 0.095;
            r.lean = s * 0.018;
            r.hip = -s * (if mood.resting { 7.0 } else { 15.0 });
            r.smile = 0.58 * env + 0.22;
            r.blush = 0.30 * env;
            r.blink = (0.85 * bump(t, 1.1, 1.7)).max(r.blink);
        }
        // Small subtle idle move: cute curious head-tilt & soft glance (works seated & standing).
        Action::Tilt => {
            let env = bump(t, 0.0, 2.4);
            r.tilt = 0.14 * env;
            r.head_look = [0.28 * env, -0.14 * env];
            r.look = [0.35 * env, -0.16 * env];
            r.brow = 0.52 * env;
            r.smile = 0.62 * env + 0.20;
            r.blush = 0.35 * env;
        }
        // COMPLETELY DISTINCT SIGNATURE DANCES — one unique choreography per companion,
        // using pure 2.5D 3D-parallax depth (zero flat-paper 360° squash!).
        Action::Dance => {
            r.art = stand_art;
            let settle = 1.0 - smooth((t - 6.8) / 0.7);
            if chloe {
                // Chloe: Sassy, high-energy summer-pop side-step & double hip-pop strut!
                let beat = t * TAU * 1.18;
                let side = beat.sin();
                let pop = (beat * 2.0).sin();
                r.shift = 36.0 * (beat * 0.5).sin() * settle;
                r.hip = (34.0 * side + 10.0 * pop) * settle;
                r.lean = -0.052 * side * settle;
                r.turn = 0.26 * side * settle;
                r.tilt = (0.16 * side + 0.05 * pop) * settle;
                r.stretch = 1.0 - 0.055 * (beat * 2.0).cos().max(0.0) * settle + 0.020 * settle;
                r.lift = 32.0 * (beat * 2.0 + PI).cos().max(0.0) * settle;
                r.look = [(-side * 0.45 * settle).clamp(-0.65, 0.65), -0.06];
                r.head_look = [-side * 0.62 * settle, -0.06];
                r.talk = 0.36 * (beat * 2.0).sin().max(0.0) * settle;
                r.vowel = 0.75;
                r.blink = (0.88 * bump(t % 3.2, 1.3, 1.7)).max(r.blink);
                r.smile = 0.96;
                r.brow = 0.50 + 0.20 * pop;
                r.blush = 0.80;
            } else if molly {
                // Molly: Breezy, flowing indie-cafe wave dance — wide graceful glides & dreamy hair tosses!
                let beat = t * TAU * 0.76;
                let glide = beat.sin();
                let wave = (beat - 0.9).sin();
                r.shift = 32.0 * glide * settle;
                r.hip = 27.0 * wave * settle;
                r.lean = 0.044 * glide * settle;
                r.turn = 0.24 * glide * settle;
                r.tilt = -0.145 * wave * settle;
                r.stretch = 1.0 - 0.036 * (beat * 2.0).cos().max(0.0) * settle + 0.018 * settle;
                r.lift = 18.0 * (beat * 2.0 + PI).cos().max(0.0) * settle;
                r.breath = (beat * 2.0).sin() * 1.15;
                r.look = [(glide * 0.40 * settle).clamp(-0.6, 0.6), -0.05];
                r.head_look = [glide * 0.60 * settle, -0.06];
                r.blink = (0.88 * bump(t % 4.2, 1.8, 2.6)).max(r.blink);
                r.smile = 0.88;
                r.brow = 0.38 + 0.16 * wave;
                r.blush = 0.70;
            } else {
                // Sali: Smooth, alluring figure-8 hip-sway & S-curve body-roll dance!
                let beat = t * TAU * 0.84;
                let sway = beat.sin();
                let roll = (beat * 2.0 - 0.7).sin();
                r.shift = 16.0 * (beat * 0.5).sin() * settle;
                r.hip = (33.0 * sway + 9.0 * (beat * 2.0).sin()) * settle;
                r.lean = (-0.048 * sway + 0.014 * roll) * settle;
                r.turn = 0.24 * sway * settle;
                r.tilt = (0.15 * sway + 0.05 * roll) * settle;
                r.stretch = 1.0 - 0.048 * (beat * 2.0).cos().max(0.0) * settle + 0.018 * settle;
                r.lift = 20.0 * (beat * 2.0 + PI).cos().max(0.0) * settle;
                r.look = [(-sway * 0.38 * settle).clamp(-0.6, 0.6), 0.05];
                r.head_look = [-sway * 0.55 * settle, 0.04];
                r.blink = (0.86 * bump(t % 3.8, 1.5, 2.2)).max(r.blink);
                r.smile = 0.90;
                r.brow = 0.42 + 0.18 * roll;
                r.blush = 0.78;
            }
        }
        Action::Jump => {
            r.art = stand_art;
            let air = ((t - 0.24) / 0.62).clamp(0.0, 1.0);
            r.lift = 4.0 * air * (1.0 - air) * 92.0;
            r.stretch = 1.0 - 0.11 * bump(t, 0.0, 0.30) - 0.08 * bump(t, 0.84, 1.18)
                + 0.025 * bump(t, 0.24, 0.72);
            r.look[1] = -0.36 * bump(t, 0.12, 0.95);
            r.head_look[1] = -0.45 * bump(t, 0.12, 0.95);
            r.smile = 0.86;
            r.brow = 0.60 * bump(t, 0.12, 0.95);
            r.blush = 0.58;
        }
        Action::Spin => {
            // Dynamic 2.5D rhythmic sway-turn hop (no flat-paper 360° squash!).
            r.art = stand_art;
            let env = bump(t, 0.0, 2.4);
            let s = (t * TAU / 2.4).sin();
            r.turn = 0.30 * s * env;
            r.shift = 24.0 * s * env;
            r.hip = 24.0 * s * env;
            r.lean = -0.036 * s * env;
            r.lift = 22.0 * (t * TAU / 1.2).sin().abs() * env;
            r.tilt = 0.13 * s * env;
            r.smile = 0.88 * env + 0.18;
            r.brow = 0.48 * env;
            r.blush = 0.68 * env;
        }
        Action::Stretch => {
            let up = bump(t, 0.0, 2.6);
            r.stretch = 1.0 + 0.045 * up;
            r.lean = 0.028 * (t * 2.4).sin() * up;
            r.hip = -10.0 * (t * 2.4).sin() * up;
            r.tilt = -0.105 * up;
            r.blink = smooth(up * 2.8);
            r.smile = 0.76 * up;
            r.brow = 0.36 * up;
            r.blush = 0.52 * up;
        }
        Action::Sit => {
            r = pose(
                time,
                look,
                Mood {
                    resting: true,
                    ..mood
                },
                None,
            )
        }
        Action::LookAround => {
            let side = (t * TAU / 3.6).sin();
            r.look = [side * 0.55, -0.10];
            r.head_look = [side * 0.95, -0.12];
            r.tilt = side * 0.12;
            r.lean = side * 0.022;
            r.hip = -side * (if mood.resting { 6.0 } else { 14.0 });
            r.brow = 0.48 * side.abs();
            r.smile = 0.48;
            r.blush = 0.25;
        }
        // Nods off where she sits, and wakes with a little start.
        Action::Nap => {
            r.art = sit_art;
            let wakes = bump(t, 9.0, 9.9);
            let asleep = smooth((t - 0.6) / 1.4) * (1.0 - smooth((t - 8.9) / 0.3));
            let breath = (t * 1.5).sin();
            r.blink = (0.96 * asleep).max(r.blink);
            r.look = [0.0, 0.3 * asleep];
            r.head_look = [0.16 * asleep, (0.55 + 0.10 * breath) * asleep - 0.25 * wakes];
            r.tilt = (0.15 + 0.02 * breath) * asleep;
            r.breath = breath * 1.3;
            r.smile = 0.20;
            r.brow = 0.75 * wakes;
            r.stretch = 1.0 + 0.02 * wakes;
        }
        // Closes her eyes, purses her lips and sends hearts.
        Action::Kiss => {
            let lips = bump(t, 0.25, 1.15);
            let after = bump(t, 1.0, 3.4);
            r.talk = 0.30 * lips;
            r.vowel = -1.0;
            r.blink = (0.92 * bump(t, 0.35, 1.15)).max(r.blink);
            r.tilt = 0.12 * lips - 0.10 * after;
            r.head_look = [0.0, 0.12 * lips - 0.10 * after];
            r.lean = 0.015 * lips;
            r.smile = 0.95 * after;
            r.brow = 0.45 * after;
            r.blush = 0.90 * (lips + after).min(1.0);
        }
        // Looks up at small stars, from one to the next.
        Action::Stars => {
            let env = smooth(t / 0.7) * (1.0 - smooth((t - 7.1) / 0.8));
            let side = (t * 0.8).sin();
            r.look = [0.60 * side * env, -0.75 * env];
            r.head_look = [0.45 * side * env, -0.62 * env];
            r.tilt = 0.09 * side * env;
            r.lean = 0.010 * side * env;
            r.breath = (t * 1.1).sin();
            r.brow = 0.60 * env;
            r.blush = 0.45 * env;
        }
        // Follows a balloon until it is out of sight.
        Action::Balloon => {
            let env = smooth(t / 0.5) * (1.0 - smooth((t - 7.0) / 0.8));
            let [x, y] = balloon(t);
            r.look = [(0.9 * x).clamp(-0.9, 0.9) * env, (1.5 * y - 0.3).clamp(-0.9, 0.6) * env];
            r.head_look = [0.60 * x * env, (1.1 * y - 0.25).clamp(-0.7, 0.5) * env];
            r.tilt = 0.10 * x * env;
            r.hip = if mood.resting { 3.0 } else { 9.0 } * (t * 1.6).sin() * env;
            r.brow = 0.55 * env;
            r.blush = 0.40 * env;
        }
        Action::Party => {
            r.art = stand_art;
            let env = (1.0 - smooth((t - 3.7) / 0.6)) * smooth(t / 0.2);
            let beat = (t * TAU * 1.25).sin();
            r.lift = 40.0 * beat.abs() * env;
            r.stretch = 1.0 - 0.05 * (1.0 - beat.abs()) * env;
            r.hip = 20.0 * beat * env;
            r.turn = 0.20 * (t * TAU * 0.625).sin() * env;
            r.tilt = 0.13 * beat * env;
            r.look[1] = -0.30 * env;
            r.head_look[1] = -0.25 * env;
            r.talk = 0.45 * beat.abs() * env;
            r.vowel = 0.9;
            r.smile = 0.95;
            r.brow = 0.60 * env;
            r.blush = 0.80 * env;
        }
        // Ah... ah... choo!
        Action::Sneeze => {
            let tickle = bump(t, 0.0, sneeze::BURST * 2.0) * f32::from(t < sneeze::BURST);
            let burst = bump(t, sneeze::BURST - 0.05, sneeze::BURST + 0.45);
            let after = bump(t, 1.9, 3.0);
            r.head_look = [0.0, -0.55 * tickle + 0.95 * burst];
            r.look = [0.0, -0.4 * tickle];
            r.tilt = 0.05 * tickle - 0.06 * burst;
            r.stretch = 1.0 + 0.02 * tickle - 0.08 * burst;
            r.lift = if mood.resting { 2.0 } else { 10.0 } * burst;
            r.blink = (0.70 * tickle).max(burst.min(0.55) * 1.8).max(r.blink);
            r.talk = 0.40 * tickle + 0.60 * burst;
            r.vowel = 0.4;
            r.smile = 0.45 * after - 0.15 * tickle;
            r.brow = -0.45 * tickle + 0.45 * after;
            r.blush = 0.25 + 0.60 * after;
        }
        // A small curtsy, with her eyes closed at the lowest point.
        Action::Bow => {
            r.art = stand_art;
            let down = bump(t, 0.2, 2.1);
            let after = bump(t, 1.9, 3.2);
            r.stretch = 1.0 - 0.085 * down + 0.012 * after;
            r.head_look = [0.0, 0.70 * down - 0.12 * after];
            r.look = [0.0, 0.35 * down];
            r.tilt = 0.06 * down - 0.05 * after;
            r.lean = 0.022 * down;
            r.blink = (0.95 * bump(t, 0.6, 1.7)).max(r.blink);
            r.brow = 0.45 * after;
            r.blush = 0.35 + 0.35 * after;
        }
        // Snow falls softly around her, and she watches the flakes.
        Action::Snow => {
            let env = smooth(t / 0.7) * (1.0 - smooth((t - 7.5) / 0.9));
            let side = (t * 1.05).sin();
            let fall = (t * 1.9).cos();
            r.look = [0.65 * side * env, (-0.25 + 0.35 * fall) * env];
            r.head_look = [0.50 * side * env, (-0.22 + 0.25 * fall) * env];
            r.tilt = 0.10 * side * env;
            r.hip = if mood.resting { 4.0 } else { 12.0 } * side * env;
            r.blink = (0.92 * bump(t, 3.9, 4.9)).max(r.blink);
            r.brow = 0.45 * env;
            r.blush = 0.60 * env;
        }
        // Warms her hands on the mug, and drinks twice with her eyes closed.
        Action::Coffee => {
            let sips = coffee::SIPS.iter().any(|(from, to)| (*from..*to).contains(&t));
            r.art = if sips { Art::CoffeeSip } else { Art::Coffee };
            let drinks: f32 = coffee::SIPS.iter().map(|(from, to)| bump(t, from + 0.35, to - 0.25)).sum();
            let enjoys: f32 = coffee::SIPS.iter().map(|(_, to)| bump(t, *to, to + 2.4)).sum();
            r.look = [0.15 * (t * 0.7).sin(), if sips { 0.15 } else { 0.30 - 0.30 * enjoys }];
            r.head_look = [0.14 * (t * 0.7).sin(), -0.20 * drinks + 0.05 * enjoys];
            r.tilt = 0.035 * (t * 0.9).sin() + 0.05 * enjoys;
            r.lean = 0.0;
            r.hip = 0.0;
            r.breath = (t * 1.5).sin() * (1.0 + 0.5 * enjoys);
            r.blink = (0.96 * drinks.min(1.0)).max(0.90 * bump(t, 1.0, 2.6)).max(r.blink);
            r.brow = 0.35 * enjoys;
            r.blush = 0.30 + 0.45 * enjoys.min(1.0);
        }
        // Squirms away from the cursor with her eyes squeezed shut.
        Action::Tickle => {
            let env = smooth(t / 0.15) * (1.0 - smooth((t - 2.1) / 0.6));
            let squirm = (t * 21.0).sin();
            let away = (t * 7.0).sin();
            let low = if mood.resting { 0.4 } else { 1.0 };
            r.shift = (5.0 * squirm + 9.0 * away) * low * env;
            r.hip = 20.0 * (t * 10.5).sin() * low * env;
            r.lean = 0.026 * away * low * env;
            r.tilt = (0.13 * away + 0.03 * squirm) * env;
            r.stretch = 1.0 - 0.035 * (t * 10.5).sin().abs() * env;
            r.lift = 9.0 * squirm.abs() * low * env;
            r.head_look = [0.35 * away * env, 0.22 * env];
            r.blink = (0.97 * env).max(r.blink);
            r.brow = 0.55 * env;
            r.blush = 0.95 * env;
        }
        // Squats, and a proud smile after the last one.
        Action::Workout => {
            r.art = stand_art;
            let env = smooth(t / 0.3) * (1.0 - smooth((t - 5.2) / 0.4));
            let squat = (0.5 - 0.5 * (t * TAU / 1.04).cos()) * env;
            let proud = bump(t, 5.4, 7.0);
            r.stretch = 1.0 - 0.15 * squat + 0.02 * proud;
            r.tilt = 0.03 * (t * 3.0).sin() * env;
            r.hip = 0.0;
            r.look = [0.0, 0.1 * squat];
            r.head_look = [0.0, 0.18 * squat - 0.15 * proud];
            r.talk = 0.30 * (1.0 - squat) * env;
            r.vowel = -0.4;
            r.smile = 0.15 + 0.80 * proud;
            r.brow = -0.35 * squat + 0.60 * proud;
            r.blush = (0.15 * t).min(0.75) * (1.0 - smooth((t - 6.3) / 0.7));
        }
    }
    r
}

/// Where the balloon is, from her head: -1 to 1 across and down. It rises slowly beside her.
pub fn balloon(t: f32) -> [f32; 2] {
    let way = t / Action::Balloon.seconds();
    [0.62 + 0.12 * (t * 1.4).sin() - 0.25 * way, 0.62 - 1.35 * way]
}

pub mod coffee {
    /// From when to when the mug is at her lips, in seconds.
    pub const SIPS: [(f32, f32); 2] = [(3.2, 5.8), (9.0, 11.8)];
}

pub mod sneeze {
    /// When it comes out, in seconds.
    pub const BURST: f32 = 1.25;
}

/// How hard a landing may be for her to stay on her feet.
pub const SMALL_DROP: f32 = 0.48;
/// Seconds spent recovering on the floor in `Art::Landed` before standing back up.
const GETS_UP: f32 = 1.65;

pub fn landing_time(impact: f32) -> f32 {
    if impact > SMALL_DROP {
        GETS_UP + 1.05
    } else {
        1.05
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bump(t: f32, from: f32, to: f32) -> f32 {
    (((t - from) / (to - from)).clamp(0.0, 1.0) * PI).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_move_stays_in_the_window_and_ends_facing_us() {
        for character in [
            Character::Sali,
            Character::Molly,
            Character::Chloe,
        ] {
            let mood = Mood {
                character,
                ..Default::default()
            };
            for (action, name) in Action::ALL {
                assert_eq!(Action::named(name), Some(action));
                let steps = (action.seconds() / 0.02) as usize;
                for i in 0..=steps {
                    let t = i as f32 * 0.02;
                    let r = pose(t, [0.3, 0.1], mood, Some((action, t)));
                    assert!(
                        1500.0 * r.stretch + r.lift < 1685.0,
                        "{character:?} {name} is too tall at {t}"
                    );
                    assert!(
                        r.lean.abs() < 0.08 && r.stretch > 0.8,
                        "{character:?} {name} at {t}"
                    );
                    assert!(
                        r.turn.cos() > 0.90,
                        "{character:?} {name} flattens sideways at {t}"
                    );
                    assert!(r.lift >= -0.01, "{character:?} {name} sinks at {t}");
                }
                let end = pose(9.0, [0.0; 2], mood, Some((action, action.seconds())));
                assert!(
                    end.turn.cos() > 0.99 && end.lift < 12.0,
                    "{character:?} {name} does not land"
                );
            }
        }
    }

    #[test]
    fn waves_in_both_standing_and_sitting_poses() {
        let stand_wave = pose(1.0, [0.0, 0.0], Mood::default(), Some((Action::Wave, 1.0)));
        assert_eq!(stand_wave.art, Art::Wave);
        assert!(stand_wave.arm_wave.abs() > 0.01);

        let sit_wave = pose(
            1.0,
            [0.0, 0.0],
            Mood {
                resting: true,
                ..Default::default()
            },
            Some((Action::Wave, 1.0)),
        );
        assert_eq!(sit_wave.art, Art::SitWave);
        assert!(sit_wave.arm_wave.abs() > 0.01);
    }

    #[test]
    fn everybody_has_a_picture_for_every_pose() {
        let sali = Art::ALL.into_iter().take_while(|a| *a != Art::Molly);
        for pose in sali.filter(|a| *a != Art::Back) {
            for who in [Character::Molly, Character::Chloe] {
                let own = who.art(pose);
                assert_ne!(own, pose, "{who:?} {pose:?}");
                assert_eq!(own.is_low(), pose.is_low() && (pose != Art::SitWave || who.waves_sitting()), "{who:?} {pose:?}");
            }
        }
    }

    #[test]
    fn dozes_at_night_only_when_resting() {
        let closed = |resting| {
            let mood = Mood {
                resting,
                sleepy: true,
                ..Default::default()
            };
            let all = (0..600).map(|i| pose(i as f32 * 0.1, [0.0, 0.0], mood, None));
            all.filter(|r| r.blink > 0.9).count()
        };
        assert!(closed(true) > 400 && closed(true) < 600);
        assert!(closed(false) < 100);
    }

    #[test]
    fn carrying_falling_and_crash_landing_use_dedicated_poses() {
        let gentle_carry = pose(
            1.2,
            [0.0, 0.0],
            Mood {
                resting: true,
                carrying: Some(([40.0, 0.0], -0.2, false)),
                ground_shadow: 0.2,
                ..Default::default()
            },
            None,
        );
        assert_eq!(gentle_carry.art, Art::DragDangle);

        let panicked_carry = pose(
            1.2,
            [0.0, 0.0],
            Mood {
                resting: true,
                carrying: Some(([480.0, -320.0], -0.65, true)),
                ground_shadow: 0.2,
                ..Default::default()
            },
            None,
        );
        assert_eq!(panicked_carry.art, Art::Scared);
        assert!(panicked_carry.lean < -0.02 && panicked_carry.blush > 0.5);

        let falling = pose(
            1.5,
            [0.0, 0.0],
            Mood {
                falling: Some([80.0, 900.0]),
                ground_shadow: 0.3,
                ..Default::default()
            },
            None,
        );
        assert_eq!(falling.art, Art::Fall);

        let landed = |t, impact| {
            let mood = Mood {
                landing: Some((t, impact)),
                ..Default::default()
            };
            pose(3.0, [0.0, 0.0], mood, None).art
        };
        assert_eq!(landed(0.5, 1.0), Art::Landed, "crash-landed pose on floor");
        assert_eq!(landed(2.0, 1.0), Art::Stand, "up again after recovery");
        assert_eq!(landed(0.5, 0.35), Art::Stand, "a tiny hop stays standing");
    }
}
