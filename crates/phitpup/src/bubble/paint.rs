//! Drawing the bubble and the language stamp into premultiplied pixels.

use super::*;

/// A top-down 32-bit DIB section of `w` x `h` pixels.
///
/// SAFETY: `dc` must be a valid DC; the caller owns the bitmap.
pub(crate) unsafe fn dib(dc: HDC, w: i32, h: i32) -> (HBITMAP, *mut u32) {
    // SAFETY: a zeroed BITMAPINFO with the header filled in.
    unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        (bitmap, bits.cast())
    }
}

fn font(face: &str, pt: i32, weight: u32, dpi: u32) -> HFONT {
    let face: Vec<u16> = utf16_units(face).into_iter().chain([0]).collect();
    // SAFETY: plain font creation; the face name is NUL-terminated.
    unsafe {
        CreateFontW(
            // The 100 % height in whole pixels, scaled, so that every
            // scale is the 100 % size times the scale.
            -((pt * 96 / 72) as f32 * dpi as f32 / 96.0).round() as i32,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            CLEARTYPE_QUALITY.into(),
            0,
            face.as_ptr(),
        )
    }
}

#[derive(Clone, Copy)]
struct Box2 {
    l: f32,
    t: f32,
    r: f32,
    b: f32,
}

impl Box2 {
    fn new(l: i32, t: i32, w: i32, h: i32) -> Self {
        Self {
            l: l as f32,
            t: t as f32,
            r: (l + w) as f32,
            b: (t + h) as f32,
        }
    }

    /// Signed distance from (x, y) to this box with corner radius `rad`:
    /// negative inside, positive outside.
    fn distance(&self, x: f32, y: f32, rad: f32) -> f32 {
        let (cx, cy) = ((self.l + self.r) / 2.0, (self.t + self.b) / 2.0);
        let (hx, hy) = ((self.r - self.l) / 2.0, (self.b - self.t) / 2.0);
        let qx = (x - cx).abs() - (hx - rad);
        let qy = (y - cy).abs() - (hy - rad);
        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        outside + qx.max(qy).min(0.0) - rad
    }
}

/// As a GDI COLORREF (0x00BBGGRR).
fn rgb(c: Rgb) -> u32 {
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    to8(c[0]) | to8(c[1]) << 8 | to8(c[2]) << 16
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Coverage of a shape at signed distance `d`, anti-aliased over a pixel.
fn coverage(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

// The last `render` before its text, for the DPI pictures' checks.
#[cfg(test)]
thread_local!(pub(crate) static LAST_PLAIN: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) });

/// Draws the bubble for `look`.
pub(crate) fn render(look: &Look) -> Image {
    let s = look.dpi as f32 / 96.0;
    let px = |v: f32| (v * s).round() as i32;
    let pal = if look.dark { &DARK } else { &LIGHT };
    let word = utf16_units(&look.word);
    let badge = utf16_units(look.badge);
    let hint = utf16_units(&look.hint);
    let keep = utf16_units(look.keep);

    // SAFETY: GDI objects are created, selected, restored and deleted here
    // (the DC's own font is put back before ours are deleted; the text's
    // DIB is made and freed in `dpi::ink_text`).
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        fonts::load();
        let big = font(fonts::PEN, WORD_PT, FW_SEMIBOLD, look.dpi);
        let small = font(fonts::SANS_MEDIUM, SMALL_PT, 500, look.dpi);
        let first = SelectObject(dc, big);
        let measure = |f: HFONT, t: &[u16]| {
            let mut size = SIZE { cx: 0, cy: 0 };
            SelectObject(dc, f);
            GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut size);
            size
        };
        let ws = measure(big, &word);
        let bs = measure(small, &badge);
        let hs = measure(small, &hint);
        let ks = measure(small, &keep);

        let m = px(SHADOW);
        let (pad, gap) = (px(PAD_X), px(GAP));
        let (badge_w, badge_h) = (bs.cx + px(10.0), bs.cy + px(2.0));
        let (key_w, key_h) = (hs.cx + px(12.0), hs.cy + px(4.0));
        let card_h = ws.cy + px(12.0);
        let keep_w = ks.cx + px(12.0);
        let card_w = pad + badge_w + gap + ws.cx + px(12.0) + key_w + px(6.0) + keep_w + pad;
        let (w, h) = (card_w + 2 * m, card_h + 2 * m);
        let mid = m + card_h / 2;

        let card = Box2::new(m, m, card_w, card_h);
        let badge_box = Box2::new(m + pad, mid - badge_h / 2, badge_w, badge_h);
        let word_x = m + pad + badge_w + gap;
        let keep_box = Box2::new(m + card_w - pad - keep_w, mid - key_h / 2, keep_w, key_h);
        let key_box = Box2::new(
            keep_box.l as i32 - px(6.0) - key_w,
            mid - key_h / 2,
            key_w,
            key_h,
        );

        let radius = RADIUS * s;
        let blur = 12.0 * s;
        let drop = 3.0 * s;
        let shadow_box = Box2 {
            t: card.t + drop,
            b: card.b + drop,
            ..card
        };
        let mut out = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);

                let d = card.distance(fx, fy, radius);
                let body = coverage(d);
                let t = (shadow_box.distance(fx, fy, radius) / blur).clamp(0.0, 1.0);
                let shade = pal.shadow * (1.0 - t) * (1.0 - t);
                if body <= 0.0 && shade <= 0.0 {
                    continue;
                }

                let mut c = pal.card;
                let ring = (1.0 - (d + 0.5).abs()).clamp(0.0, 1.0);
                c = mix(c, pal.border.0, ring * pal.border.1);
                let in_badge = coverage(badge_box.distance(fx, fy, badge_h as f32 / 2.0));
                c = mix(c, pal.accent, in_badge);
                let in_key = coverage(key_box.distance(fx, fy, 4.0 * s));
                c = mix(c, pal.key, in_key);
                // The keep button: an outline, so it reads as a button and
                // not as another key to press.
                let dk = keep_box.distance(fx, fy, 4.0 * s);
                let keep_ring = (1.0 - (dk + 0.5).abs()).clamp(0.0, 1.0);
                c = mix(c, pal.hint, keep_ring * 0.6);

                // Card over its shadow, premultiplied.
                let a = body + shade * (1.0 - body);
                let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
                out[i] = to8(c[2] * body)
                    | to8(c[1] * body) << 8
                    | to8(c[0] * body) << 16
                    | to8(a) << 24;
            }
        }
        #[cfg(test)]
        LAST_PLAIN.set(out.clone());
        let at = |b: Box2, bw: i32, bh: i32, t: SIZE| {
            (b.l as i32 + (bw - t.cx) / 2, b.t as i32 + (bh - t.cy) / 2)
        };
        let (bx, by) = at(badge_box, badge_w, badge_h, bs);
        let (hx, hy) = at(key_box, key_w, key_h, hs);
        let (kx, ky) = at(keep_box, keep_w, key_h, ks);
        crate::dpi::ink_text(
            dc,
            &mut out,
            w,
            h,
            &[
                (big, word_x, mid - ws.cy / 2, &word, rgb(pal.text)),
                (small, bx, by, &badge, rgb(pal.on_accent)),
                (small, hx, hy, &hint, rgb(pal.hint)),
                (small, kx, ky, &keep, rgb(pal.hint)),
            ],
        );
        SelectObject(dc, first);
        DeleteObject(big);
        DeleteObject(small);
        DeleteDC(dc);
        Image {
            w,
            h,
            px: out,
            card: RECT {
                left: m,
                top: m,
                right: m + card_w,
                bottom: m + card_h,
            },
            keep: RECT {
                left: keep_box.l as i32,
                top: keep_box.t as i32,
                right: keep_box.r as i32,
                bottom: keep_box.b as i32,
            },
        }
    }
}

