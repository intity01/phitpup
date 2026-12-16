//! The tray icon's picture and its right-click menu.

use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};

use super::*;
use crate::window::menu::{Anchor, Menu};

#[cfg(test)]
mod live;

/// The PhitPup icon at the tray's size for this screen, grey when paused.
pub(super) fn draw_icon(tone: Tone) -> HICON {
    // SAFETY: plain queries; the DIB holds size*size pixels and both bitmaps
    // are deleted once the icon has copied them.
    unsafe {
        let size = crate::dpi::tray_size();
        let rgba = icon::render(size as u32, tone);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(
            std::ptr::null_mut(),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, rgba.len());
        for (dst, src) in px.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
            dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]); // RGBA → BGRA
        }
        let mask = CreateBitmap(size, size, 1, 1, std::ptr::null());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}

pub(super) fn show_menu(hwnd: HWND) {
    let Some(app) = APP.get() else { return };
    let (mode, hotkey, accept) = {
        let c = app.config.lock().unwrap();
        (c.mode, c.hotkey.label(), c.accept_key.label())
    };
    let startup = settings::startup();
    let menu = model(
        mode,
        &accept,
        &hotkey,
        paused(),
        (startup.menu_label(), startup.on()),
    );
    let cmd = pop(hwnd, menu).unwrap_or(0);

    match cmd {
        CMD_PAUSE => toggle_pause(),
        CMD_MANUAL | CMD_SUGGEST | CMD_AUTO => {
            let mode = match cmd {
                CMD_SUGGEST => Mode::Suggest,
                CMD_AUTO => Mode::Auto,
                _ => Mode::Manual,
            };
            let mut c = app.config.lock().unwrap().clone();
            c.mode = mode;
            settings::apply(c);
            debug!("mode: {}", mode.as_str());
        }
        CMD_STARTUP => settings::toggle_start_with_windows(),
        CMD_SETTINGS => window::open(),
        CMD_QUIT => quit(),
        _ => {}
    }
    window::refresh();
}

/// Opens `menu` from the tray icon of `hwnd` (its icon id 1) and returns
/// the chosen id. A right-click opens it at the pointer; from the keyboard,
/// with the pointer elsewhere, it opens at the icon without covering it.
pub(crate) fn pop(hwnd: HWND, menu: Menu) -> Option<usize> {
    // SAFETY: plain queries and our own window; the menu runs its own
    // message loop until it closes.
    unsafe {
        let mut at = std::mem::zeroed();
        GetCursorPos(&mut at);
        let id = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: 1,
            guidItem: std::mem::zeroed(),
        };
        let mut icon: RECT = std::mem::zeroed();
        let known = Shell_NotifyIconGetRect(&id, &mut icon) >= 0;
        let inside =
            |p: POINT, r: RECT| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        // From the keyboard the pointer is anywhere: open at the icon.
        let keyboard = known && !inside(at, icon);
        let anchor = Anchor {
            at: if keyboard {
                POINT {
                    x: icon.left,
                    y: icon.top,
                }
            } else {
                at
            },
            avoid: keyboard.then_some(icon),
            keyboard,
        };
        // The menu only closes on an outside click if our window is in front.
        SetForegroundWindow(hwnd);
        let cmd = window::menu::show(hwnd, menu, anchor);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        cmd
    }
}

/// The tray menu for these settings; plain data, so the DPI pictures can
/// draw it too.
pub(crate) fn model(
    mode: Mode,
    accept: &str,
    hotkey: &str,
    paused: bool,
    startup: (&str, bool),
) -> Menu {
    use crate::window::menu::{Entry, Item, Kind};
    let item = |id, label: &str, kind, key: Option<&str>| {
        Entry::Item(Item {
            id,
            label: label.to_string(),
            kind,
            key: key.map(str::to_string),
            strong: false,
        })
    };
    // The mode names are what comes before the tab: the menu draws the key
    // after it as keycaps of its own.
    let name = |s: &'static str| s.split('\t').next().unwrap_or(s);
    let radio = |m: Mode| Kind::Radio(m == mode);
    let mut entries = vec![
        Entry::Item(Item {
            id: CMD_SETTINGS,
            label: t("Settings\u{2026}").to_string(),
            kind: Kind::Action,
            key: None,
            strong: true,
        }),
        Entry::Line,
        item(CMD_PAUSE, t("Pause"), Kind::Check(paused), None),
        Entry::Line,
    ];
    entries.extend([
        item(
            CMD_SUGGEST,
            name(t("Suggest while typing\t{accept}")),
            radio(Mode::Suggest),
            Some(accept),
        ),
        item(
            CMD_AUTO,
            name(t("Fix automatically\tSpace")),
            radio(Mode::Auto),
            Some("Space"),
        ),
        item(
            CMD_MANUAL,
            name(t("Fix on hotkey only\t{hotkey}")),
            radio(Mode::Manual),
            Some(hotkey),
        ),
        Entry::Line,
        item(CMD_STARTUP, startup.0, Kind::Check(startup.1), None),
        Entry::Line,
        item(CMD_QUIT, t("Quit PhitPup"), Kind::Action, None),
    ]);
    Menu { entries, paused }
}
