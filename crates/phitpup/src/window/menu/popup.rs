//! The menu's window. It runs modally, as `TrackPopupMenu` did: [`show`]
//! returns once a row is chosen or the menu is dismissed (Esc, Alt, a click
//! elsewhere, or another window taking the focus). It opens on the screen
//! of the click, at that screen's scale, inside its work area, so above,
//! below or beside the taskbar wherever the taskbar is.

use std::cell::RefCell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint, InvalidateRect,
    MONITOR_DEFAULTTONEAREST, MonitorFromPoint, PAINTSTRUCT, SetDIBitsToDevice, ValidateRect,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::NotifyWinEvent;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
    VK_RETURN, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EVENT_SYSTEM_MENUPOPUPEND, EVENT_SYSTEM_MENUPOPUPSTART, GetMessageW, GetParent, HTTRANSPARENT,
    IDC_ARROW, LoadCursorW, MSG, OBJID_CLIENT, PostQuitMessage, RegisterClassExW, SW_SHOW,
    SendMessageW, SetForegroundWindow, ShowWindow, TranslateMessage, WA_INACTIVE, WM_ACTIVATE,
    WM_ACTIVATEAPP, WM_CANCELMODE, WM_CHAR, WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE,
    WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_SYSKEYDOWN, WNDCLASSEXW, WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};

use super::a11y::{Notes, Row};
use super::paint::{Look, Picture, render};
use super::screen::{Anchor, look, place};
use super::{Kind, Menu};
use crate::i18n::t;
use crate::wide::wide;
use crate::window::theme::WM_MOUSELEAVE;

struct Open {
    hwnd: HWND,
    menu: Menu,
    dpi: u32,
    look: Look,
    pic: Picture,
    selected: Option<usize>,
    /// One see-through child window per row, with its entry's index.
    rows: Vec<(HWND, usize)>,
    notes: Option<Notes>,
    chosen: Option<usize>,
    done: bool,
    tracking: bool,
}

thread_local!(static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) });

fn with<T>(f: impl FnOnce(&mut Open) -> T) -> Option<T> {
    OPEN.with_borrow_mut(|o| o.as_mut().map(f))
}

/// Shows `menu` for `owner` (the tray's window) at `anchor` and waits.
/// Returns the chosen row's id, or `None` if the menu was dismissed.
pub(crate) fn show(owner: HWND, menu: Menu, anchor: Anchor) -> Option<usize> {
    if OPEN.with_borrow(Option::is_some) {
        return None; // already open (a second click while it opens)
    }
    // SAFETY: window calls on windows made here; the state is taken out
    // of OPEN before the windows are destroyed, so their procedures find
    // nothing to borrow while it happens.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("PhitPupMenu");
        let row_class = wide("PhitPupMenuRow");
        let cursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        for (name, proc, style) in [
            (&class, popup_proc as WndProc, CS_DROPSHADOW),
            (&row_class, row_proc as WndProc, 0),
        ] {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style,
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: cursor,
                lpszClassName: name.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassExW(&wc); // fails harmlessly once registered
        }

        let monitor = MonitorFromPoint(anchor.at, MONITOR_DEFAULTTONEAREST);
        let (mut dpi, mut unused) = (96u32, 96u32);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
        let dpi = dpi.max(96);
        let look = look();
        let pic = render(&menu, dpi, &look, None);
        let place = place(anchor, pic.w, pic.h);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide(t("PhitPup")).as_ptr(),
            WS_POPUP,
            place.left,
            place.top,
            pic.w,
            pic.h,
            owner,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            debug!("could not open the tray menu");
            return None;
        }
        // Windows 11 rounds it like its own menus; older Windows ignore it.
        let round = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&round as *const i32).cast(),
            4,
        );
        if !look.contrast {
            let border = crate::window::theme::colorref(look.line);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                (&border as *const u32).cast(),
                4,
            );
        }

        let notes = Notes::new();
        if let Some(n) = &notes {
            n.popup(hwnd, t("PhitPup"));
        }
        let mut rows = Vec::new();
        for &(r, i) in &pic.rows {
            let row = CreateWindowExW(
                0,
                row_class.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_VISIBLE,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                hwnd,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if let (Some(n), Some(item)) = (&notes, menu.item(i)) {
                n.row(row, &describe(item), false);
            }
            rows.push((row, i));
        }

        let first = anchor.keyboard.then(|| menu.next(None, 1)).flatten();
        OPEN.set(Some(Open {
            hwnd,
            menu,
            dpi,
            look,
            pic,
            selected: None,
            rows,
            notes,
            chosen: None,
            done: false,
            tracking: false,
        }));
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        NotifyWinEvent(
            EVENT_SYSTEM_MENUPOPUPSTART,
            hwnd,
            OBJID_CLIENT,
            CHILDID_SELF as i32,
        );
        if first.is_some() {
            select(first, true);
        }

        let mut msg: MSG = std::mem::zeroed();
        while with(|o| !o.done).unwrap_or(false) {
            let got = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if got == 0 {
                PostQuitMessage(msg.wParam as i32); // for the tray's own loop
                break;
            }
            if got < 0 {
                break;
            }
            // A click in another of our windows (the settings window, the
            // bubble) closes the menu, as a click anywhere else does.
            let press = matches!(
                msg.message,
                WM_LBUTTONDOWN
                    | WM_RBUTTONDOWN
                    | WM_MBUTTONDOWN
                    | WM_NCLBUTTONDOWN
                    | WM_NCRBUTTONDOWN
            );
            if press && msg.hwnd != hwnd && GetParent(msg.hwnd) != hwnd {
                dismiss();
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let open = OPEN.take()?;
        NotifyWinEvent(
            EVENT_SYSTEM_MENUPOPUPEND,
            hwnd,
            OBJID_CLIENT,
            CHILDID_SELF as i32,
        );
        if let Some(n) = &open.notes {
            for &(row, _) in &open.rows {
                n.clear(row);
            }
            n.clear(hwnd);
        }
        DestroyWindow(hwnd);
        open.chosen
    }
}

type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// A row as a screen reader hears it: the name, "Press Tab" for a mode's
/// key, and whether it is ticked or chosen.
fn describe(item: &super::Item) -> Row<'_> {
    Row {
        name: &item.label,
        description: item.key.as_ref().map(|k| format!("{} {k}", t("Press"))),
        checked: matches!(item.kind, Kind::Check(true) | Kind::Radio(true)),
    }
}

