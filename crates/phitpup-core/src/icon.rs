//! The PhitPup icon, drawn from geometry so every size is sharp.
//!
//! A big white "p" on a coral squircle; upside down the same shape reads as
//! Thai "ป", which is what typing in the wrong layout feels like. The dark
//! bar is the text cursor. Small sizes (tray) use bolder strokes.
//!
//! Coordinates are in a 120 × 120 design grid. Besides drawing, this module
//! writes PNG, ICO and Windows `.res` files with no dependencies, so the
//! build can embed the icon in the exe and `cargo xtask icons` can export it.

mod encode;
mod winres;

pub use encode::{png, png_wh};
pub use winres::{ico, res, version_info};

/// Which colours to draw in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Active,
    Paused,
}

/// Sizes in the exe's icon, as Windows asks for them at 100–300% scaling.
pub const ICO_SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

type Rgb = [f32; 3];

const fn hex(v: u32) -> Rgb {
    [
        ((v >> 16) & 0xFF) as f32 / 255.0,
        ((v >> 8) & 0xFF) as f32 / 255.0,
        (v & 0xFF) as f32 / 255.0,
    ]
}

struct Colors {
    top: Rgb,
    bottom: Rgb,
    mark: Rgb,
    cursor: Rgb,
}

const ACTIVE: Colors = Colors {
    top: hex(0xFF8F5E),
    bottom: hex(0xFF3B1F),
    mark: hex(0xFFFFFF),
    cursor: hex(0x2A0A05),
};

const PAUSED: Colors = Colors {
    top: hex(0xC3C6CC),
    bottom: hex(0x7D828B),
    mark: hex(0xFFFFFF),
    cursor: hex(0x2B2D31),
};

/// Stroke weights; tray sizes need heavier lines to stay readable.
struct Weights {
    stroke: f32,
    ring_r: f32,
    ring_w: f32,
    /// The cursor bar: left, top, right, bottom.
    cursor: [f32; 4],
}

const REGULAR: Weights = Weights {
    stroke: 15.0,
    ring_r: 9.5,
    ring_w: 11.0,
    cursor: [92.0, 84.0, 101.0, 106.0],
};

const BOLD: Weights = Weights {
    stroke: 19.0,
    ring_r: 9.0,
    ring_w: 14.0,
    cursor: [95.0, 86.0, 107.0, 110.0],
};

fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Distance from p to the segment a–b.
fn segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    length(p.0 - a.0 - t * dx, p.1 - a.1 - t * dy)
}

/// Distance from p to a quarter circle around c, in the quadrant given by
/// the signs (sx, sy) (screen coordinates, y down).
fn quarter(p: (f32, f32), c: (f32, f32), r: f32, sx: f32, sy: f32) -> f32 {
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    if dx * sx >= 0.0 && dy * sy >= 0.0 {
        (length(dx, dy) - r).abs()
    } else {
        let a = length(dx - sx * r, dy);
        let b = length(dx, dy - sy * r);
        a.min(b)
    }
}

