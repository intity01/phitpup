//! The suggestion bubble: a slip of paper under the caret with the fixed
//! word handwritten in red pen, a small TH/EN stamp for the layout it
//! switches to, and the accept key (Tab unless the settings say otherwise).
//!
//! It is drawn here, pixel by pixel, into a premultiplied 32-bit bitmap
//! (anti-aliased corners, soft shadow, hairline border, grayscale text from
//! GDI used as a coverage mask) and shown with `UpdateLayeredWindow`, which
//! also fades and moves it without redrawing. It never takes focus or clicks.
//!
//! Motion: it fades in while sliding up a few pixels, fades out when the
//! suggestion goes, and stays put while the caret moves along the same word
//! instead of jumping with every key. It waits for a short pause in typing
//! before first appearing, so fast typing does not make it flicker.
//!
//! With `underline = true` the suggestion is a wavy line under the word
//! instead (see [`underline`]), wherever the app says where the word is.
//!
//! It lives on the worker thread; the hook posts
//! [`WM_BUBBLE`](crate::WM_BUBBLE) whenever the suggestion changes.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use phitpup_core::model::Lang;
use windows_sys::Win32::Foundation::{
    ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CLEARTYPE_QUALITY, ClientToScreen, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC, DeleteObject, FW_SEMIBOLD, GetMonitorInfoW,
    GetTextExtentPoint32W, HBITMAP, HDC, HFONT, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, ScreenToClient, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GUITHREADINFO, GetCursorPos, GetForegroundWindow,
    GetGUIThreadInfo, GetWindowThreadProcessId, HWND_TOPMOST, IDC_ARROW, IDC_HAND, KillTimer,
    LoadCursorW, MA_NOACTIVATE, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetCursor, SetTimer, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::blend::{Rgb, coverage, hex, mix};
use crate::i18n::t;
use crate::{APP, fonts, hook, uia, underline};

mod caret;
mod messages;
mod motion;
mod paint;
mod palette;

use caret::*;
use messages::*;
use motion::*;
use palette::*;

pub(crate) use caret::caret_found;
#[cfg(test)]
pub(crate) use paint::LAST_PLAIN;
pub(crate) use paint::{dib, render, render_stamp};
pub use palette::{dark_theme, system_dark};

/// Waits for the suggestion to settle before acting on it.
const SETTLE: usize = 1;
/// Drives an animation, about 60 frames a second.
const FRAME: usize = 2;
const FRAME_MS: u32 = 15;

/// A pause in typing this long shows the bubble.
const SHOW_DELAY_MS: u32 = 120;
/// A suggestion that disappears for less than this does not hide it.
const HIDE_DELAY_MS: u32 = 60;
/// The underline gets in the way less than the bubble, so it may come
/// sooner.
const UNDERLINE_DELAY_MS: u32 = 40;
const UPDATE_DELAY_MS: u32 = 25;

const FADE_IN: Duration = Duration::from_millis(150);
const FADE_OUT: Duration = Duration::from_millis(90);
const GLIDE: Duration = Duration::from_millis(110);
/// How far below its place the bubble starts when fading in, at 96 DPI.
const SLIDE_PX: f32 = 6.0;

// Layout at 96 DPI.
const SHADOW: f32 = 16.0;
const RADIUS: f32 = 4.0;
const PAD_X: f32 = 10.0;
const GAP: f32 = 8.0;
const WORD_PT: i32 = 14;
const SMALL_PT: i32 = 8;

/// Colours close to Windows 11 flyouts.
struct Palette {
    card: Rgb,
    text: Rgb,
    hint: Rgb,
    key: Rgb,
    accent: Rgb,
    on_accent: Rgb,
    border: (Rgb, f32),
    shadow: f32,
}

/// The bubble window, for the mouse hook.
static HWND_NOW: AtomicIsize = AtomicIsize::new(0);

/// Whether the screen point (`x`, `y`) is on the bubble. Any thread.
pub fn under(x: i32, y: i32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::WindowFromPoint;
    let hwnd = HWND_NOW.load(Ordering::Relaxed);
    // SAFETY: plain query.
    hwnd != 0 && unsafe { WindowFromPoint(POINT { x, y }) } as isize == hwnd
}

/// What the bubble shows; a change means drawing it again.
#[derive(Clone, PartialEq)]
pub(crate) struct Look {
    pub(crate) word: String,
    /// TH or EN: the layout the fix is in; or สะกด for a spelling fix.
    pub(crate) badge: &'static str,
    /// The accept key's label.
    pub(crate) hint: String,
    /// The label of the button that keeps the word as typed.
    pub(crate) keep: &'static str,
    pub(crate) dpi: u32,
    pub(crate) dark: bool,
}

/// A drawn bubble: premultiplied BGRA pixels plus where the card sits.
pub(crate) struct Image {
    pub(crate) w: i32,
    pub(crate) h: i32,
    pub(crate) px: Vec<u32>,
    /// The card inside the bitmap (the rest is shadow).
    pub(crate) card: RECT,
    /// The "keep as typed" button, in the same pixels.
    keep: RECT,
}

#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    dur: Duration,
}