/// Draws the language stamp: `text` on a pill of red pen, with a soft
/// shadow. Returns the bitmap's size, its premultiplied pixels and where
/// the pill sits in it.
pub(crate) fn render_stamp(text: &str, dpi: u32, dark: bool) -> (i32, i32, Vec<u32>, RECT) {
    let s = dpi as f32 / 96.0;
    let px = |v: f32| (v * s).round() as i32;
    let pal = if dark { &DARK } else { &LIGHT };
    let label = utf16_units(text);
    // SAFETY: as in `render`: GDI objects are created, selected, restored
    // and deleted here.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        fonts::load();
        // The Medium face at its own weight: asking it for 600 makes GDI
        // draw Thai with the wrong glyphs, here and in later bubbles.
        let f = font(fonts::SANS_MEDIUM, 9, 500, dpi);
        let first = SelectObject(dc, f);
        let mut ts = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, label.as_ptr(), label.len() as i32, &mut ts);
        let m = px(10.0);
        // 25 px tall at 100 % (the text's 19 px line + 6), scaled as a
        // whole so the pill grows in step with the screen; never shorter
        // than the text's line.
        let (pill_w, pill_h) = (ts.cx + px(14.0), px(25.0).max(ts.cy + px(2.0)));
        let (w, h) = (pill_w + 2 * m, pill_h + 2 * m);
        let pill = Box2::new(m, m, pill_w, pill_h);
        let radius = pill_h as f32 / 2.0;
        let (blur, drop) = (8.0 * s, 2.0 * s);
        let shadow_box = Box2 {
            t: pill.t + drop,
            b: pill.b + drop,
            ..pill
        };
        let mut out = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let body = coverage(pill.distance(fx, fy, radius));
                let t = (shadow_box.distance(fx, fy, radius) / blur).clamp(0.0, 1.0);
                let shade = pal.shadow * (1.0 - t) * (1.0 - t);
                if body <= 0.0 && shade <= 0.0 {
                    continue;
                }
                let c = pal.accent;
                let a = body + shade * (1.0 - body);
                let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
                out[i] = to8(c[2] * body)
                    | to8(c[1] * body) << 8
                    | to8(c[0] * body) << 16
                    | to8(a) << 24;
            }
        }
        let (x, y) = (m + (pill_w - ts.cx) / 2, m + (pill_h - ts.cy) / 2);
        crate::dpi::ink_text(dc, &mut out, w, h, &[(f, x, y, &label, rgb(pal.on_accent))]);
        SelectObject(dc, first);
        DeleteObject(f);
        DeleteDC(dc);
        let card = RECT {
            left: m,
            top: m,
            right: m + pill_w,
            bottom: m + pill_h,
        };
        (w, h, out, card)
    }
}
