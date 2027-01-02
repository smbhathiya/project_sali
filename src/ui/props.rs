//! What appears around a girl while she acts: hearts, stars, steam, snow and confetti.

use super::acting::{Action, balloon, coffee, sneeze};
use super::theme::bold;
use eframe::egui::{
    Align2, Color32, FontId, Mesh, Painter, Pos2, Shape, Stroke, Vec2, pos2, vec2,
};
use std::f32::consts::{PI, TAU};

/// Where things are on the screen, and how big she is.
pub struct Place {
    pub mouth: Pos2,
    pub top: Pos2,
    pub feet: Pos2,
    pub scale: f32,
}

const PINK: Color32 = Color32::from_rgb(255, 92, 128);
const PARTY: [Color32; 6] = [
    PINK,
    Color32::from_rgb(255, 190, 60),
    Color32::from_rgb(90, 200, 140),
    Color32::from_rgb(90, 170, 255),
    Color32::from_rgb(180, 120, 255),
    Color32::from_rgb(255, 140, 90),
];

/// A number between 0 and 1 that is always the same for the same `i`.
fn chance(i: usize) -> f32 {
    ((i as f32 * 12.9898 + 4.1).sin() * 43758.547).fract().abs()
}

/// Fades in at the start of 0 to 1, and out at its end.
fn fade(life: f32) -> f32 {
    ((life / 0.15).min((1.0 - life) / 0.35)).clamp(0.0, 1.0)
}

/// How far the `i`-th thing of a stream is on its way, if it is there at time `t`.
fn life(t: f32, i: usize, gap: f32, lasts: f32, until: f32) -> Option<f32> {
    let born = i as f32 * gap;
    (born < until).then(|| (t - born) / lasts).filter(|l| (0.0..1.0).contains(l))
}

/// From -0.5 to 0.5 to a place left or right of her, so that nothing falls across her face.
fn beside(x: f32) -> f32 {
    x.signum() * (52.0 + 2.0 * x.abs() * 46.0)
}

