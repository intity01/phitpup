use windows_sys::Win32::Foundation::{BOOL, HWND};
use windows_sys::Win32::Globalization::{SCRIPT_ITEM, SCRIPT_LOGATTR, ScriptBreak, ScriptItemize};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLEARTYPE_QUALITY, CreateCompatibleDC, CreateFontW, DEFAULT_CHARSET,
    DeleteDC, DeleteObject, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, GetTextFaceW, GetTextMetricsW, HDC,
    HFONT, SelectObject, TEXTMETRICW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

use crate::fonts;
use crate::i18n::thai;

// Layout at 96 DPI.
pub(super) const W: f32 = 860.0;
pub(super) const H: f32 = 640.0;
pub(super) const SIDEBAR: f32 = 240.0;
pub(super) const LEFT: f32 = 264.0;
pub(super) const RIGHT: f32 = W - 32.0;
pub(super) const WIDTH: f32 = RIGHT - LEFT;
/// Longest word the Words page accepts.
pub(super) const MAX_WORD: usize = 40;

pub(super) const BLINK: usize = 1;
/// From WinUser.h; windows-sys keeps it behind the UI_Controls feature.
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;
pub(super) const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

/// Who makes PhitPup, for the About page.
pub(super) const AUTHOR: &str = "Intity01";
pub(super) const TEAM: &str = "sakudone.studio";

// Segoe MDL2 Assets glyphs (on Windows 10 and 11).
pub(super) const G_EDIT: char = '\u{E70F}';
pub(super) const G_LOCK: char = '\u{E72E}';
pub(super) const G_CLOSE: char = '\u{E711}';
pub(super) const G_ADD: char = '\u{E710}';
/// A command prompt: terminals and code editors.
pub(super) const G_CODE: char = '\u{E756}';

pub(super) type Rgb = [f32; 3];

pub(super) const fn hex(v: u32) -> Rgb {
    [
        ((v >> 16) & 0xFF) as f32 / 255.0,
        ((v >> 8) & 0xFF) as f32 / 255.0,
        (v & 0xFF) as f32 / 255.0,
    ]
}

/// Paper and a red pen.
pub(super) struct Palette {
    pub(super) bg: Rgb,
    pub(super) card_hover: Rgb,
    pub(super) border: Rgb,
    pub(super) text: Rgb,
    pub(super) sub: Rgb,
    pub(super) faint: Rgb,
    pub(super) nav: Rgb,
    pub(super) control_hover: Rgb,
    pub(super) control_border: Rgb,
    pub(super) accent: Rgb,
    pub(super) key: Rgb,
    pub(super) key_border: Rgb,
    pub(super) error: Rgb,
    /// The notebook's margin line beside the page list.
    pub(super) margin: Rgb,
}

pub(super) const LIGHT: Palette = Palette {
    bg: hex(0xFBF7F0),
    card_hover: hex(0xF5EFE5),
    border: hex(0xE6DED2),
    text: hex(0x221F1C),
    sub: hex(0x6A625A),
    faint: hex(0x8C847B),
    nav: hex(0xF3ECE1),
    control_hover: hex(0xF5EFE5),
    control_border: hex(0xCFC6BA),
    accent: hex(0xD93A12),
    key: hex(0xFFFDF8),
    key_border: hex(0xCFC6BA),
    error: hex(0xB3261E),
    margin: hex(0xEDC6B8),
};

