use tao::window::Icon;

const TOP: [f32; 3] = [127., 227., 255.];
const BOTTOM: [f32; 3] = [34., 163., 222.];
const PLAY: [(f32, f32); 3] = [(0.385, 0.275), (0.385, 0.725), (0.745, 0.5)];

fn rounded(x: f32, y: f32) -> bool {
    const RADIUS: f32 = 0.22;
    let dx = (x - 0.5).abs();
    let dy = (y - 0.5).abs();
    if dx > 0.5 || dy > 0.5 {
        return false;
    }
    if dx <= 0.5 - RADIUS || dy <= 0.5 - RADIUS {
        return true;
    }
    let cx = dx - (0.5 - RADIUS);
    let cy = dy - (0.5 - RADIUS);
    cx * cx + cy * cy <= RADIUS * RADIUS
}

fn play(x: f32, y: f32) -> bool {
    let [(ax, ay), (bx, by), (cx, cy)] = PLAY;
    let side = |px: f32, py: f32, qx: f32, qy: f32| (qx - px) * (y - py) - (qy - py) * (x - px);
    let (a, b, c) = (side(ax, ay, bx, by), side(bx, by, cx, cy), side(cx, cy, ax, ay));
    (a >= 0. && b >= 0. && c >= 0.) || (a <= 0. && b <= 0. && c <= 0.)
}

fn sample(x: f32, y: f32) -> [u8; 4] {
    if !rounded(x, y) {
        return [0, 0, 0, 0];
    }
    if play(x, y) {
        return [255, 255, 255, 255];
    }
    let mix = |i: usize| (TOP[i] + (BOTTOM[i] - TOP[i]) * y) as u8;
    [mix(0), mix(1), mix(2), 255]
}

/// Renders the app mark at the requested size with 4x4 supersampling.
pub fn rgba(size: u32) -> Vec<u8> {
    const STEPS: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0u32; 3];
            let mut covered = 0u32;
            for sy in 0..STEPS {
                for sx in 0..STEPS {
                    let px = (x as f32 + (sx as f32 + 0.5) / STEPS as f32) / size as f32;
                    let py = (y as f32 + (sy as f32 + 0.5) / STEPS as f32) / size as f32;
                    let color = sample(px, py);
                    if color[3] > 0 {
                        for (total, value) in sum.iter_mut().zip(&color[..3]) {
                            *total += u32::from(*value);
                        }
                        covered += 1;
                    }
                }
            }
            let [r, g, b] = if covered > 0 {
                sum.map(|v| (v / covered) as u8)
            } else {
                [0, 0, 0]
            };
            let alpha = (covered * 255 / (STEPS * STEPS)) as u8;
            out.extend([r, g, b, alpha]);
        }
    }
    out
}

pub fn window_icon() -> Option<Icon> {
    Icon::from_rgba(rgba(128), 128, 128).ok()
}