pub fn draw(p: &Painter, action: Action, t: f32, at: &Place) {
    let k = at.scale;
    let end = action.seconds();
    match action {
        Action::Nap => {
            for i in 0..12 {
                let Some(l) = life(t - 1.2, i, 0.9, 2.6, end - 3.6) else { continue };
                let to = at.top + vec2(26.0 + 30.0 * l + 6.0 * (l * 7.0).sin(), 34.0 - 50.0 * l) * k;
                let font = FontId::new((11.0 + 13.0 * l) * k, bold());
                for (off, color) in [(1.2, Color32::from_black_alpha(150)), (0.0, Color32::from_rgb(190, 205, 255))] {
                    p.text(to + Vec2::splat(off), Align2::CENTER_CENTER, "Z", font.clone(), color.gamma_multiply(fade(l)));
                }
            }
        }
        Action::Kiss => {
            for i in 0..7 {
                let Some(l) = life(t - 0.9, i, 0.22, 1.7, 2.0) else { continue };
                let side = chance(i) - 0.35;
                let to = at.mouth + vec2(52.0 + 44.0 * l * (0.6 + side), -66.0 * l * (0.6 + chance(i + 9)) + 5.0 * (l * 9.0).sin()) * k;
                heart(p, to, (4.0 + 7.0 * l.sqrt()) * k, PINK.gamma_multiply(fade(l)));
            }
        }
        Action::Stars => {
            let show = (t / 0.6).min((end - t) / 0.7).clamp(0.0, 1.0);
            for i in 0..11 {
                let to = at.top + vec2((chance(i) - 0.5) * 150.0, 18.0 - 52.0 * chance(i + 30)) * k;
                let twinkle = 0.55 + 0.45 * (t * (1.6 + 1.5 * chance(i + 8)) + i as f32 * 1.7).sin();
                let born = ((t - 0.15 * i as f32) / 0.4).clamp(0.0, 1.0);
                star(p, to, (2.5 + 5.0 * chance(i + 60)) * (0.7 + 0.3 * twinkle) * k, Color32::from_rgb(255, 205, 90).gamma_multiply(show * born * (0.35 + 0.65 * twinkle)));
            }
        }
        Action::Balloon => {
            let show = (t / 0.5).min((end - t) / 0.9).clamp(0.0, 1.0);
            let [x, y] = balloon(t);
            let to = at.top + vec2(54.0 + x * 52.0, 30.0 + y * 62.0) * k;
            let string: Vec<Pos2> = (0..=10).map(|n| {
                let l = n as f32 / 10.0;
                to + vec2(3.0 * (t * 2.2 + l * 5.0).sin() * l, 17.0 + 34.0 * l) * k
            }).collect();
            p.add(Shape::line(string, Stroke::new(1.1 * k.max(0.8), Color32::from_gray(140).gamma_multiply(show))));
            let body = (0..28).map(|n| (n as f32 / 28.0 * TAU).sin_cos()).map(|(s, c)| {
                // Rounder on top, narrower at the knot.
                to + vec2(s * (12.5 - 2.4 * (-c).max(0.0)), -c * if c > 0.0 { 14.0 } else { 16.5 }) * k
            });
            p.add(Shape::convex_polygon(body.collect(), PINK.gamma_multiply(show), Stroke::NONE));
            p.add(Shape::convex_polygon(vec![to + vec2(0.0, 15.5) * k, to + vec2(3.0, 20.0) * k, to + vec2(-3.0, 20.0) * k], PINK.gamma_multiply(show), Stroke::NONE));
            p.circle_filled(to + vec2(-4.5, -6.0) * k, 2.6 * k, Color32::from_white_alpha(190).gamma_multiply(show));
        }
        Action::Snow => {
            for i in 0..40 {
                let Some(l) = life(t, i, 0.15, 2.3 + 0.8 * chance(i), end - 2.6) else { continue };
                let sway = 7.0 * (l * 5.0 + i as f32).sin();
                let to = pos2(
                    at.top.x + (beside(chance(i + 9) - 0.5) + sway) * k,
                    at.top.y - 18.0 * k + l * (at.feet.y - at.top.y + 14.0 * k),
                );
                // Six thin arms, in a light blue that can be seen on a white page too.
                let (r, turn) = ((2.6 + 2.6 * chance(i + 21)) * k, l * 2.0 + i as f32);
                for arm in 0..3 {
                    let way = Vec2::angled(turn + arm as f32 * PI / 3.0) * r;
                    p.line_segment([to - way, to + way], Stroke::new(1.3 * k, Color32::from_rgb(165, 205, 245).gamma_multiply(fade(l))));
                }
            }
        }
        Action::Party => {
            for i in 0..54 {
                let Some(l) = life(t - 0.2, i, 0.045, 1.9 + chance(i), end) else { continue };
                let (from, way) = (chance(i + 7) - 0.5, chance(i + 77) - 0.5);
                let to = pos2(
                    at.top.x + (beside(from) + 12.0 * way * l + 4.0 * (l * 11.0 + i as f32).sin()) * k,
                    at.top.y - 20.0 * k + l * l.sqrt() * (at.feet.y - at.top.y + 10.0 * k),
                );
                let (turn, thin) = (l * 9.0 + i as f32, (l * 13.0 + i as f32).cos());
                let (a, b) = (Vec2::angled(turn) * 3.6 * k, Vec2::angled(turn + PI / 2.0) * 2.4 * thin * k);
                let color = PARTY[i % PARTY.len()].gamma_multiply(fade(l));
                p.add(Shape::convex_polygon(vec![to + a + b, to + a - b, to - a - b, to - a + b], color, Stroke::NONE));
            }
        }
        Action::Sneeze => {
            let l = (t - sneeze::BURST) / 0.75;
            if (0.0..1.0).contains(&l) {
                for i in 0..11 {
                    let way = Vec2::angled(0.35 + (chance(i) - 0.5) * 1.5);
                    let to = at.mouth + (way * (10.0 + 52.0 * l.sqrt() * (0.5 + chance(i + 5))) + vec2(0.0, 8.0 * l)) * k;
                    let color = Color32::from_rgb(205, 225, 240).gamma_multiply(0.85 * (1.0 - l));
                    p.circle_filled(to, (2.0 + 5.0 * l * chance(i + 30)) * k, color);
                }
            }
        }
        Action::Coffee => {
            // Steam, as soft threads that fade out above the mug.
            let show = (t / 0.8).min((end - t) / 0.8).clamp(0.0, 1.0);
            let sips = coffee::SIPS.iter().any(|(from, to)| (*from..*to).contains(&t));
            if !sips {
                for i in 0..3 {
                    let x = (i as f32 - 1.0) * 8.0;
                    for n in 0..14 {
                        let l = n as f32 / 14.0;
                        let at = at.feet + vec2(x + 3.4 * (l * 6.0 - t * 2.4 + i as f32 * 1.9).sin() * (0.3 + l), -121.0 - 30.0 * l) * k;
                        let gone = (l / 0.2).min((1.0 - l) / 0.6).clamp(0.0, 1.0);
                        p.circle_filled(at, (1.5 + 2.2 * l) * k, Color32::from_rgb(235, 232, 230).gamma_multiply(0.34 * gone * show));
                    }
                }
            }
        }
        Action::Tickle => {
            for i in 0..6 {
                let Some(l) = life(t - 0.15, i, 0.36, 1.1, end) else { continue };
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let to = at.top + vec2(side * (70.0 + 14.0 * l), 62.0 - 34.0 * l - 8.0 * chance(i)) * k;
                let font = FontId::new((12.0 + 3.0 * l) * k, bold());
                p.text(to + Vec2::splat(1.0), Align2::CENTER_CENTER, "hehe", font.clone(), Color32::from_black_alpha(110).gamma_multiply(fade(l)));
                p.text(to, Align2::CENTER_CENTER, "hehe", font, PINK.gamma_multiply(fade(l)));
            }
        }
        Action::Workout => {
            for i in 0..9 {
                let Some(l) = life(t - 1.3, i, 0.5, 0.8, end - 2.2) else { continue };
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let to = at.top + vec2(side * (30.0 + 24.0 * l), 34.0 - 16.0 * l + 34.0 * l * l) * k;
                let color = Color32::from_rgb(120, 190, 245).gamma_multiply(fade(l));
                p.circle_filled(to, 3.0 * k, color);
                p.add(Shape::convex_polygon(vec![to + vec2(-2.7, -1.0) * k, to + vec2(0.0, -7.0) * k, to + vec2(2.7, -1.0) * k], color, Stroke::NONE));
            }
        }
        _ => {}
    }
}

fn heart(p: &Painter, at: Pos2, r: f32, color: Color32) {
    let outline: Vec<Pos2> = (0..32)
        .map(|n| n as f32 / 32.0 * TAU)
        .map(|a| {
            let y = 13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos();
            at + vec2(a.sin().powi(3), -y / 16.0) * r
        })
        .collect();
    // A fan from the middle, because a heart is not convex.
    let mut fan = Mesh::default();
    fan.colored_vertex(at, color);
    for (n, point) in outline.iter().enumerate() {
        fan.colored_vertex(*point, color);
        fan.add_triangle(0, n as u32 + 1, (n as u32 + 1) % 32 + 1);
    }
    p.add(Shape::mesh(fan));
    p.add(Shape::closed_line(outline, Stroke::new(0.8, color)));
}

fn star(p: &Painter, at: Pos2, r: f32, color: Color32) {
    // Four points, as two thin diamonds across each other.
    for (wide, high) in [(0.26, 1.0), (1.0, 0.26)] {
        let points = [vec2(0.0, -high), vec2(wide, 0.0), vec2(0.0, high), vec2(-wide, 0.0)];
        p.add(Shape::convex_polygon(points.map(|v| at + v * r).to_vec(), color, Stroke::NONE));
    }
}
