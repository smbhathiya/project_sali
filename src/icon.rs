// Sali's black and white portrait, painted pixel by pixel. Shared by the app (tray and window
// icon) and by build.rs (the .exe icon), so there are no image files to keep in sync.
//
// Drawing units: x = 0 is the middle of the face and y grows downwards from the hair (0.12).
// Shades run from 0 to 255.

const SKIN: f32 = 226.0;
const SKIN_SHADE: f32 = 142.0;
const HAIR: f32 = 16.0;
const INK: f32 = 14.0;
const WHITE: f32 = 250.0;

/// Head and shoulders for icons.
pub fn portrait(size: u32) -> Vec<u8> {
    render([size, size], size as f32 / 0.78, 0.085)
}

fn render([w, h]: [u32; 2], unit: f32, top: f32) -> Vec<u8> {
    const SUB: u32 = 4;
    let mut shade = vec![0.0f32; (w * h) as usize];
    let mut cover = shade.clone();
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut hits) = (0.0, 0.0);
            for s in 0..SUB * SUB {
                let px = x as f32 + ((s % SUB) as f32 + 0.5) / SUB as f32;
                let py = y as f32 + ((s / SUB) as f32 + 0.5) / SUB as f32;
                let at = ((px - w as f32 / 2.0) / unit, top + py / unit);
                if let Some(c) = head(at.0, at.1) {
                    sum += c.clamp(0.0, 255.0);
                    hits += 1.0;
                }
            }
            let i = (y * w + x) as usize;
            shade[i] = sum / f32::max(hits, 1.0);
            cover[i] = hits / (SUB * SUB) as f32;
        }
    }
    // A thin white edge keeps the dark hair visible on a dark desktop.
    let edge = (unit * 0.014).max(1.0);
    let reach = edge.ceil() as i32 + 1;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let mut near = 0.0f32;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                        let fade = (edge + 0.5 - (dx as f32).hypot(dy as f32)).clamp(0.0, 1.0);
                        near = near.max(cover[(ny * w as i32 + nx) as usize] * fade);
                    }
                }
            }
            let i = (y * w as i32 + x) as usize;
            let c = shade[i] * cover[i] + 255.0 * (1.0 - cover[i]);
            out.extend([
                c as u8,
                c as u8,
                c as u8,
                (near.max(cover[i]) * 255.0) as u8,
            ]);
        }
    }
    out
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// 0 at `from`, 1 at `to`, with soft ends.
fn soft(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from an ellipse's centre, where 1 is its edge.
fn oval(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    ((x - cx) / rx).hypot((y - cy) / ry)
}

/// The shade at one point, or `None` outside the head.
fn head(x: f32, y: f32) -> Option<f32> {
    let mut c = None;
    let side = x.abs();

    // Hair behind the head, falling to the shoulders.
    let strands = ((x * 95.0 + (y * 9.0).sin() * 1.6).sin() * 0.5 + 0.5) * 24.0;
    let crown = oval(x, y, 0.0, 0.385, 0.222, 0.265) < 1.0;
    let width = 0.218 + 0.01 * (y * 24.0).sin() - 0.05 * soft(0.68, 0.84, y);
    if crown || (side < width && (0.38..0.85).contains(&y)) {
        c = Some(HAIR + strands);
    }
    if side < 0.062 + 0.05 * soft(0.74, 0.86, y) && (0.55..0.88).contains(&y) {
        c = Some(mix(SKIN_SHADE - 20.0, SKIN, soft(0.66, 0.8, y) * 0.9 - x));
    }

    // Face: an oval that narrows towards the chin.
    let face = oval(x, y, 0.0, 0.43, 0.166 - 0.045 * soft(0.42, 0.68, y), 0.228);
    if face < 1.0 {
        let dark = 0.24 * soft(0.55, 1.0, face) + x * 0.6 + (y - 0.45) * 0.25;
        let forehead = 1.0 - soft(0.0, 0.9, oval(x, y, -0.03, 0.35, 0.11, 0.08));
        let skin = mix(mix(SKIN, SKIN_SHADE, dark), 246.0, 0.5 * forehead);
        c = Some(features(skin, x, y));
    }

    // Hair in front, parted to one side.
    let part = x + 0.06;
    let hairline = 0.268 + part * part * if part < 0.0 { 15.0 } else { 4.6 };
    if crown && y < hairline {
        let shine = 1.0 - soft(0.0, 1.0, oval(x, y, -0.07, 0.2, 0.15, 0.05));
        c = Some(HAIR + strands + 92.0 * shine);
    } else if crown && face < 1.0 && y < hairline + 0.022 {
        c = c.map(|c| mix(c, SKIN_SHADE, 0.6 * (1.0 - (y - hairline) / 0.022)));
    }
    c
}

fn features(mut c: f32, x: f32, y: f32) -> f32 {
    for side in [-1.0, 1.0] {
        // `out` runs from the inner corner (-1) to the outer corner (1) of the eye.
        let (ex, ey) = (side * 0.074, 0.437);
        let out = (x - ex) * side / 0.043;
        let brow = ey - 0.06 - 0.011 * (1.0 - out * out);
        if out.abs() < 1.15 && (y - brow).abs() < 0.0085 - 0.003 * out.max(0.0) {
            c = mix(c, INK, 0.9);
        }
        if out.abs() > 1.12 {
            continue;
        }
        let bend = (1.0 - out * out).max(0.0);
        let (upper, lower) = (ey - 0.028 * bend, ey + 0.017 * bend);
        if y > upper && y < lower {
            let iris = (x - ex).hypot(y - ey + 0.003);
            c = match iris {
                i if i < 0.01 => 6.0,
                i if i < 0.02 => mix(44.0, 110.0, (y - ey) / 0.02 + 0.35),
                _ => mix(WHITE, 190.0, (upper + 0.014 - y) / 0.014),
            };
            if (x - ex + 0.006).hypot(y - ey + 0.01) < 0.006 {
                c = 255.0;
            }
        }
        if (y - upper).abs() < 0.0065 {
            c = INK;
        } else if (y - lower).abs() < 0.002 {
            c = mix(c, INK, 0.35);
        }
    }

    // Nose: a soft shadow down one side, and the tip.
    let bridge = (1.0 - ((x - 0.017) / 0.012).abs()).max(0.0);
    c = mix(
        c,
        SKIN_SHADE,
        0.6 * bridge * soft(0.43, 0.5, y) * (1.0 - soft(0.5, 0.525, y)),
    );
    for side in [-1.0, 1.0] {
        let nostril = oval(x, y, side * 0.014, 0.525, 0.011, 0.006);
        c = mix(c, 90.0, 0.75 * (1.0 - soft(0.5, 1.0, nostril)));
    }

    let (curve, across) = (0.024, x / 0.058);
    if across.abs() < 1.0 {
        let bend = 1.0 - across * across;
        let line = 0.572 - curve * 0.5 + curve * bend;
        let (above, below) = (0.0105 * bend.sqrt(), 0.0165 * bend.sqrt());
        if y > line - above && y < line + below {
            c = mix(92.0, 150.0, (y - line) / 0.016);
        }
        if (y - line).abs() < 0.0035 {
            c = 24.0;
        }
    }
    c
}
