//! The tray icon's picture and its right-click menu.

use super::*;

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
    let checked = |on: bool| if on { MF_CHECKED } else { 0 };
    // SAFETY: the menu is built, shown and destroyed here; strings are
    // NUL-terminated and copied by AppendMenu.
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        let add = |flags: u32, id: usize, text: &str| {
            AppendMenuW(menu, flags, id, wide(text).as_ptr());
        };
        add(MF_STRING, CMD_SETTINGS, t("Settings\u{2026}"));
        SetMenuDefaultItem(menu, CMD_SETTINGS as u32, 0);
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        add(MF_STRING | checked(paused()), CMD_PAUSE, t("Pause"));
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        add(
            MF_STRING,
            CMD_SUGGEST,
            &t("Suggest while typing\t{accept}").replace("{accept}", &accept),
        );
        add(MF_STRING, CMD_AUTO, t("Fix automatically\tSpace"));
        add(
            MF_STRING,
            CMD_MANUAL,
            &t("Fix on hotkey only\t{hotkey}").replace("{hotkey}", &hotkey),
        );
        let current = match mode {
            Mode::Manual => CMD_MANUAL,
            Mode::Suggest => CMD_SUGGEST,
            Mode::Auto => CMD_AUTO,
        };
        CheckMenuRadioItem(
            menu,
            CMD_MANUAL as u32,
            CMD_AUTO as u32,
            current as u32,
            MF_BYCOMMAND,
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        add(
            MF_STRING | checked(startup.on()),
            CMD_STARTUP,
            startup.menu_label(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        add(MF_STRING, CMD_QUIT, t("Quit PhitPup"));

        // The menu only closes on an outside click if our window is in front.
        let mut pt = std::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        cmd as usize
    };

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
