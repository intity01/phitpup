//! Laying out and drawing the menu into pixels, at any DPI, with no window:
//! the popup paints these pixels and `cargo xtask dpi-shots` saves them.
//!
//! A name plate on top (icon, name, and whether PhitPup is on and in which
//! mode), then one line per choice. The chosen mode is written in pen red
//! and underlined by hand; each mode's key follows it as keycaps after
//! "Press", so it reads as how the mode works, not as a menu shortcut.

use phitpup_core::icon::Tone;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DT_CENTER, DeleteDC, DeleteObject, SelectObject,
};

use super::{Entry, Kind, Menu};
use crate::blend::{Rgb, hex};
use crate::i18n::t;
use crate::window::render::{Builder, LINE, Shape, canvas, pen_tick, rasterize};
use crate::window::theme::{DARK, F, Fonts, LIGHT, R};

/// The menu's colours.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    pub(crate) bg: Rgb,
    pub(crate) text: Rgb,
    pub(crate) sub: Rgb,
    pub(crate) line: Rgb,
    pub(crate) accent: Rgb,
    pub(crate) key: Rgb,
    pub(crate) key_border: Rgb,
    /// The selected row and its text.
    pub(crate) hover: Rgb,
    pub(crate) hover_text: Rgb,
    /// The name plate's paper.
    pub(crate) head: Rgb,
    pub(crate) dark: bool,
    /// High contrast: the theme's colours only, nothing in pen red.
    pub(crate) contrast: bool,
}

impl Look {
    /// Cream paper, as the settings window.
    pub(crate) const LIGHT: Look = Look {
        bg: hex(0xFBF7F0),
        text: hex(0x221F1C),
        sub: hex(0x6A625A),
        line: hex(0xE6DED2),
        accent: hex(0xD93A12),
        key: hex(0xFFFDF8),
        key_border: hex(0xCFC6BA),
        hover: hex(0xF1E6D8),
        hover_text: hex(0x221F1C),
        head: hex(0xF3ECE1),
        dark: false,
        contrast: false,
    };

    /// Dark paper, a step lighter than the dark taskbar it opens over.
    pub(crate) const DARK: Look = Look {
        bg: hex(0x2A2622),
        text: hex(0xF3EEE7),
        sub: hex(0xB3AAA0),
        line: hex(0x433C36),
        accent: hex(0xFF7A52),
        key: hex(0x35302B),
        key_border: hex(0x524A43),
        hover: hex(0x3C352F),
        hover_text: hex(0xF3EEE7),
        head: hex(0x231F1C),
        dark: true,
        contrast: false,
    };

    /// From the high-contrast theme's colours (COLORREF, 0x00BBGGRR): the
    /// menu's paper and text, the selection and its text, and grey text.
    pub(crate) fn contrast(
        menu: u32,
        text: u32,
        highlight: u32,
        on_highlight: u32,
        grey: u32,
    ) -> Look {
        let c = |v: u32| {
            [
                (v & 0xFF) as f32 / 255.0,
                ((v >> 8) & 0xFF) as f32 / 255.0,
                ((v >> 16) & 0xFF) as f32 / 255.0,
            ]
        };
        let (bg, text) = (c(menu), c(text));
        Look {
            bg,
            text,
            sub: text,
            line: c(grey),
            accent: text,
            key: bg,
            key_border: text,
            hover: c(highlight),
            hover_text: c(on_highlight),
            head: bg,
            dark: bg.iter().sum::<f32>() < 1.5,
            contrast: true,
        }
    }
}

/// The drawn menu.
pub(crate) struct Picture {
    pub(crate) w: i32,
    pub(crate) h: i32,
    /// Top-down 0x00RRGGBB pixels.
    pub(crate) px: Vec<u32>,
    /// Each choosable row in pixels, with its entry's index.
    pub(crate) rows: Vec<(RECT, usize)>,
}

