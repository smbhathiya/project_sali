//! Sali's body language: a small skeleton and the moves she can play.

use std::f32::consts::{PI, TAU};

type V3 = [f32; 3];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Greet,
    Wave,
    Dance,
    Stretch,
    Jump,
    Spin,
    Shrug,
    LookAround,
}

impl Action {
    pub const ALL: [(Self, &str); 8] = [
        (Self::Greet, "greet"),
        (Self::Wave, "wave"),
        (Self::Dance, "dance"),
        (Self::Stretch, "stretch"),
        (Self::Jump, "jump"),
        (Self::Spin, "spin"),
        (Self::Shrug, "shrug"),
        (Self::LookAround, "look_around"),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(a, _)| *a)
    }

    pub fn seconds(self) -> f32 {
        match self {
            Self::Greet => 2.6,
            Self::Wave => 2.4,
            Self::Dance => 7.0,
            Self::Stretch => 3.6,
            Self::Jump => 1.3,
            Self::Spin => 1.7,
            Self::Shrug => 1.8,
            Self::LookAround => 3.6,
        }
    }
}

/// What Sali does between actions.
#[derive(Clone, Copy, Default)]
pub struct Mood {
    pub thinking: bool,
    pub asking: bool,
    pub talking: bool,
    /// 0 relaxed, 1 strained.
    pub worry: f32,
}

/// Joint positions in metres; index 0 is her left side (+x), index 1 her right.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rig {
    pub time: f32,
    pub blink: f32,
    /// Head yaw and pitch.
    pub look: [f32; 2],
    pub tilt: f32,
    pub smile: f32,
    pub talk: f32,
    /// Turn, lean sideways, bow forwards.
    pub body: V3,
    /// Hips moved sideways, whole body lifted.
    pub hips: [f32; 2],
    pub wrist: [V3; 2],
    pub fingers: [V3; 2],
    pub palm: [V3; 2],
    pub spread: [f32; 2],
    pub ankle: [V3; 2],
}

const SHOULDER: V3 = [0.158, 1.362, -0.005];
const UPPER_ARM: f32 = 0.262;
const FOREARM: f32 = 0.232;
const THIGH: f32 = 0.405;
const SHIN: f32 = 0.4;

impl Default for Rig {
    fn default() -> Self {
        Self {
            time: 0.0,
            blink: 0.0,
            look: [0.0; 2],
            tilt: 0.0,
            smile: 1.0,
            talk: 0.0,
            body: [0.0; 3],
            hips: [0.0; 2],
            wrist: [[0.212, 0.885, 0.045], [-0.212, 0.885, 0.045]],
            fingers: [[-0.05, -1.0, 0.1], [0.05, -1.0, 0.1]],
            palm: [[-0.9, 0.0, 0.3], [0.9, 0.0, 0.3]],
            spread: [0.0; 2],
            ankle: [[0.084, 0.09, -0.012], [-0.084, 0.09, -0.012]],
        }
    }
}

