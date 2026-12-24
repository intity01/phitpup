//! The settings window, opened by clicking the tray icon.
//!
//! Five pages, each the answer to one question: Fixing (when, what, how it
//! shows), Shortcuts, Programs (where PhitPup is off or shows no bubble),
//! Words (every word it remembers) and App (language, starting, updates,
//! help). How to use opens on the first run and from a link under the page
//! list. Every change is saved to `config.toml` at once and applies right away; the window always shows the running settings, so
//! changes from the tray menu or the file show up here too.
//!
//! Like the bubble it is drawn by hand: shapes are anti-aliased per pixel
//! into a bitmap, then GDI adds ClearType text on top. The look is a red pen
//! on paper, as a teacher corrects homework: cream paper (or dark paper in
//! the dark app theme), hairlines instead of cards, the current page
//! circled in pen, ticks for switches, Mali for the handwriting (see
//! [`fonts`](crate::fonts)). The pen's red is only for those marks and for
//! corrections; the choice that is on has a box in ink. It lives on the tray thread.

mod input;
pub(crate) mod menu;
mod pages;
mod pixels;
mod render;
#[cfg(test)]
mod shots;
#[cfg(test)]
mod tests;
mod theme;
mod trial;

use std::cell::RefCell;

use phitpup_core::config::{Language, Mode};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCaretBlinkTime, GetCursorPos, HTCLIENT,
    IDC_ARROW, IDC_IBEAM, IsIconic, KillTimer, LoadCursorW, LoadIconW, RegisterClassExW,
    SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowPos, SetWindowTextW, ShowWindow, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR,
    WM_SETTINGCHANGE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSEXW,
};

use crate::bubble;
use crate::i18n::t;
use input::{char_typed, click, key_down, mouse_at};
pub use pages::app::group_digits;
use render::{invalidate, paint};
use theme::{BLINK, Fonts, H, R, STYLE, W, WM_MOUSELEAVE, theme_frame};
use trial::Trial;

use crate::wide::wide;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    /// How to use PhitPup; what the first run opens on. Not in the list.
    Start,
    Fixing,
    Shortcuts,
    Programs,
    Words,
    App,
}

const PAGES: [(Page, &str); 5] = [
    (Page::Fixing, "Fixing"),
    (Page::Shortcuts, "Shortcuts"),
    (Page::Programs, "Programs"),
    (Page::Words, "Words"),
    (Page::App, "App"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Which {
    Fix,
    Accept,
}

/// Something that reacts to a click.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    Nav(Page),
    On,
    Mode(Mode),
    Language(Language),
    Startup,
    Fullscreen,
    OpenFile,
    Remind,
    DoubleShift,
    Underline,
    Spelling,
    Typos,
    Slips,
    BubbleAbove,
    Updates,
    Report,
    /// The Store build's "Rate it".
    Rate,
    AddProgram,
    /// Program `i` of [`programs`]: off (true) or no bubble (false).
    Kind(usize, bool),
    /// Built-in editor `i` of [`editors`]: bubble on or off.
    EditorBubble(usize),
    RemoveProgram(usize),
    /// The line to write on: a word on Words, anything on How to use.
    Input,
    AddWord,
    RemoveWord(usize),
    RemoveLearned(usize),
    RemoveAuto(usize),
    RemoveOwn(usize),
    /// Counted word `i` of [`Config::counting`](phitpup_core::config::Config::counting).
    RemoveCount(usize),
    Learn,
    LearnAuto,
    LearnOwn,
    /// Asks before [`Hit::Forget`].
    AskForget,
    /// Forgets every word PhitPup remembers.
    Forget,
    /// The answer that forgets nothing.
    Keep,
    Change(Which),
    ResetKeys,
    /// Types the example on How to use.
    TryIt,
    /// Whether ~ switches between Thai and English (a Windows setting).
    GraveSwitch,
    ShowLanguage,
    SwitchMidword,
}

struct Win {
    hwnd: HWND,
    dpi: u32,
    dark: bool,
    fonts: Fonts,
    page: Page,
    /// Mouse position in layout units, if it is over the window.
    mouse: Option<(f32, f32)>,
    tracking: bool,
    scroll: f32,
    max_scroll: f32,
    /// Clickable areas from the last paint, in drawing order.
    hits: Vec<(R, Hit)>,
    input: Option<R>,
    /// The word being typed on the Words page.
    draft: String,
    focus: bool,
    caret_on: bool,
    /// Listening for a new shortcut.
    capture: Option<Which>,
    /// A message under the control that was just used.
    note: Option<String>,
    /// What the keyboard focus ring is on (Tab moves it).
    kb: Option<Hit>,
    /// What is typed on the How to use page.
    trial: Trial,
    /// The last key was a shortcut there: the letter that comes with it is
    /// not typed.
    eat: bool,
    /// Asking whether to forget every word.
    asking: bool,
}

impl Win {
    /// Whether what is typed goes into the line on the page.
    fn typing(&self) -> bool {
        self.focus && matches!(self.page, Page::Words | Page::Start)
    }

    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn hit_at(&self, p: (f32, f32)) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(p))
            .map(|&(_, h)| h)
    }
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
}

