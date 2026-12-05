use phitpup_core::icon::{self, Tone};

use super::theme::{R, Rgb};

pub(super) fn unpack(p: u32) -> Rgb {
    [
        ((p >> 16) & 0xFF) as f32 / 255.0,
        ((p >> 8) & 0xFF) as f32 / 255.0,
        (p & 0xFF) as f32 / 255.0,
    ]
}

pub(super) fn pack(c: Rgb) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(c[0]) << 16 | b(c[1]) << 8 | b(c[2])
}

pub(super) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Signed distance from (x, y) to rounded box `r` (negative inside).
fn distance(r: &R, x: f32, y: f32, rad: f32) -> f32 {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
    let qx = (x - (r.x + r.w / 2.0)).abs() - (r.w / 2.0 - rad);
    let qy = (y - (r.y + r.h / 2.0)).abs() - (r.h / 2.0 - rad);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - rad
}

fn coverage(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// Paints a rounded box (or, with `band`, a line that wide inside its edge)
/// in device pixels.
pub(super) fn paint_box(px: &mut [u32], w: i32, h: i32, r: R, rad: f32, c: Rgb, band: Option<f32>) {
    let x0 = (r.x.floor() as i32 - 1).max(0);
    let y0 = (r.y.floor() as i32 - 1).max(0);
    let x1 = ((r.x + r.w).ceil() as i32 + 1).min(w);
    let y1 = ((r.y + r.h).ceil() as i32 + 1).min(h);
    for y in y0..y1 {
        for x in x0..x1 {
            let d = distance(&r, x as f32 + 0.5, y as f32 + 0.5, rad);
            let cov = match band {
                None => coverage(d),
                Some(bw) => coverage(d) - coverage(d + bw),
            };
            if cov > 0.0 {
                let i = (y * w + x) as usize;
                px[i] = pack(mix(unpack(px[i]), c, cov));
            }
        }
    }
}

/// Paints a round-ended line through `pts`, in device pixels.
pub(super) fn paint_pen(px: &mut [u32], w: i32, h: i32, pts: &[(f32, f32)], width: f32, c: Rgb) {
    let half = width / 2.0;
    for seg in pts.windows(2) {
        let ((ax, ay), (bx, by)) = (seg[0], seg[1]);
        let x0 = ((ax.min(bx) - half - 1.0).floor() as i32).max(0);
        let x1 = ((ax.max(bx) + half + 1.0).ceil() as i32).min(w);
        let y0 = ((ay.min(by) - half - 1.0).floor() as i32).max(0);
        let y1 = ((ay.max(by) + half + 1.0).ceil() as i32).min(h);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px_, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let t = (((px_ - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
                let (qx, qy) = (ax + t * dx - px_, ay + t * dy - py);
                let cov = coverage((qx * qx + qy * qy).sqrt() - half);
                if cov > 0.0 {
                    let i = (y * w + x) as usize;
                    // Overlapping segments must not darken the joints: keep
                    // the strongest coverage so far by mixing towards it only.
                    let old = unpack(px[i]);
                    let target = mix(old, c, cov);
                    let closer = |o: f32, t: f32, c: f32| (c - t).abs() < (c - o).abs();
                    if closer(old[0], target[0], c[0]) || closer(old[1], target[1], c[1]) {
                        px[i] = pack(target);
                    }
                }
            }
        }
    }
}

pub(super) fn paint_logo(px: &mut [u32], w: i32, h: i32, r: R, tone: Tone) {
    let size = r.w.round().max(8.0) as u32;
    let rgba = icon::render(size, tone);
    let (ox, oy) = (r.x.round() as i32, r.y.round() as i32);
    for j in 0..size as i32 {
        for i in 0..size as i32 {
            let (x, y) = (ox + i, oy + j);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            let s = &rgba[((j * size as i32 + i) * 4) as usize..][..4];
            let a = s[3] as f32 / 255.0;
            if a > 0.0 {
                let c = [
                    s[0] as f32 / 255.0,
                    s[1] as f32 / 255.0,
                    s[2] as f32 / 255.0,
                ];
                let k = (y * w + x) as usize;
                px[k] = pack(mix(unpack(px[k]), c, a));
            }
        }
    }
}