/// Closes the menu without a choice.
fn dismiss() {
    with(|o| o.done = true);
}

/// Highlights entry `i` (or nothing); with `focus`, the keyboard focus
/// moves to its row (or to the menu), which is what screen readers follow.
fn select(i: Option<usize>, focus: bool) {
    let moved = with(|o| {
        if o.selected != i {
            let old = o.selected;
            o.selected = i;
            o.pic = render(&o.menu, o.dpi, &o.look, i);
            if let Some(n) = &o.notes {
                for &(row, e) in &o.rows {
                    if Some(e) == old || Some(e) == i {
                        let checked = o.menu.item(e).map(describe).is_some_and(|d| d.checked);
                        n.state(row, checked, Some(e) == i);
                    }
                }
            }
        }
        let row = i
            .and_then(|i| o.rows.iter().find(|r| r.1 == i))
            .map(|r| r.0);
        (o.hwnd, row.unwrap_or(o.hwnd))
    });
    if let Some((hwnd, target)) = moved {
        // SAFETY: our own windows; outside the borrow, as focus changes
        // send messages to them.
        unsafe {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            if focus {
                SetFocus(target);
            }
        }
    }
}

/// Chooses entry `i` and closes the menu.
fn choose(i: usize) {
    with(|o| {
        if let Some(item) = o.menu.item(i) {
            o.chosen = Some(item.id);
            o.done = true;
        }
    });
}

/// The entry under client point (x, y).
fn row_at(x: i32, y: i32) -> Option<usize> {
    with(|o| {
        o.pic
            .rows
            .iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|&(_, i)| i)
    })
    .flatten()
}

fn key(vk: u16) {
    let Some((menu, selected)) = with(|o| (o.menu.clone(), o.selected)) else {
        return;
    };
    match vk {
        VK_DOWN => select(menu.next(selected, 1), true),
        VK_UP => select(menu.next(selected, -1), true),
        VK_HOME => select(menu.next(None, 1), true),
        VK_END => select(menu.next(None, -1), true),
        VK_RETURN | VK_SPACE => {
            if let Some(i) = selected {
                choose(i);
            }
        }
        VK_ESCAPE => dismiss(),
        _ => {}
    }
}

unsafe extern "system" fn popup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let (x, y) = (
        (lparam & 0xFFFF) as i16 as i32,
        ((lparam >> 16) & 0xFFFF) as i16 as i32,
    );
    match msg {
        WM_PAINT => {
            // SAFETY: standard paint cycle; the pixels are w x h, top-down.
            unsafe {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                with(|o| {
                    let mut bmi: BITMAPINFO = std::mem::zeroed();
                    bmi.bmiHeader = BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: o.pic.w,
                        biHeight: -o.pic.h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        ..std::mem::zeroed()
                    };
                    SetDIBitsToDevice(
                        dc,
                        0,
                        0,
                        o.pic.w as u32,
                        o.pic.h as u32,
                        0,
                        0,
                        0,
                        o.pic.h as u32,
                        o.pic.px.as_ptr().cast(),
                        &bmi,
                        DIB_RGB_COLORS,
                    );
                });
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let track = with(|o| !std::mem::replace(&mut o.tracking, true)).unwrap_or(false);
            if track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: a filled-in TRACKMOUSEEVENT for our window.
                unsafe { TrackMouseEvent(&mut tme) };
            }
            let i = row_at(x, y);
            if i != with(|o| o.selected).flatten() {
                select(i, i.is_some());
            }
            0
        }
        WM_MOUSELEAVE => {
            with(|o| o.tracking = false);
            select(None, false);
            0
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            if let Some(i) = row_at(x, y) {
                choose(i);
            }
            0
        }
        WM_KEYDOWN => {
            key(wparam as u16);
            0
        }
        // Alt, F10 or Alt+F4 close the menu, as they close a native one.
        WM_SYSKEYDOWN => {
            dismiss();
            0
        }
        WM_ACTIVATE if (wparam & 0xFFFF) as u32 == WA_INACTIVE => {
            dismiss();
            0
        }
        WM_ACTIVATEAPP if wparam == 0 => {
            dismiss();
            0
        }
        WM_CANCELMODE | WM_CLOSE | WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            dismiss();
            0
        }
        // SAFETY: default handling for our own window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// A row's window: it only holds the keyboard focus and the row's name.
/// The menu draws it and gets its clicks and keys.
unsafe extern "system" fn row_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            // SAFETY: our own window; nothing to draw.
            unsafe { ValidateRect(hwnd, std::ptr::null()) };
            0
        }
        // SAFETY: the parent is the menu.
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR => unsafe {
            SendMessageW(GetParent(hwnd), msg, wparam, lparam)
        },
        // SAFETY: default handling for our own window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
