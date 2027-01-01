// Sali's face as raw RGBA pixels. Shared by the app (tray and window icon) and by build.rs
// (the .exe icon), so there are no image files to keep in sync.

/// Draw the face at `size` x `size` pixels, straight (not premultiplied) alpha.
pub fn face_rgba(size: u32) -> Vec<u8> {
    const SUB: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0.0f32; 4];
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let u = (x as f32 + (sx as f32 + 0.5) / SUB as f32) / size as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / SUB as f32) / size as f32;
                    if let Some(c) = face_color(u, v) {
                        for i in 0..3 {
                            sum[i] += c[i];
                        }
                        sum[3] += 1.0;
                    }
                }
            }
            let hits = sum[3].max(1.0);
            out.extend([
                (sum[0] / hits) as u8,
                (sum[1] / hits) as u8,
                (sum[2] / hits) as u8,
                (sum[3] / (SUB * SUB) as f32 * 255.0) as u8,
            ]);
        }
    }
    out
}

/// Colour at a point in the unit square, or `None` outside the head.
fn face_color(u: f32, v: f32) -> Option<[f32; 3]> {
    let (dx, dy) = (u - 0.5, v - 0.5);
    if dx.hypot(dy) > 0.48 {
        return None;
    }
    let eye = |cx: f32| ((u - cx) / 0.062).hypot((v - 0.47) / 0.1) < 1.0;
    let smile = {
        let d = (u - 0.5).hypot(v - 0.56);
        (0.115..0.16).contains(&d) && v > 0.61
    };
    if eye(0.34) || eye(0.66) || smile {
        Some([16.0, 38.0, 36.0])
    } else {
        Some([95.0 - v * 20.0, 222.0 - v * 40.0, 190.0 - v * 30.0])
    }
}
