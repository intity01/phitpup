use phitpup_core::config::Config;
use phitpup_core::icon::Tone;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOCLIP, DT_NOPREFIX,
    DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, EndPaint,
    GdiFlush, GetTextExtentPoint32W, HBITMAP, HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, SRCCOPY,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

use super::pages::{build, config};
use super::pixels::{pack, paint_box, paint_logo, paint_pen};
use super::theme::{F, Fonts, LEFT, Palette, R, RIGHT, ROW, Rgb, WIDTH, wrap};
use super::{Hit, Win, with};
use crate::blend::mix;

pub(super) enum Shape {
    Fill {
        r: R,
        rad: f32,
        c: Rgb,
    },
    /// A line `width` layout units wide just inside the edge.
    Stroke {
        r: R,
        rad: f32,
        width: f32,
        c: Rgb,
    },
    Logo {
        r: R,
        tone: Tone,
    },
    /// A pen stroke through `pts`, `width` wide.
    Pen {
        pts: Vec<(f32, f32)>,
        width: f32,
        c: Rgb,
    },
}

/// A loose hand-drawn loop around `r`, as a pen circles a word: a little
/// more than one turn, starting top left, not quite closing on itself.
pub(super) fn pen_loop(r: R) -> Vec<(f32, f32)> {
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let (rx, ry) = (r.w / 2.0 + 14.0, r.h / 2.0 + 5.0);
    let start = -2.3f32;
    let turn = std::f32::consts::TAU + 0.6;
    let n = 64;
    (0..=n)
        .map(|i| {
            let k = i as f32 / n as f32;
            let t = start + turn * k;
            let wobble = 1.0 + 0.035 * (3.0 * t).sin();
            let drift = ry * 0.14 * k; // the second pass runs a little lower
            (
                cx + rx * wobble * t.cos(),
                cy + ry * wobble * t.sin() + drift,
            )
        })
        .collect()
}

/// A tick `size` wide whose long stroke overshoots the top, at (x, y).
pub(super) fn pen_tick(x: f32, y: f32, size: f32) -> Vec<(f32, f32)> {
    vec![
        (x, y + 0.45 * size),
        (x + 0.35 * size, y + 0.85 * size),
        (x + 1.05 * size, y - 0.2 * size),
    ]
}

pub(super) struct Text {
    pub(super) r: R,
    pub(super) s: Vec<u16>,
    pub(super) f: F,
    pub(super) c: Rgb,
    pub(super) flags: u32,
}

pub(super) const LINE: u32 = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;

/// Collects what one paint draws, and where clicks go.
pub(super) struct Builder<'a> {
    pub(super) pal: &'a Palette,
    pub(super) mouse: Option<(f32, f32)>,
    pub(super) dc: HDC,
    pub(super) fonts: &'a Fonts,
    pub(super) scale: f32,
    pub(super) shapes: Vec<Shape>,
    pub(super) texts: Vec<Text>,
    pub(super) hits: Vec<(R, Hit)>,
    pub(super) input: Option<R>,
    /// Where the page's content ends.
    pub(super) bottom: f32,
}