pub(super) const DARK: Palette = Palette {
    bg: hex(0x1E1B18),
    card_hover: hex(0x2F2A26),
    border: hex(0x3A3530),
    text: hex(0xF3EEE7),
    sub: hex(0xB3AAA0),
    faint: hex(0x8C847B),
    nav: hex(0x2A2622),
    control_hover: hex(0x332E29),
    control_border: hex(0x4A443E),
    accent: hex(0xFF7A52),
    key: hex(0x2A2622),
    key_border: hex(0x4A443E),
    error: hex(0xFF8A80),
    margin: hex(0x4A2A1E),
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct R {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
}

impl R {
    pub(super) const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub(super) fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub(super) fn inset(&self, d: f32) -> R {
        R::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }

    pub(super) fn scaled(&self, s: f32) -> windows_sys::Win32::Foundation::RECT {
        windows_sys::Win32::Foundation::RECT {
            left: (self.x * s).round() as i32,
            top: (self.y * s).round() as i32,
            right: ((self.x + self.w) * s).round() as i32,
            bottom: ((self.y + self.h) * s).round() as i32,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum F {
    Title,
    Body,
    Strong,
    Caption,
    Brand,
    Key,
    /// For Thai and for words the user typed.
    Word,
    SmallGlyph,
    /// The red pen's handwriting.
    Pen,
    PenBig,
}

const SANS: &[&str] = &[fonts::SANS, "Leelawadee UI"];
const MEDIUM: &[&str] = &[fonts::SANS_MEDIUM, "Leelawadee UI"];
const PEN: &[&str] = &[fonts::PEN, "Segoe Print"];
const SERIF: &[&str] = &[fonts::SERIF, "Times New Roman"];
const SERIF_THAI: &[&str] = &[fonts::SERIF_THAI, "Leelawadee UI"];
const ICONS: &[&str] = &["Segoe Fluent Icons", "Segoe MDL2 Assets"];
const FW_MEDIUM: u32 = 500;

/// (size in px at 96 DPI, weight, faces to try in order) for each [`F`].
/// The first faces are bundled ([`fonts`]); the others are fallbacks.
const FONTS: [(i32, u32, &[&str]); 10] = [
    (30, FW_BOLD, SERIF),
    (14, FW_NORMAL, SANS),
    (14, FW_MEDIUM, MEDIUM),
    (12, FW_NORMAL, SANS),
    (26, FW_BOLD, SERIF_THAI),
    (12, FW_MEDIUM, MEDIUM),
    (15, FW_NORMAL, SANS),
    (10, FW_NORMAL, ICONS),
    (16, FW_SEMIBOLD, PEN),
    (22, FW_SEMIBOLD, PEN),
];

pub(super) struct Fonts([HFONT; FONTS.len()]);

impl Fonts {
    pub(super) fn new(dpi: u32) -> Self {
        fonts::load();
        // SAFETY: a memory DC only used to check which face GDI picked.
        let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        let fonts = Fonts(FONTS.map(|(px, weight, faces)| {
            // Thai headings in a Thai serif; the Latin one has no Thai.
            let faces = if faces == SERIF && thai() {
                SERIF_THAI
            } else {
                faces
            };
            let quality = if faces == ICONS {
                ANTIALIASED_QUALITY // no colour fringes on thin icons
            } else {
                CLEARTYPE_QUALITY
            };
            let mut font: HFONT = std::ptr::null_mut();
            for (i, face) in faces.iter().enumerate() {
                if !font.is_null() {
                    // SAFETY: a font we made and did not keep.
                    unsafe { DeleteObject(font) };
                }
                font = create_font(-(px * dpi as i32 / 96), weight, quality, face);
                if i + 1 == faces.len() || picked(dc, font, face) {
                    break;
                }
            }
            font
        }));
        // SAFETY: the DC made above; no font of ours stays selected in it.
        unsafe { DeleteDC(dc) };
        fonts
    }

    pub(super) fn get(&self, f: F) -> HFONT {
        self.0[f as usize]
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for f in self.0 {
            // SAFETY: we created these fonts and they are not selected anywhere.
            unsafe { DeleteObject(f) };
        }
    }
}

/// `s` with line breaks where it must wrap to fit `width` pixels in the
/// DC's font. DrawText only wraps at spaces, and Thai puts none between
/// words, so the break points come from Windows' own word breaking
/// (Uniscribe), which knows Thai.
pub(super) fn wrap(dc: HDC, s: &str, width: i32) -> Vec<u16> {
    let text: Vec<u16> = s.encode_utf16().collect();
    let n = text.len();
    if n == 0 {
        return text;
    }
    // Where a line may start: after a space or a newline, or before a
    // soft break Uniscribe found.
    let mut can_break = vec![false; n + 1];
    // SAFETY: buffers sized for the text; each item is broken within its
    // own range of `text` and `attrs`.
    unsafe {
        let mut items: Vec<SCRIPT_ITEM> = vec![std::mem::zeroed(); n + 1];
        let mut count = 0;
        if ScriptItemize(
            text.as_ptr(),
            n as i32,
            items.len() as i32,
            std::ptr::null(),
            std::ptr::null(),
            items.as_mut_ptr(),
            &mut count,
        ) >= 0
        {
            let mut attrs: Vec<SCRIPT_LOGATTR> = vec![std::mem::zeroed(); n];
            for i in 0..count as usize {
                let (start, end) = (items[i].iCharPos as usize, items[i + 1].iCharPos as usize);
                ScriptBreak(
                    text[start..].as_ptr(),
                    (end - start) as i32,
                    &items[i].a,
                    attrs[start..].as_mut_ptr(),
                );
            }
            for (i, a) in attrs.iter().enumerate() {
                can_break[i] |= a._bitfield & 1 != 0; // fSoftBreak
            }
        }
    }
    for i in 0..n {
        if text[i] == u16::from(b' ') || text[i] == u16::from(b'\n') {
            can_break[i + 1] = true;
        }
    }
    let width_of = |part: &[u16]| {
        let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
        // SAFETY: measuring with the caller's DC and font.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W(
                dc,
                part.as_ptr(),
                part.len() as i32,
                &mut size,
            )
        };
        size.cx
    };
    let mut out = Vec::with_capacity(n + 8);
    let mut line = 0;
    let mut last_break = None;
    for i in 1..=n {
        if text[i - 1] == u16::from(b'\n') {
            out.extend_from_slice(&text[line..i]);
            line = i;
            last_break = None;
            continue;
        }
        let end = text[line..i]
            .iter()
            .rposition(|&c| c != u16::from(b' '))
            .map_or(line, |p| line + p + 1);
        if width_of(&text[line..end]) > width
            && let Some(b) = last_break.filter(|&b| b > line)
        {
            out.extend_from_slice(&text[line..b]);
            while out.last() == Some(&u16::from(b' ')) {
                out.pop();
            }
            out.push(u16::from(b'\n'));
            line = b;
            last_break = None;
        }
        if can_break[i] {
            last_break = Some(i);
        }
    }
    out.extend_from_slice(&text[line..]);
    out
}

fn create_font(height: i32, weight: u32, quality: u8, face: &str) -> HFONT {
    let face = wide(face);
    // SAFETY: plain font creation; the face name is NUL-terminated.
    unsafe {
        CreateFontW(
            height,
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
            quality.into(),
            0,
            face.as_ptr(),
        )
    }
}

/// Whether GDI gave `font` the face asked for, upright. A missing face is
/// silently replaced, and on some systems a missing upright weight by the
/// italic one.
fn picked(dc: HDC, font: HFONT, face: &str) -> bool {
    // SAFETY: the font is selected only for these queries.
    unsafe {
        let old = SelectObject(dc, font);
        let mut name = [0u16; 64];
        let n = GetTextFaceW(dc, name.len() as i32, name.as_mut_ptr());
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        let got = String::from_utf16_lossy(&name[..(n.max(1) - 1) as usize]);
        got.eq_ignore_ascii_case(face) && tm.tmItalic == 0
    }
}

/// Dark or light title bar, coloured like the page.
pub(super) fn theme_frame(hwnd: HWND, dark: bool) {
    let bg = if dark { DARK.bg } else { LIGHT.bg };
    let on: BOOL = dark.into();
    let caption = colorref(bg);
    // SAFETY: both attributes take a 4-byte value; older Windows ignores them.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&on as *const BOOL).cast(),
            4,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            (&caption as *const u32).cast(),
            4,
        );
    }
}

pub(super) fn colorref(c: Rgb) -> u32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16
}

pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
