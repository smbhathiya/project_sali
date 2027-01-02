//! Sali's body language, waving-hand greetings, subtle idle movements, multiple standing &
//! sitting poses, collar-dangling/scared drag reactions, and free-fall crash-landings.

use super::person::Art;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Greet,
    Wave,
    Sway,
    Tilt,
    Dance,
    Jump,
    Spin,
    Stretch,
    Sit,
    LookAround,
}

impl Action {
    pub const ALL: [(Self, &str); 10] = [
        (Self::Greet, "greet"),
        (Self::Wave, "wave"),
        (Self::Sway, "sway"),
        (Self::Tilt, "tilt"),
        (Self::Dance, "dance"),
        (Self::Jump, "jump"),
        (Self::Spin, "spin"),
        (Self::Stretch, "stretch"),
        (Self::Sit, "sit"),
        (Self::LookAround, "look_around"),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(a, _)| *a)
    }

    pub fn seconds(self) -> f32 {
        match self {
            Self::Greet => 2.1,
            Self::Wave => 2.3,
            Self::Sway => 3.2,
            Self::Tilt => 2.4,
            Self::Dance => 7.6,
            Self::Jump => 1.25,
            Self::Spin => 1.5,
            Self::Stretch => 2.6,
            Self::Sit => 9.0,
            Self::LookAround => 3.6,
        }
    }

    /// True for full-body moves that require standing up on her feet.
    pub fn requires_standing(self) -> bool {
        matches!(self, Self::Dance | Self::Jump | Self::Spin)
    }
}

/// What Sali feels and experiences between scripted actions.
#[derive(Clone, Copy, Default)]
pub struct Mood {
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