pub fn unit(v: V3) -> V3 {
    let len = dot(v, v).sqrt().max(1e-6);
    v.map(|x| x / len)
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn along(from: V3, dir: V3, by: f32) -> V3 {
    [
        from[0] + dir[0] * by,
        from[1] + dir[1] * by,
        from[2] + dir[2] * by,
    ]
}

/// Where a two-bone limb bends, pointing the joint towards `pole`.
fn joint(from: V3, to: V3, first: f32, second: f32, pole: V3) -> V3 {
    let gap = sub(to, from);
    let dir = unit(gap);
    let len = dot(gap, gap)
        .sqrt()
        .clamp((first - second).abs() + 0.001, first + second);
    let reach = (first * first - second * second + len * len) / (2.0 * len);
    let out = unit(along(pole, dir, -dot(pole, dir)));
    along(
        along(from, dir, reach),
        out,
        (first * first - reach * reach).max(0.0).sqrt(),
    )
}

impl Rig {
    pub fn elbows(&self) -> [V3; 2] {
        [1.0, -1.0].map(|s| {
            let i = (s < 0.0) as usize;
            let shoulder = [s * SHOULDER[0], SHOULDER[1], SHOULDER[2]];
            let high = ((self.wrist[i][1] - 1.3) * 3.0).clamp(0.0, 1.0);
            let pole = [s * (0.5 + high), -0.5, -0.6 + high * 0.4];
            joint(shoulder, self.wrist[i], UPPER_ARM, FOREARM, pole)
        })
    }

    pub fn knees(&self) -> [V3; 2] {
        [1.0, -1.0].map(|s| {
            let hip = [self.hips[0] + s * 0.074, 0.88, 0.0];
            joint(
                hip,
                self.ankle[(s < 0.0) as usize],
                THIGH,
                SHIN,
                [s * 0.15, 0.0, 1.0],
            )
        })
    }

    /// Place a hand: wrist position, where the fingers point and where the palm faces.
    /// Sideways values are mirrored, so a positive x is always away from the body.
    fn hand(&mut self, i: usize, wrist: V3, fingers: V3, palm: V3, spread: f32) {
        let s = 1.0 - 2.0 * i as f32;
        let flip = |v: V3| [v[0] * s, v[1], v[2]];
        self.wrist[i] = flip(wrist);
        self.fingers[i] = flip(fingers);
        self.palm[i] = flip(palm);
        self.spread[i] = spread;
    }

    fn parts(&mut self) -> Vec<&mut f32> {
        let mut all: Vec<&mut f32> = self.look.iter_mut().collect();
        all.extend([&mut self.tilt, &mut self.smile, &mut self.talk]);
        all.extend(&mut self.body);
        all.extend(&mut self.hips);
        for pair in [
            &mut self.wrist,
            &mut self.fingers,
            &mut self.palm,
            &mut self.ankle,
        ] {
            all.extend(pair.iter_mut().flatten());
        }
        all.extend(&mut self.spread);
        all
    }

    /// Move part of the way towards another pose.
    pub fn ease_to(&mut self, mut goal: Rig, amount: f32) {
        for (now, goal) in self.parts().into_iter().zip(goal.parts()) {
            *now += (*goal - *now) * amount;
        }
    }
}

/// The pose to move towards. `action` carries the seconds since it began; `look` is the
/// direction of the mouse.
pub fn pose(time: f32, look: [f32; 2], mood: Mood, action: Option<(Action, f32)>) -> Rig {
    let mut r = Rig {
        look,
        ..Default::default()
    };
    // Standing: weight shifts slowly from one leg to the other.
    let sway = (time * 0.7).sin();
    r.hips[0] = sway * 0.014;
    r.body[1] = -sway * 0.02;
    r.body[0] = look[0] * 0.25;
    r.tilt = (time * 0.43).sin() * 0.05;
    r.smile = 1.0 - mood.worry * 1.9;
    for w in &mut r.wrist {
        w[2] += (time * 0.9).sin() * 0.008;
    }
    if mood.talking {
        r.talk = ((time * 11.0).sin() * 0.5 + 0.5) * ((time * 3.1).sin() * 0.3 + 0.7);
        let beat = (time * 2.6).sin();
        r.hand(
            0,
            [0.2, 1.1 + beat * 0.03, 0.2],
            [0.25, 0.3, 1.0],
            [-0.3, 1.0, 0.0],
            0.6,
        );
    } else if mood.asking {
        r.hand(0, [0.3, 1.5, 0.1], [0.0, 1.0, 0.1], [0.0, 0.0, 1.0], 0.3);
    } else if mood.thinking {
        r.look = [-0.3, -0.22];
        r.tilt = 0.1;
        r.smile = 0.3;
        r.hand(
            1,
            [0.075, 1.35, 0.17],
            [-0.25, 1.0, -0.1],
            [-0.4, 0.0, -1.0],
            0.0,
        );
        r.hand(
            0,
            [-0.03, 1.1, 0.16],
            [-1.0, 0.1, 0.1],
            [0.0, 0.0, -1.0],
            0.0,
        );
    }
    let Some((action, t)) = action else { return r };
    match action {
        // Palms together and a small bow.
        Action::Greet => {
            for i in 0..2 {
                r.hand(i, [0.022, 1.2, 0.2], [0.0, 1.0, 0.1], [-1.0, 0.0, 0.0], 0.0);
            }
            r.look = [0.0, 0.1];
            r.body = [0.0, 0.0, 0.3 * bump(t, 0.6, 2.0)];
        }
        Action::Wave => {
            let swing = (t * 11.0).sin();
            r.hand(
                0,
                [0.33 + swing * 0.05, 1.5, 0.1],
                [swing * 0.35, 1.0, 0.05],
                [0.0, 0.0, 1.0],
                1.0,
            );
            r.tilt = -0.1;
        }
        Action::Dance => {
            let beat = t * TAU * 1.05;
            let (side, step) = (beat.sin(), (beat * 2.0).sin().abs());
            r.hips = [side * 0.055, -0.03 + step * 0.03];
            r.body = [side * 0.3, -side * 0.12, 0.03];
            r.tilt = side * 0.16;
            r.look = [side * 0.2, 0.0];
            let high = (t * 0.9).sin() * 0.5 + 0.5;
            for i in 0..2 {
                let s = side * (1.0 - 2.0 * i as f32);
                let y = 1.15 + 0.38 * high + s * 0.12;
                r.hand(i, [0.27, y, 0.16], [0.2, 1.0, 0.2], [-0.5, 0.0, 1.0], 0.6);
                r.ankle[i][1] += (s * 0.1).max(0.0);
                r.ankle[i][2] -= (s * 0.05).max(0.0);
            }
        }
        Action::Stretch => {
            for i in 0..2 {
                r.hand(
                    i,
                    [0.07, 1.84, 0.02],
                    [-0.15, 1.0, 0.0],
                    [0.0, 0.3, 1.0],
                    0.3,
                );
            }
            r.body = [0.0, 0.17 * (t * 1.9).sin(), -0.06];
            r.look = [0.0, -0.2];
            r.blink = 1.0;
        }
        Action::Jump => {
            let crouch = bump(t, 0.0, 0.4) + 0.6 * bump(t, 0.85, 1.25);
            let air = ((t - 0.35) / 0.5).clamp(0.0, 1.0);
            let height = 4.0 * air * (1.0 - air) * 0.14;
            r.hips[1] = height;
            // Bending the knees: feet rise towards the hips while the body drops.
            for a in &mut r.ankle {
                a[1] += 0.1 * crouch;
            }
            r.hips[1] -= 0.1 * crouch;
            r.body[2] = 0.2 * crouch;
            if air > 0.0 && air < 1.0 {
                for i in 0..2 {
                    r.hand(i, [0.3, 1.62, 0.06], [0.3, 1.0, 0.0], [0.0, 0.0, 1.0], 1.0);
                }
            }
        }
        Action::Spin => {
            let turn = (t / 1.3).clamp(0.0, 1.0);
            r.body[0] = TAU * turn * turn * (3.0 - 2.0 * turn);
            r.look = [0.0; 2];
            for i in 0..2 {
                r.hand(
                    i,
                    [0.38, 1.16, 0.06],
                    [1.0, -0.2, 0.0],
                    [0.0, -1.0, 0.0],
                    0.5,
                );
            }
        }
        Action::Shrug => {
            for i in 0..2 {
                r.hand(i, [0.3, 1.16, 0.17], [0.8, 0.25, 0.5], [0.0, 1.0, 0.2], 0.8);
            }
            r.tilt = 0.2;
            r.smile = 0.2;
        }
        Action::LookAround => {
            let side = (t * TAU / 3.6).sin();
            r.look = [side * 0.9, -0.05];
            r.body = [side * 0.45, 0.0, 0.0];
            // A hand above the eyes, as if searching far away.
            r.hand(
                1,
                [0.15, 1.6, 0.17],
                [-1.0, 0.25, 0.1],
                [0.0, -1.0, 0.1],
                0.0,
            );
        }
    }
    r
}

/// Rises from 0 to 1 and back between two moments.
fn bump(t: f32, from: f32, to: f32) -> f32 {
    (((t - from) / (to - from)).clamp(0.0, 1.0) * PI).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_move_keeps_the_body_in_one_piece() {
        let length = |a, b| dot(sub(a, b), sub(a, b)).sqrt();
        for (action, name) in Action::ALL {
            assert_eq!(Action::named(name), Some(action));
            let mut t = 0.0;
            while t < action.seconds() {
                let r = pose(t, [0.3, 0.1], Mood::default(), Some((action, t)));
                let (elbows, knees) = (r.elbows(), r.knees());
                for i in 0..2 {
                    let s = 1.0 - 2.0 * i as f32;
                    let shoulder = [s * SHOULDER[0], SHOULDER[1], SHOULDER[2]];
                    assert!(
                        (length(shoulder, elbows[i]) - UPPER_ARM).abs() < 0.01,
                        "{name}"
                    );
                    assert!(
                        length(elbows[i], r.wrist[i]) < FOREARM + 0.04,
                        "{name} arm at {t}"
                    );
                    assert!(
                        length(knees[i], r.ankle[i]) < SHIN + 0.03,
                        "{name} leg at {t}"
                    );
                }
                t += 0.05;
            }
        }
    }
}