impl Builder<'_> {
    pub(super) fn fill(&mut self, r: R, rad: f32, c: Rgb) {
        self.shapes.push(Shape::Fill { r, rad, c });
    }

    pub(super) fn stroke(&mut self, r: R, rad: f32, c: Rgb) {
        self.shapes.push(Shape::Stroke {
            r,
            rad,
            width: 1.0,
            c,
        });
    }

    pub(super) fn text(&mut self, r: R, s: &str, f: F, c: Rgb, flags: u32) {
        // DrawTextW crashes on an empty text, whose pointer points nowhere.
        if s.is_empty() {
            return;
        }
        self.texts.push(Text {
            r,
            s: s.encode_utf16().collect(),
            f,
            c,
            flags,
        });
    }

    pub(super) fn glyph(&mut self, r: R, g: char, f: F, c: Rgb) {
        self.text(r, &g.to_string(), f, c, LINE | DT_CENTER);
    }

    /// Makes `r` clickable; true if the mouse is over it.
    pub(super) fn hit(&mut self, r: R, h: Hit) -> bool {
        self.hits.push((r, h));
        self.mouse.is_some_and(|m| r.contains(m))
    }

    pub(super) fn width(&self, f: F, s: &str) -> f32 {
        let s: Vec<u16> = s.encode_utf16().collect();
        let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
        // SAFETY: measuring with our own DC and font.
        unsafe {
            SelectObject(self.dc, self.fonts.get(f));
            GetTextExtentPoint32W(self.dc, s.as_ptr(), s.len() as i32, &mut size);
        }
        size.cx as f32 / self.scale
    }

    /// Word-wrapped text from (x, y), `w` wide; returns its height.
    pub(super) fn para(&mut self, x: f32, y: f32, w: f32, s: &str, f: F, c: Rgb) -> f32 {
        let mut rc = R::new(x, y, w, 1000.0).scaled(self.scale);
        // SAFETY: measuring with our own DC and font.
        unsafe { SelectObject(self.dc, self.fonts.get(f)) };
        let text = wrap(self.dc, s, rc.right - rc.left);
        // SAFETY: measuring with our own DC and font.
        unsafe {
            DrawTextW(
                self.dc,
                text.as_ptr(),
                text.len() as i32,
                &mut rc,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            );
        }
        let h = (rc.bottom - rc.top) as f32 / self.scale + 1.0;
        self.texts.push(Text {
            r: R::new(x, y, w, h),
            s: text,
            f,
            c,
            flags: DT_WORDBREAK | DT_NOPREFIX | DT_LEFT | DT_TOP,
        });
        h
    }

    pub(super) fn pen(&mut self, pts: Vec<(f32, f32)>, width: f32, c: Rgb) {
        self.shapes.push(Shape::Pen { pts, width, c });
    }

    /// Circles `r` in pen.
    pub(super) fn circle(&mut self, r: R) {
        let c = self.pal.accent;
        self.pen(pen_loop(r), 1.8, c);
    }

    /// A ruled line under `r`, the paper's version of a card; a soft
    /// highlight while hovered.
    pub(super) fn card(&mut self, r: R, hovered: bool) {
        let p = self.pal;
        if hovered {
            self.fill(r.inset(1.0), 6.0, p.card_hover);
        }
        self.fill(R::new(r.x, r.y + r.h - 1.0, r.w, 1.0), 0.0, p.border);
    }

    /// One setting, [`ROW`] high, with a title and a caption. With `hit`,
    /// all of it is clickable. Returns its vertical centre, for the control
    /// on the right, and whether the mouse is over it.
    pub(super) fn row(
        &mut self,
        y: f32,
        title: &str,
        caption: &str,
        hit: Option<Hit>,
    ) -> (f32, bool) {
        let p = self.pal;
        let r = R::new(LEFT, y, WIDTH, ROW);
        let hovered = hit.is_some_and(|hit| self.hit(r, hit));
        self.card(r, hovered);
        let cy = y + ROW / 2.0;
        let x = LEFT + 8.0;
        let tw = WIDTH - 8.0 - 200.0;
        let ty = if caption.is_empty() { 10.0 } else { 19.0 };
        self.text(R::new(x, cy - ty, tw, 20.0), title, F::Strong, p.text, LINE);
        if !caption.is_empty() {
            let r = R::new(x, cy + 1.0, tw, 18.0);
            self.text(r, caption, F::Caption, p.sub, LINE);
        }
        (cy, hovered)
    }

    /// A setting that is on or off; returns the y below it.
    pub(super) fn switch(&mut self, y: f32, title: &str, caption: &str, hit: Hit, on: bool) -> f32 {
        let (cy, hovered) = self.row(y, title, caption, Some(hit));
        self.toggle(cy, on, hovered);
        y + ROW
    }

    /// The box around the choice that is on: in ink, as the pen is for
    /// corrections and for the page that is open.
    pub(super) fn chosen(&mut self, r: R, rad: f32) {
        let c = self.pal.text;
        self.shapes.push(Shape::Stroke {
            r,
            rad,
            width: 2.0,
            c,
        });
    }

    /// Underlined words that go somewhere; returns where they end.
    pub(super) fn link(&mut self, x: f32, y: f32, label: &str, hit: Hit) -> f32 {
        let p = self.pal;
        let w = self.width(F::Caption, label);
        let hovered = self.hit(R::new(x - 4.0, y, w + 8.0, 24.0), hit);
        let ink = if hovered { p.pen_text } else { p.text };
        self.text(R::new(x, y, w + 2.0, 24.0), label, F::Caption, ink, LINE);
        self.fill(R::new(x, y + 20.0, w, 1.0), 0.0, ink);
        x + w
    }

    /// A line to write on, not a box, with what is written or a `hint`.
    pub(super) fn field(&mut self, r: R, written: &str, hint: &str, focused: bool, caret: bool) {
        let p = self.pal;
        let hovered = self.hit(r, Hit::Input);
        self.input = Some(r);
        if hovered || focused {
            self.fill(r, 4.0, p.card_hover);
        }
        let (h, c) = if focused { (2.0, p.text) } else { (1.0, p.sub) };
        self.fill(R::new(r.x, r.y + r.h - h, r.w, h), h / 2.0, c);
        let tx = r.x + 12.0;
        let (s, c) = if written.is_empty() {
            (hint, p.sub)
        } else {
            (written, p.text)
        };
        let room = r.w - 24.0;
        self.text(R::new(tx, r.y, room, r.h), s, F::Word, c, LINE);
        if focused && caret {
            let cx = tx + self.width(F::Word, written).min(room);
            self.fill(R::new(cx, r.y + 9.0, 1.0, 18.0), 0.0, p.text);
        }
    }

    /// A slip struck through in pen; returns where it ends.
    pub(super) fn struck(&mut self, x: f32, cy: f32, word: &str) -> f32 {
        let p = self.pal;
        let w = self.width(F::Word, word);
        let r = R::new(x, cy - 12.0, w + 2.0, 24.0);
        self.text(r, word, F::Word, p.sub, LINE);
        self.pen(
            vec![(x - 2.0, cy + 1.5), (x + w + 2.0, cy - 0.5)],
            1.6,
            p.accent,
        );
        x + w
    }

    /// A box on the right, ticked in pen when on.
    pub(super) fn toggle(&mut self, cy: f32, on: bool, hovered: bool) {
        let p = self.pal;
        let r = R::new(RIGHT - 16.0 - 22.0, cy - 11.0, 22.0, 22.0);
        if hovered {
            self.fill(r, 3.0, p.card_hover);
        }
        self.stroke(r, 3.0, p.text);
        self.stroke(r.inset(0.5), 2.5, p.text);
        if on {
            let c = p.accent;
            self.pen(pen_tick(r.x + 2.0, r.y + 1.0, 22.0), 2.6, c);
        }
    }

    pub(super) fn button(
        &mut self,
        r: R,
        label: &str,
        glyph: Option<char>,
        accent: bool,
        hit: Hit,
    ) {
        let p = self.pal;
        let hovered = self.hit(r, hit);
        // The main action is ink on paper; others are drawn outlines.
        let (fill, ink, f) = match (accent, hovered) {
            (true, false) => (p.text, p.bg, F::Strong),
            (true, true) => (mix(p.text, p.accent, 0.35), p.bg, F::Strong),
            (false, false) => (p.bg, p.text, F::Strong),
            (false, true) => (p.control_hover, p.text, F::Strong),
        };
        self.fill(r, 4.0, fill);
        if !accent {
            self.stroke(r, 4.0, p.control_border);
        }
        match glyph {
            Some(g) => {
                let tw = self.width(f, label);
                let x = r.x + (r.w - tw - 22.0) / 2.0;
                self.glyph(R::new(x, r.y, 12.0, r.h), g, F::SmallGlyph, ink);
                self.text(R::new(x + 22.0, r.y, tw + 4.0, r.h), label, f, ink, LINE);
            }
            None => self.text(r, label, f, ink, LINE | DT_CENTER),
        }
    }

    fn cap_width(&self, cap: &str) -> f32 {
        (self.width(F::Key, cap) + 18.0).max(30.0)
    }

    pub(super) fn caps_width(&self, caps: &[String]) -> f32 {
        let gaps = 6.0 * (caps.len() as f32 - 1.0);
        caps.iter().map(|c| self.cap_width(c)).sum::<f32>() + gaps
    }

    /// Keycaps ending at `right`; returns where they start.
    pub(super) fn keycaps(&mut self, right: f32, cy: f32, caps: &[String], muted: bool) -> f32 {
        let p = self.pal;
        let widths: Vec<f32> = caps.iter().map(|c| self.cap_width(c)).collect();
        let total = self.caps_width(caps);
        let mut x = right - total;
        let start = x;
        for (cap, w) in caps.iter().zip(widths) {
            let r = R::new(x, cy - 14.0, w, 28.0);
            self.fill(r, 4.0, p.key);
            self.stroke(r, 4.0, p.key_border);
            let ink = if muted { p.sub } else { p.text };
            self.text(r, cap, F::Key, ink, LINE | DT_CENTER);
            x += w + 6.0;
        }
        start
    }

    pub(super) fn title(&mut self, y: f32, s: &str) -> f32 {
        self.text(
            R::new(LEFT + 8.0, y, WIDTH, 40.0),
            s,
            F::Title,
            self.pal.text,
            LINE | DT_NOCLIP,
        );
        y + 48.0
    }

    /// A heading above a group of settings. Not clipped: a Thai vowel such
    /// as the one in โปรแกรม starts a little left of its place.
    pub(super) fn section(&mut self, y: f32, s: &str) -> f32 {
        let c = self.pal.text;
        let r = R::new(LEFT + 8.0, y + 16.0, WIDTH - 8.0, 26.0);
        self.text(r, s, F::Head, c, LINE | DT_NOCLIP);
        y + 44.0
    }
}