    let mut r = Rig {
        art: if mood.resting { sit_art } else { stand_art },
        look,
        head_look: [look[0], look[1] * 0.94],
        tilt: look[0] * 0.135 - look[0] * look[1] * 0.035
            + (time * 0.55).sin() * 0.020
            + mood.worry * 0.045,
        lean: look[0] * 0.020 + (time * 0.65).sin() * 0.006,
        hip: -look[0] * 8.5 + (time * 0.65).sin() * 7.5 * calm,
        stretch: 1.0 + up_gaze * 0.010 - mood.worry * 0.012,
        breath: (time * (1.55 + mood.worry * 1.5)).sin(),
        smile: 0.22 * calm - 0.32 * mood.worry,
        brow: up_gaze * 0.34 - 0.62 * mood.worry,
        blush: 0.08 * calm,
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
            r.lean = (swing * 0.062 + 0.015 * (time * 17.0).sin()).clamp(-0.076, 0.076);
            r.hip = swing * 24.0 + 18.0 * (time * 15.0).sin();
            r.shift = 4.0 * (time * 24.0).sin();
            r.tilt = -swing * 0.14 + 0.09 * (time * 13.0).cos();
            r.stretch = 1.0 + pull_up * 0.010 + 0.005 * (time * 16.0).sin();
            r.look = [
                ((vx / 340.0).tanh() * 0.55 + 0.35 * (time * 7.5).sin()).clamp(-0.85, 0.85),
                (0.22 + vy / 1100.0).clamp(-0.45, 0.45),
            ];
            r.head_look = [r.look[0] * 0.80, r.look[1] * 0.75];
            r.talk = 0.0;
            r.smile = 0.0;
            r.brow = 0.0;
            r.blush = 0.68;
        } else {
            // Held suspended by her stretched sweater collar, swinging softly like a kitten!
            r.art = Art::DragDangle;
            r.lift = 18.0 + 6.0 * (time * 4.2).sin();
            r.lean = (swing * 0.056 + 0.010 * (time * 3.6).sin()).clamp(-0.074, 0.074);
            r.hip = swing * 22.0 + 7.0 * (time * 4.8).sin();
            r.tilt = -swing * 0.11 + 0.05 * (time * 3.6).cos();
            r.stretch = 1.008 + pull_up * 0.010;
            r.look = [
                (vx / 380.0).tanh() * 0.45,
                (0.18 + vy / 1200.0).clamp(-0.35, 0.42),
            ];
            r.head_look = [r.look[0] * 0.75, r.look[1] * 0.70];
            r.talk = 0.0;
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
        r.stretch = 1.0 + fall * 0.016;
        r.lean = (drift * 0.048 + 0.016 * (time * 19.0).sin()).clamp(-0.072, 0.072);
        r.hip = drift * 18.0 + 16.0 * (time * 18.0).sin();
        r.shift = 3.5 * (time * 22.0).cos();
        r.tilt = -drift * 0.12 + 0.08 * (time * 15.0).sin();
        r.look = [(vx / 450.0).tanh() * 0.45, 0.38];
        r.head_look = [r.look[0], 0.30];
        r.talk = 0.0;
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
        r.lift = 16.0 * impact * bump(t, 0.12, 0.38);
        r.stretch = 1.0 - 0.19 * bump(t, -0.08, 0.22) - 0.06 * bump(t, 0.38, 0.62);
        r.tilt = 0.15 * (t * 7.5).sin() * daze;
        r.lean = 0.024 * (t * 7.5).cos() * daze;
        r.look = [0.52 * (t * 9.0).cos() * daze, 0.30 * (t * 9.0).sin() * daze];
        r.head_look = [0.38 * (t * 7.5).sin() * daze, 0.14 * daze];
        r.blink = bump(t, 0.10, 0.46).max(bump(t, 1.05, 1.35));
        r.talk = 0.0; // Landed pose already has a startled open "oof!" mouth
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
        r.lift = 30.0 * amp * bump(t, 0.20, 0.58);
        r.stretch = (1.0 - 0.14 * amp * bump(t, 0.0, 0.24) + 0.036 * amp * bump(t, 0.22, 0.58)
            - 0.042 * amp * bump(t, 0.58, 0.86))
        .clamp(0.82, 1.06);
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
        // Attentively leaning in slightly while listening to your voice.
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
            r.art = if mood.resting { Art::SitWave } else { Art::Wave };
            r.arm_wave = 0.22 * (t * 11.2).sin() * env;
            if !mood.resting {
                r.lift = if action == Action::Greet {
                    28.0 * bump(t, 0.08, 0.48) + 14.0 * bump(t, 0.50, 0.86)
                } else {
                    10.0 * bump(t, 0.12, 0.55)
                };
            }
            r.stretch = 1.0 + 0.018 * env;
            r.tilt = 0.11 * (t * 4.8).sin() * env;
            r.hip = (if mood.resting { 6.0 } else { 14.0 }) * (t * 4.8).sin() * env;
            r.smile = 0.94 * env + 0.22 * (1.0 - env);
            r.brow = 0.58 * env;
            r.blush = 0.72 * env;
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
        Action::Dance => {
            r.art = stand_art;
            let settle = 1.0 - smooth((t - 6.8) / 0.7);
            let beat = t * TAU * 0.95;
            let side = beat.sin();
            r.hip = 25.0 * side * settle;
            r.lean = side * 0.046 * settle;
            r.tilt = -side * 0.135 * settle;
            r.stretch = 1.0 - 0.052 * (beat * 2.0).cos().max(0.0) * settle + 0.02 * settle;
            r.lift = 28.0 * (beat * 2.0 + PI).cos().max(0.0) * settle;
            r.look = [side * 0.50 * settle, -0.05];
            r.head_look = [side * 0.75 * settle, -0.06];
            r.turn = TAU * smooth((t - 3.2) / 1.1);
            r.smile = 0.90;
            r.brow = 0.42 + 0.18 * (beat * 2.0).sin();
            r.blush = 0.72;
        }
        Action::Jump => {
            r.art = stand_art;
            let air = ((t - 0.24) / 0.62).clamp(0.0, 1.0);
            r.lift = 4.0 * air * (1.0 - air) * 92.0;
            r.stretch = 1.0 - 0.15 * bump(t, 0.0, 0.30) - 0.11 * bump(t, 0.84, 1.18)
                + 0.03 * bump(t, 0.24, 0.72);
            r.look[1] = -0.36 * bump(t, 0.12, 0.95);
            r.head_look[1] = -0.45 * bump(t, 0.12, 0.95);
            r.smile = 0.86;
            r.brow = 0.60 * bump(t, 0.12, 0.95);
            r.blush = 0.58;
        }
        Action::Spin => {
            r.art = stand_art;
            r.turn = TAU * smooth(t / 1.28);
            r.lift = 20.0 * bump(t, 0.08, 1.22);
            r.tilt = 0.08 * (t * PI / 0.75).sin() * (1.0 - t / 1.5).max(0.0);
            r.smile = 0.84;
            r.brow = 0.45;
            r.blush = 0.62;
        }
        Action::Stretch => {
            let up = bump(t, 0.0, 2.6);
            r.stretch = 1.0 + 0.052 * up;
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
    }
    r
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
        for (action, name) in Action::ALL {
            assert_eq!(Action::named(name), Some(action));
            let steps = (action.seconds() / 0.02) as usize;
            for i in 0..=steps {
                let t = i as f32 * 0.02;
                let r = pose(t, [0.3, 0.1], Mood::default(), Some((action, t)));
                assert!(
                    1500.0 * r.stretch + r.lift < 1685.0,
                    "{name} is too tall at {t}"
                );
                assert!(r.lean.abs() < 0.08 && r.stretch > 0.8, "{name} at {t}");
                assert!(r.lift >= -0.01, "{name} sinks at {t}");
            }
            let end = pose(
                9.0,
                [0.0; 2],
                Mood::default(),
                Some((action, action.seconds())),
            );
            assert!(
                end.turn.cos() > 0.99 && end.lift < 12.0,
                "{name} does not land"
            );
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