// Layout at 96 DPI.
const PAD_Y: f32 = 5.0;
const ROW: f32 = 32.0;
const LINE_H: f32 = 9.0;
const X: f32 = 14.0;
const MIN_W: f32 = 220.0;
const BOX: f32 = 15.0;
const KEY_H: f32 = 22.0;
const PLATE: f32 = 50.0;
/// Between a mode's name and "Press".
const KEY_GAP: f32 = 12.0;

fn split_keys(key: &str) -> Vec<&str> {
    key.split('+')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect()
}

fn cap_w(b: &Builder, cap: &str) -> f32 {
    (b.width(F::Key, cap) + 14.0).max(24.0)
}

fn keys_w(b: &Builder, key: &str) -> f32 {
    let caps = split_keys(key);
    caps.iter().map(|c| cap_w(b, c)).sum::<f32>() + 4.0 * (caps.len().max(1) - 1) as f32
}

/// Draws `menu` at `dpi` with the row of entry `selected` highlighted.
pub(crate) fn render(menu: &Menu, dpi: u32, look: &Look, selected: Option<usize>) -> Picture {
    let s = dpi as f32 / 96.0;
    let fonts = Fonts::new(dpi);
    // SAFETY: a memory DC for measuring, deleted below before the fonts.
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    let mut b = Builder {
        pal: if look.dark { &DARK } else { &LIGHT },
        mouse: None,
        dc,
        fonts: &fonts,
        scale: s,
        shapes: Vec::new(),
        texts: Vec::new(),
        hits: Vec::new(),
        input: None,
        bottom: 0.0,
    };
    let press = t("Press");
    let status = status(menu);

    // As wide as the widest row or the plate's state.
    let mut w = MIN_W.max(48.0 + b.width(F::Caption, &status) + X);
    for e in &menu.entries {
        if let Entry::Item(it) = e {
            let lw = b.width(font(it.strong), &it.label);
            let need = match (it.kind, &it.key) {
                (Kind::Check(_), _) => X + lw + 16.0 + BOX + X,
                (_, Some(k)) => {
                    X + lw + KEY_GAP + b.width(F::Caption, press) + 6.0 + keys_w(&b, k) + X
                }
                _ => X + lw + X,
            };
            w = w.max(need.ceil());
        }
    }

    plate(&mut b, menu, look, w, &status);
    let mut y = PLATE + 4.0;
    let mut rows = Vec::new();
    for (i, e) in menu.entries.iter().enumerate() {
        let Entry::Item(it) = e else {
            b.fill(
                R::new(X - 2.0, y + 4.0, w - 2.0 * X + 4.0, 1.0),
                0.0,
                look.line,
            );
            y += LINE_H;
            continue;
        };
        let row = R::new(4.0, y + 1.0, w - 8.0, ROW - 2.0);
        let on = selected == Some(i);
        if on {
            b.fill(row, 4.0, look.hover);
        }
        // In high contrast the selected row's text, ticks and keys all take
        // the selection's text colour.
        let ink = if on { look.hover_text } else { look.text };
        let sub = if on && look.contrast { ink } else { look.sub };
        let pen = if on && look.contrast {
            ink
        } else {
            look.accent
        };
        let f = font(it.strong);
        let cy = y + ROW / 2.0;
        let lw = b.width(f, &it.label);
        let chosen = it.kind == Kind::Radio(true);
        let c = if chosen && !look.contrast { pen } else { ink };
        b.text(R::new(X, y, w, ROW), &it.label, f, c, LINE);
        if chosen {
            b.pen(underline(X - 2.0, lw + 4.0, cy + 11.0), 1.8, pen);
        }
        if let Some(k) = &it.key {
            let x = X + lw + KEY_GAP;
            let pw = b.width(F::Caption, press);
            b.text(R::new(x, y, pw + 4.0, ROW), press, F::Caption, sub, LINE);
            // A high-contrast selected row draws its keys in outline only,
            // so they stay on the selection colour.
            let (fill, edge) = if on && look.contrast {
                (look.hover, ink)
            } else {
                (look.key, look.key_border)
            };
            caps(&mut b, (fill, edge, sub), x + pw + 6.0, cy, k);
        }
        if let Kind::Check(v) = it.kind {
            let r = R::new(w - X - BOX, cy - BOX / 2.0, BOX, BOX);
            b.stroke(r, 2.5, ink);
            b.stroke(r.inset(0.5), 2.0, ink);
            if v {
                b.pen(pen_tick(r.x + 1.5, r.y + 0.5, r.w), 2.2, pen);
            }
        }
        rows.push((row.scaled(s), i));
        y += ROW;
    }
    let h = y + PAD_Y;
    let (pw, ph) = ((w * s).round() as i32, (h * s).round() as i32);
    // SAFETY: the measuring DC is done with; the canvas is made, read and
    // freed here, its previous bitmap selected back first.
    unsafe {
        DeleteDC(dc);
        let (mem, bmp, old, px) = canvas(std::ptr::null_mut(), pw, ph);
        b.dc = mem;
        rasterize(&b, look.bg, mem, px, pw, ph);
        let px = px.to_vec();
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        Picture {
            w: pw,
            h: ph,
            px,
            rows,
        }
    }
}

