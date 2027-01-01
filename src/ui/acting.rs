//! Sali's body language: the moves she can play and how she stands in between.

use super::person::Art;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Greet,
    Dance,
    Jump,
    Spin,
    Stretch,
    Sit,
    LookAround,
}

impl Action {
    pub const ALL: [(Self, &str); 7] = [
        (Self::Greet, "greet"),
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
            Self::Greet => 1.8,
            Self::Dance => 7.6,
            Self::Jump => 1.2,
            Self::Spin => 1.5,
            Self::Stretch => 2.6,
            Self::Sit => 9.0,
            Self::LookAround => 3.6,
        }
    }
}

/// What Sali does between actions.
#[derive(Clone, Copy, Default)]
pub struct Mood {
    /// Nobody needs her: she sits in her corner.
    pub resting: bool,
    pub thinking: bool,
    pub asking: bool,
    pub talking: bool,
    /// 0 relaxed, 1 strained.
    pub worry: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rig {
    pub art: Art,
    /// -1..1, right and down.
    pub look: [f32; 2],
    /// Head tilt in radians.
    pub tilt: f32,
    /// How far the body leans sideways at the head, compared with her height.
    pub lean: f32,
    /// Steps to the side, in art pixels.
    pub shift: f32,
    /// Height off the ground, in art pixels.
    pub lift: f32,
    /// 1 normal, less is squashed.
    pub stretch: f32,
    /// Turn around her own axis, in radians.
    pub turn: f32,
    pub breath: f32,
    pub blink: f32,
    pub talk: f32,
}

impl Default for Rig {
    fn default() -> Self {
        Self {
            art: Art::Stand,
            look: [0.0; 2],
            tilt: 0.0,
            lean: 0.0,
            shift: 0.0,
            lift: 0.0,
            stretch: 1.0,
            turn: 0.0,
            breath: 0.0,
            blink: 0.0,
            talk: 0.0,
        }
    }
}

impl Rig {
    /// Move part of the way towards another pose. The picture itself is not blended.
    pub fn ease_to(&mut self, goal: &Rig, amount: f32) {
        let ease = |now: &mut f32, goal: f32| *now += (goal - *now) * amount;
        ease(&mut self.look[0], goal.look[0]);
        ease(&mut self.look[1], goal.look[1]);
        ease(&mut self.tilt, goal.tilt);
        ease(&mut self.lean, goal.lean);
        ease(&mut self.shift, goal.shift);
        ease(&mut self.lift, goal.lift);
        ease(&mut self.stretch, goal.stretch);
        ease(&mut self.turn, goal.turn);
        ease(&mut self.breath, goal.breath);
        ease(&mut self.talk, goal.talk);
    }
}

/// The pose to move towards. `action` carries the seconds since it began; `look` is the
/// direction of the mouse.
pub fn pose(time: f32, look: [f32; 2], mood: Mood, action: Option<(Action, f32)>) -> Rig {
    let mut r = Rig {
        look,
        tilt: look[0] * 0.07 + (time * 0.5).sin() * 0.018 + mood.worry * 0.05,
        lean: (time * 0.7).sin() * 0.006,
        stretch: 1.0 - mood.worry * 0.012,
        breath: (time * (1.7 + mood.worry * 1.6)).sin(),
        ..Default::default()
    };
    if mood.worry > 0.9 {
        r.look[1] = r.look[1].max(0.35);
    }
    if mood.talking {
        r.talk = ((time * 12.0).sin() * 0.5 + 0.5) * ((time * 3.7).sin() * 0.35 + 0.65);
        r.tilt += (time * 2.3).sin() * 0.05;
        r.lean += (time * 1.9).sin() * 0.012;
    } else if mood.asking {
        r.stretch += 0.02 * (time * 7.0).sin();
        r.tilt += 0.06;
    } else if mood.thinking {
        // Working: she paces from side to side with small steps.
        let pace = (time * 1.5).sin();
        r.shift = 95.0 * pace;
        r.lift = 16.0 * (time * 7.5).sin().abs();
        r.lean = 0.02 * (time * 1.5).cos();
        r.tilt = 0.05 * (time * 7.5).sin();
        r.look = [(time * 1.5).cos(), -0.35];
    } else if mood.resting {
        r.art = Art::Sit;
    }
    let Some((action, t)) = action else { return r };
    match action {
        // A happy bounce and a nod.
        Action::Greet => {
            r.lift = 45.0 * bump(t, 0.1, 0.5) + 25.0 * bump(t, 0.5, 0.8);
            r.stretch = 1.0 - 0.07 * bump(t, 0.0, 0.2) + 0.03 * bump(t, 0.15, 0.5);
            r.tilt = 0.13 * (t * 5.0).sin() * (1.0 - t / 1.8).max(0.0);
            r.look[1] = 0.5 * bump(t, 0.8, 1.5);
        }
        Action::Dance => {
            let beat = t * TAU * 0.95;
            let side = beat.sin();
            r.lean = side * 0.05;
            r.tilt = -side * 0.13;
            r.stretch = 1.0 - 0.055 * (beat * 2.0).cos().max(0.0) + 0.02;
            r.lift = 30.0 * (beat * 2.0 + PI).cos().max(0.0) * (1.0 - smooth((t - 6.8) / 0.7));
            r.look = [side * 0.7, 0.0];
            r.turn = TAU * smooth((t - 3.2) / 1.1);
        }
        Action::Jump => {
            let air = ((t - 0.25) / 0.6).clamp(0.0, 1.0);
            r.lift = 4.0 * air * (1.0 - air) * 95.0;
            r.stretch = 1.0 - 0.16 * bump(t, 0.0, 0.32) - 0.12 * bump(t, 0.82, 1.15)
                + 0.03 * bump(t, 0.25, 0.7);
            r.look[1] = -0.4;
        }
        Action::Spin => {
            r.turn = TAU * smooth(t / 1.25);
            r.lift = 18.0 * bump(t, 0.1, 1.2);
        }
        Action::Stretch => {
            let up = bump(t, 0.0, 2.6);
            r.stretch = 1.0 + 0.06 * up;
            r.lean = 0.03 * (t * 2.4).sin() * up;
            r.tilt = -0.1 * up;
            r.blink = smooth(up * 3.0);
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
            r.look = [side, -0.1];
            r.tilt = side * 0.1;
            r.lean = side * 0.018;
        }
    }
    r
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rises from 0 to 1 and back between two moments.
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
}