impl Tween {
    fn still(v: f32) -> Self {
        Self {
            from: v,
            to: v,
            start: Instant::now(),
            dur: Duration::ZERO,
        }
    }

    fn at(&self, now: Instant) -> f32 {
        if self.dur.is_zero() {
            return self.to;
        }
        let t = (now - self.start).as_secs_f32() / self.dur.as_secs_f32();
        let t = t.clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t).powi(3); // ease-out cubic
        self.from + (self.to - self.from) * ease
    }

    fn done(&self, now: Instant) -> bool {
        now - self.start >= self.dur
    }

    /// From wherever it is now towards `to`.
    fn towards(&self, to: f32, dur: Duration) -> Self {
        let now = Instant::now();
        Self {
            from: self.at(now),
            to,
            start: now,
            dur,
        }
    }
}

struct Bubble {
    hwnd: HWND,
    look: Option<Look>,
    image: Option<Image>,
    /// A memory DC holding the drawn bitmap, for UpdateLayeredWindow.
    dc: HDC,
    bitmap: HBITMAP,
    x: Tween,
    y: Tween,
    alpha: Tween,
    /// Shown, or fading in; false while fading out or hidden.
    visible: bool,
    /// Window is on screen (also while fading out).
    on_screen: bool,
    /// Caret position the bubble was placed for.
    anchor: POINT,
}

thread_local! {
    static BUBBLE: RefCell<Option<Bubble>> = const { RefCell::new(None) };
    /// For apps that draw their own caret; created on first use.
    static AUTOMATION: Option<uia::Automation> = uia::Automation::new();
}

fn utf16_units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Creates the (hidden) bubble window. Call once, on the worker thread.
pub fn create() {
    let class: Vec<u16> = utf16_units("PhitPupBubble")
        .into_iter()
        .chain([0])
        .collect();
    // SAFETY: the class name outlives both calls; window_proc is 'static.
    let (hwnd, dc) = unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        (hwnd, CreateCompatibleDC(std::ptr::null_mut()))
    };
    HWND_NOW.store(hwnd as isize, Ordering::Relaxed);
    BUBBLE.with_borrow_mut(|b| {
        *b = Some(Bubble {
            hwnd,
            look: None,
            image: None,
            dc,
            bitmap: std::ptr::null_mut(),
            x: Tween::still(0.0),
            y: Tween::still(0.0),
            alpha: Tween::still(0.0),
            visible: false,
            on_screen: false,
            anchor: POINT { x: 0, y: 0 },
        })
    });
}

/// The word as typed, its fix and the bubble's badge for it.
fn current() -> Option<(String, String, &'static str)> {
    APP.get().and_then(|app| {
        app.suggestion
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| (s.word.clone(), s.edit.insert.clone(), badge(s)))
    })
}

pub(crate) fn badge(s: &phitpup_core::Suggestion) -> &'static str {
    use phitpup_core::Kind;
    match (s.kind, s.edit.switch_to) {
        (Kind::Layout, Lang::Thai) => "TH",
        (Kind::Layout, Lang::English) => "EN",
        (Kind::Spelling, _) => "สะกด",
        (Kind::Caps, _) => "Aa",
        (Kind::Doubled, _) => "\u{00D7}2",
        (Kind::Slip, _) => "สะกด",
    }
}

fn above_line() -> bool {
    APP.get()
        .is_some_and(|a| a.config.lock().unwrap().bubble_above)
}

fn underline_on() -> bool {
    APP.get()
        .is_some_and(|a| a.config.lock().unwrap().underline)
}

/// Runs `f` with this thread's UI Automation connection, if there is one.
/// Only the worker thread should ask: the calls wait on another program.
pub fn automation<T>(f: impl FnOnce(&uia::Automation) -> T) -> Option<T> {
    AUTOMATION.with(|a| a.as_ref().map(f))
}

/// The suggestion changed: act on it once it settles.
pub fn schedule() {
    let has = current().is_some();
    BUBBLE.with_borrow(|b| {
        let Some(b) = b else { return };
        // An underlined word counts as showing, so the line follows along
        // as quickly as the bubble does.
        let showing = b.visible || underline::visible();
        let ms = match (showing, has) {
            (false, true) if underline_on() => UNDERLINE_DELAY_MS,
            (false, true) => SHOW_DELAY_MS,
            (true, false) => HIDE_DELAY_MS,
            _ => UPDATE_DELAY_MS,
        };
        // SAFETY: our own window; re-arming the same id restarts the timer.
        unsafe { SetTimer(b.hwnd, SETTLE, ms, None) };
    });
}