fn font(strong: bool) -> F {
    if strong { F::Strong } else { F::Body }
}

/// A hand-drawn line `len` long from (x, y), rising a little as it goes.
fn underline(x: f32, len: f32, y: f32) -> Vec<(f32, f32)> {
    (0..=12)
        .map(|k| {
            let t = k as f32 / 12.0;
            (x + len * t, y + 1.2 * (t * 9.0).sin() - 1.5 * t)
        })
        .collect()
}

/// Keycaps for `key` ("Shift+Backspace" is two) from `x`, centred on `cy`.
/// `colours` are the fill, the edge and the text.
fn caps(b: &mut Builder, colours: (Rgb, Rgb, Rgb), mut x: f32, cy: f32, key: &str) {
    let (fill, edge, ink) = colours;
    for cap in split_keys(key) {
        let w = cap_w(b, cap);
        let r = R::new(x, cy - KEY_H / 2.0, w, KEY_H);
        b.fill(r, 4.0, fill);
        b.stroke(r, 4.0, edge);
        b.text(r, cap, F::Key, ink, LINE | DT_CENTER);
        x += w + 4.0;
    }
}

/// What the plate says under the name: paused, or on and in which mode.
pub(crate) fn status(menu: &Menu) -> String {
    if menu.paused {
        return t("Paused").to_string();
    }
    let mode = menu.entries.iter().find_map(|e| match e {
        Entry::Item(it) if it.kind == Kind::Radio(true) => Some(it.label.as_str()),
        _ => None,
    });
    match mode {
        Some(m) => format!("{} \u{00B7} {m}", t("On")),
        None => t("On").to_string(),
    }
}

/// The name plate: the icon, the name and `status`.
fn plate(b: &mut Builder, menu: &Menu, look: &Look, w: f32, status: &str) {
    b.fill(R::new(0.0, 0.0, w, PLATE), 0.0, look.head);
    b.fill(R::new(0.0, PLATE - 1.0, w, 1.0), 0.0, look.line);
    let tone = if menu.paused {
        Tone::Paused
    } else {
        Tone::Active
    };
    b.shapes.push(Shape::Logo {
        r: R::new(X, 13.0, 24.0, 24.0),
        tone,
    });
    b.text(
        R::new(48.0, 7.0, w, 20.0),
        t("PhitPup"),
        F::Strong,
        look.text,
        LINE,
    );
    let c = if menu.paused || look.contrast {
        look.sub
    } else {
        look.accent
    };
    b.text(
        R::new(48.0, 26.0, w - 48.0, 18.0),
        status,
        F::Caption,
        c,
        LINE,
    );
}