/// Signed distance to a rounded rectangle (negative inside).
fn rounded(p: (f32, f32), [l, t, r, b]: [f32; 4], rad: f32) -> f32 {
    let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
    let qx = (p.0 - cx).abs() - ((r - l) / 2.0 - rad);
    let qy = (p.1 - cy).abs() - ((b - t) / 2.0 - rad);
    length(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}

/// Signed distance to the squircle filling the grid (approximate near the
/// edge, which is all anti-aliasing needs).
fn squircle(p: (f32, f32)) -> f32 {
    let (x, y) = ((p.0 - 60.0) / 60.0, (p.1 - 60.0) / 60.0);
    (x.abs().powi(5) + y.abs().powi(5)).powf(0.2) * 60.0 - 60.0
}

/// Signed distance to the white "p" (stem, bowl and the ป-style loop).
fn mark(p: (f32, f32), w: &Weights) -> f32 {
    let half = w.stroke / 2.0;
    let path = segment(p, (40.0, 140.0), (40.0, 54.0))
        .min(quarter(p, (62.0, 54.0), 22.0, -1.0, -1.0))
        .min(segment(p, (62.0, 32.0), (64.0, 32.0)))
        .min(quarter(p, (64.0, 54.0), 22.0, 1.0, -1.0))
        .min(segment(p, (86.0, 54.0), (86.0, 62.0)));
    let ring = (length(p.0 - 76.0, p.1 - 68.0) - w.ring_r).abs() - w.ring_w / 2.0;
    (path - half).min(ring)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// The icon as `size` × `size` RGBA pixels (straight alpha, rows top down).
pub fn render(size: u32, tone: Tone) -> Vec<u8> {
    let colors = if tone == Tone::Active {
        &ACTIVE
    } else {
        &PAUSED
    };
    let weights = if size <= 24 { &BOLD } else { &REGULAR };
    // Larger icons get a little room around the tile, like other app icons.
    let inset = if size >= 32 { size as f32 / 32.0 } else { 0.0 };
    let unit = 120.0 / (size as f32 - 2.0 * inset);
    let cover = |d: f32| (0.5 - d / unit).clamp(0.0, 1.0);

    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = (
                (x as f32 + 0.5 - inset) * unit,
                (y as f32 + 0.5 - inset) * unit,
            );
            let tile = cover(squircle(p));
            let mut c = mix(colors.top, colors.bottom, (p.1 / 120.0).clamp(0.0, 1.0));
            c = mix(c, colors.mark, cover(mark(p, weights)));
            let bar = weights.cursor;
            let radius = (bar[2] - bar[0]) / 2.0;
            c = mix(c, colors.cursor, cover(rounded(p, bar, radius)));
            for v in c {
                out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            out.push((tile * 255.0).round() as u8);
        }
    }
    out
}

// ---- ICO and RES ---------------------------------------------------------

/// PNG images of the icon at [`ICO_SIZES`].
pub fn images(tone: Tone) -> Vec<(u32, Vec<u8>)> {
    ICO_SIZES
        .iter()
        .map(|&s| (s, png(&render(s, tone), s)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::encode::{adler32, crc32};
    use super::winres::utf16;
    use super::*;

    #[test]
    fn corners_are_clear_and_middle_is_solid() {
        for size in [16, 32, 256] {
            let px = render(size, Tone::Active);
            let alpha = |x: u32, y: u32| px[((y * size + x) * 4 + 3) as usize];
            assert_eq!(alpha(0, 0), 0, "{size}");
            assert_eq!(alpha(size / 2, size / 2), 255, "{size}");
        }
    }

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn png_compresses_the_icon() {
        let px = render(256, Tone::Active);
        let file = png(&px, 256);
        assert!(file.starts_with(b"\x89PNG"));
        assert!(file.len() < px.len() / 4, "{} bytes", file.len());
    }

    #[test]
    fn res_is_dword_aligned_with_one_group() {
        let imgs: Vec<_> = [16u32, 32]
            .iter()
            .map(|&s| (s, png(&render(s, Tone::Active), s)))
            .collect();
        let r = res(&imgs, None);
        assert_eq!(r.len() % 4, 0);
        assert_eq!(&r[..8], &[0, 0, 0, 0, 32, 0, 0, 0]);
    }

    #[test]
    fn version_info_holds_numbers_and_strings() {
        let v = version_info("0.3.12", &[("ProductName", "PhitPup")]);
        assert_eq!(usize::from(u16::from_le_bytes([v[0], v[1]])), v.len());
        let at = v
            .windows(4)
            .position(|w| w == [0xBD, 0x04, 0xEF, 0xFE])
            .unwrap();
        // File version 0.3.12.0, after the signature and structure version.
        assert_eq!(&v[at + 8..at + 16], &[3, 0, 0, 0, 0, 0, 12, 0]);
        assert!(
            v.windows(utf16("PhitPup").len())
                .any(|w| w == utf16("PhitPup"))
        );
        let r = res(&[], Some(&v));
        assert_eq!(r.len() % 4, 0);
    }
}