/// Whether the bubble or the underline is on screen. Worker thread.
pub fn showing() -> bool {
    underline::visible() || BUBBLE.with_borrow(|b| b.as_ref().is_some_and(|b| b.visible))
}

/// [`showing`], for the keyboard hook: the accept key and Esc are taken
/// only while the person can see what they would act on.
static ON_SCREEN: AtomicBool = AtomicBool::new(false);

/// Whether the bubble or the underline is on screen. Any thread.
pub fn on_screen() -> bool {
    ON_SCREEN.load(Ordering::Relaxed)
}

fn publish() {
    ON_SCREEN.store(showing(), Ordering::Relaxed);
}

/// Fades the bubble out now (a suggestion was accepted).
pub fn hide() {
    underline::hide();
    BUBBLE.with_borrow_mut(|b| {
        if let Some(b) = b {
            // SAFETY: our own window.
            unsafe { KillTimer(b.hwnd, SETTLE) };
            fade_out(b);
        }
    });
    publish();
}

/// The work area of the monitor at `p`, and its DPI.
pub(crate) fn monitor_of(p: POINT) -> (RECT, u32) {
    // SAFETY: plain queries into zeroed structs.
    unsafe {
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) < 0 {
            dx = 96;
        }
        (mi.rcWork, dx)
    }
}

/// Shows `word` by the caret at `anchor`, `caret_h` tall.
fn show(word: String, badge: &'static str, (anchor, caret_h): (POINT, i32)) {
    let (work, dpi) = monitor_of(anchor);
    let scale = dpi as f32 / 96.0;
    let hint = APP.get().map_or_else(
        || "Tab".into(),
        |a| {
            let c = a.config.lock().unwrap();
            c.accept_key.label()
        },
    );
    let look = Look {
        word,
        badge,
        hint,
        keep: t("Leave it"),
        dpi,
        dark: dark_theme(),
    };

    BUBBLE.with_borrow_mut(|b| {
        let Some(b) = b else { return };
        if b.look.as_ref() != Some(&look) {
            let image = render(&look);
            install(b, &image);
            b.image = Some(image);
            b.look = Some(look);
        }
        let card = b.image.as_ref().unwrap().card;

        // Line the badge up with the caret, card just under it, or above
        // the line if so set; the other side when there is no room.
        let gap = (4.0 * scale) as i32;
        let x = (anchor.x - card.left).clamp(
            work.left - card.left,
            (work.right - card.right).max(work.left - card.left),
        );
        let below = anchor.y + gap - card.top;
        let above = anchor.y - caret_h - gap - card.bottom;
        let y = if above_line() {
            if above + card.top >= work.top {
                above
            } else {
                below
            }
        } else if below + card.bottom <= work.bottom {
            below
        } else {
            above
        };

        let now = Instant::now();
        if !b.visible {
            // Fade in, sliding into place away from the line.
            let slide = if y < anchor.y { -SLIDE_PX } else { SLIDE_PX } * scale;
            let from_alpha = if b.on_screen { b.alpha.at(now) } else { 0.0 };
            b.x = Tween::still(x as f32);
            b.y = Tween {
                from: y as f32 + slide,
                to: y as f32,
                start: now,
                dur: FADE_IN,
            };
            b.alpha = Tween {
                from: from_alpha,
                to: 1.0,
                start: now,
                dur: FADE_IN,
            };
            b.visible = true;
            b.anchor = anchor;
            frame(b);
            if !b.on_screen {
                // SAFETY: our own window; shown without taking focus.
                unsafe {
                    SetWindowPos(
                        b.hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    )
                };
                b.on_screen = true;
            }
            start_frames(b);
            return;
        }

        // Already showing: stay put while the caret moves along the same
        // line inside (or just past) the card; glide otherwise.
        let left = b.x.to as i32 + card.left;
        let right = b.x.to as i32 + card.right;
        let same_line = (anchor.y - b.anchor.y).abs() <= caret_h / 2;
        let near = anchor.x >= left - gap && anchor.x <= right + (40.0 * scale) as i32;
        let fits = right <= work.right;
        if same_line && near && fits {
            frame(b); // the image may have changed size
            return;
        }
        b.anchor = anchor;
        b.x = b.x.towards(x as f32, GLIDE);
        b.y = b.y.towards(y as f32, GLIDE);
        start_frames(b);
    });
}

/// Puts a freshly drawn image into the memory DC.
fn install(b: &mut Bubble, image: &Image) {
    // SAFETY: the new DIB is filled with exactly w*h pixels and selected into
    // our DC, which deselects the previous one before it is deleted.
    unsafe {
        let (bitmap, bits) = dib(b.dc, image.w, image.h);
        std::ptr::copy_nonoverlapping(image.px.as_ptr(), bits, image.px.len());
        SelectObject(b.dc, bitmap);
        if !b.bitmap.is_null() {
            DeleteObject(b.bitmap);
        }
        b.bitmap = bitmap;
    }
}

#[cfg(test)]
mod tests;