/// A top-down 32-bit DIB of `w` x `h` pixels selected into a new memory DC.
/// Returns the DC, the bitmap, the DC's previous bitmap and the pixels.
///
/// SAFETY: the caller selects the previous bitmap back and deletes the DC
/// and the bitmap, after which the pixels must not be used.
pub(super) unsafe fn canvas(
    like: HDC,
    w: i32,
    h: i32,
) -> (HDC, HBITMAP, HGDIOBJ, &'static mut [u32]) {
    // SAFETY: a zeroed BITMAPINFO with the header filled in.
    unsafe {
        let mem = CreateCompatibleDC(like);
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
        let bmp = CreateDIBSection(
            mem,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        let old = SelectObject(mem, bmp);
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
        (mem, bmp, old, px)
    }
}

/// Draws the current page of `win` with settings `c` into `px`, the w x h
/// pixels of the bitmap selected into `mem`, and remembers where clicks go.
pub(super) fn draw(win: &mut Win, c: &Config, mem: HDC, px: &mut [u32], w: i32, h: i32) {
    let ui = build(win, c, mem);
    let s = ui.scale;
    rasterize(&ui, ui.pal.bg, mem, px, w, h);
    let (bottom, input, hits) = (ui.bottom, ui.input, ui.hits);
    win.max_scroll = (bottom + win.scroll - h as f32 / s).max(0.0);
    win.input = input;
    win.hits = hits;
}

/// Paints what `ui` collected over `bg` into `px`, the w x h pixels of the
/// bitmap selected into `mem`: shapes first, then GDI text on top.
pub(super) fn rasterize(ui: &Builder, bg: Rgb, mem: HDC, px: &mut [u32], w: i32, h: i32) {
    let s = ui.scale;
    px.fill(pack(bg));
    for shape in &ui.shapes {
        match *shape {
            Shape::Fill { r, rad, c } => {
                let r = R::new(r.x * s, r.y * s, r.w * s, r.h * s);
                paint_box(px, w, h, r, rad * s, c, None);
            }
            Shape::Stroke { r, rad, width, c } => {
                let r = R::new(r.x * s, r.y * s, r.w * s, r.h * s);
                let band = (width * s).floor().max(1.0);
                paint_box(px, w, h, r, rad * s, c, Some(band));
            }
            Shape::Logo { r, tone } => {
                let r = R::new(r.x * s, r.y * s, r.w * s, r.h * s);
                paint_logo(px, w, h, r, tone);
            }
            Shape::Pen { ref pts, width, c } => {
                let pts: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (x * s, y * s)).collect();
                paint_pen(px, w, h, &pts, width * s, c);
            }
        }
    }
    // SAFETY: GDI text into the caller's DC, after the pixel writes above.
    unsafe {
        SetBkMode(mem, TRANSPARENT as i32);
        for t in &ui.texts {
            SelectObject(mem, ui.fonts.get(t.f));
            SetTextColor(mem, super::theme::colorref(t.c));
            let mut r = t.r.scaled(s);
            DrawTextW(mem, t.s.as_ptr(), t.s.len() as i32, &mut r, t.flags);
        }
        GdiFlush();
    }
}

pub(super) fn paint(hwnd: HWND) {
    // SAFETY: standard paint cycle; every GDI object made here is restored
    // and deleted before returning.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let (w, h) = (rc.right.max(1), rc.bottom.max(1));
        let c = config();
        with(|win| {
            let (mem, bmp, old, px) = canvas(hdc, w, h);
            draw(win, &c, mem, px, w, h);
            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        });
        EndPaint(hwnd, &ps);
    }
}

pub(super) fn invalidate(hwnd: HWND) {
    // SAFETY: our own window.
    unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
}