/// Runs `f` on the window state, unless there is none or it is in use
/// further up the stack (a modal loop re-entering the window procedure).
fn with<T>(f: impl FnOnce(&mut Win) -> T) -> Option<T> {
    WIN.with(|w| w.try_borrow_mut().ok()?.as_mut().map(f))
}

fn hwnd() -> Option<HWND> {
    WIN.with(|w| w.try_borrow().ok()?.as_ref().map(|w| w.hwnd))
}

/// Whether the settings window is open.
pub fn is_open() -> bool {
    hwnd().is_some()
}

/// Redraws the window if it is open, to show settings changed elsewhere.
pub fn refresh() {
    if let Some(hwnd) = hwnd() {
        // SAFETY: our own window.
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    }
}

/// Shows the window and the tray in the language now chosen: the headings'
/// font depends on it, and so do the title and the tray tip.
pub fn relabel() {
    if let Some(hwnd) = hwnd() {
        with(|w| w.fonts = Fonts::new(w.dpi));
        let title = wide(t("PhitPup Settings"));
        // SAFETY: our own window and a NUL-terminated string.
        unsafe {
            SetWindowTextW(hwnd, title.as_ptr());
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
    crate::tray::relabel();
}

/// Closes the window if it is open.
pub fn close() {
    if let Some(hwnd) = hwnd() {
        // SAFETY: our own window, on this thread.
        unsafe { DestroyWindow(hwnd) };
    }
}

/// The first run: opens the window on the page that says how PhitPup is
/// used, since nothing else shows that it started.
pub fn welcome() {
    open_on(Page::Start);
}

/// Opens the window on the screen with the mouse pointer, or brings it to
/// the front if it is already open.
pub fn open() {
    open_on(Page::Fixing);
}

fn open_on(page: Page) {
    // SAFETY: plain window calls on our own window and class.
    unsafe {
        if let Some(hwnd) = hwnd() {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
            return;
        }
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("PhitPupSettings");
        let icon = LoadIconW(instance, 1 as _);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: icon,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc); // fails harmlessly once registered

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut mi);
        let (mut dpi, mut unused) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
        let s = dpi as f32 / 96.0;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: (W * s).round() as i32,
            bottom: (H * s).round() as i32,
        };
        AdjustWindowRectExForDpi(&mut rect, STYLE, 0, 0, dpi);
        let (ww, wh) = (rect.right - rect.left, rect.bottom - rect.top);
        let work = mi.rcWork;
        let x = work.left + ((work.right - work.left) - ww).max(0) / 2;
        let y = work.top + ((work.bottom - work.top) - wh).max(0) / 2;

        let title = wide(t("PhitPup Settings"));
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            STYLE,
            x,
            y,
            ww,
            wh,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            debug!("could not open the settings window");
            return;
        }
        let dpi = GetDpiForWindow(hwnd).max(96);
        // The icons for this screen's scale, not the ones at sign-in.
        crate::dpi::set_icons(hwnd, dpi);
        let dark = bubble::dark_theme();
        WIN.with_borrow_mut(|w| {
            *w = Some(Win {
                hwnd,
                dpi,
                dark,
                fonts: Fonts::new(dpi),
                page,
                mouse: None,
                tracking: false,
                scroll: 0.0,
                max_scroll: 0.0,
                hits: Vec::new(),
                input: None,
                draft: String::new(),
                focus: page == Page::Start,
                caret_on: true,
                capture: None,
                note: None,
                kb: None,
                trial: Trial::default(),
                eat: false,
                asking: false,
            })
        });
        debug!("settings window opened");
        theme_frame(hwnd, dark);
        SetTimer(hwnd, BLINK, GetCaretBlinkTime().clamp(300, 1200), None);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let capturing = || with(|w| w.capture.is_some()) == Some(true);
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let changed = with(|w| {
                let p = mouse_at(lparam, w.scale());
                let before = w.mouse.and_then(|m| w.hit_at(m));
                w.mouse = Some(p);
                if !w.tracking {
                    w.tracking = true;
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: plain request for WM_MOUSELEAVE.
                    unsafe { TrackMouseEvent(&mut t) };
                }
                before != w.hit_at(p)
            });
            if changed == Some(true) {
                invalidate(hwnd);
            }
            0
        }
        WM_MOUSELEAVE => {
            with(|w| {
                w.mouse = None;
                w.tracking = false;
            });
            invalidate(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            let hit = with(|w| {
                let p = mouse_at(lparam, w.scale());
                w.mouse = Some(p);
                w.kb = None; // the ring is for the keyboard
                w.hit_at(p)
            })
            .flatten();
            click(hwnd, hit);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32;
            with(|w| w.scroll = (w.scroll - delta / 120.0 * 64.0).clamp(0.0, w.max_scroll));
            invalidate(hwnd);
            0
        }
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => {
            let over_input = with(|w| match (w.mouse, w.input) {
                (Some(m), Some(r)) => r.contains(m),
                _ => false,
            });
            if over_input == Some(true) {
                // SAFETY: a system cursor.
                unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_IBEAM)) };
                return 1;
            }
            // SAFETY: default handling (the class cursor).
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if key_down(hwnd, wparam as u16) {
                return 0;
            }
            // SAFETY: default handling.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        // Alt would open the window menu while a shortcut is being set.
        WM_SYSKEYUP | WM_SYSCHAR if capturing() => 0,
        WM_CHAR => {
            char_typed(hwnd, wparam as u32);
            0
        }
        WM_TIMER if wparam == BLINK => {
            let blink = with(|w| {
                w.caret_on = !w.caret_on;
                w.typing()
            });
            if let Some(true) = blink {
                invalidate(hwnd);
            }
            0
        }
        WM_DPICHANGED => {
            let dpi = ((wparam >> 16) & 0xFFFF) as u32;
            with(|w| {
                w.dpi = dpi.max(96);
                w.fonts = Fonts::new(w.dpi);
            });
            // SAFETY: our window; its icons are set only by set_icons.
            unsafe { crate::dpi::set_icons(hwnd, dpi.max(96)) };
            // SAFETY: Windows passes the suggested rectangle in lparam.
            unsafe {
                let r = &*(lparam as *const RECT);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            invalidate(hwnd);
            0
        }
        WM_SETTINGCHANGE => {
            let dark = bubble::dark_theme();
            if with(|w| std::mem::replace(&mut w.dark, dark) != dark) == Some(true) {
                theme_frame(hwnd, dark);
                invalidate(hwnd);
            }
            0
        }
        WM_CLOSE => {
            // SAFETY: our own window.
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            // SAFETY: as above.
            unsafe { crate::dpi::set_icons(hwnd, 0) };
            // SAFETY: our own timer.
            unsafe { KillTimer(hwnd, BLINK) };
            WIN.with(|w| {
                if let Ok(mut w) = w.try_borrow_mut() {
                    *w = None;
                }
            });
            0
        }
        // SAFETY: default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
