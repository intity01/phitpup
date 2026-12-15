//! Screen scale: per-monitor DPI awareness, the taskbar's scale for the tray
//! icon, the window's small icon, and sharp (ClearType) text on the
//! layered bubble and stamp.
//!
//! PhitPup draws everything itself at each screen's own DPI. The exe's
//! manifest (`phitpup.manifest`, linked by build.rs) makes the process
//! per-monitor aware (v2) before its first instruction; [`make_aware`] is
//! the fallback for a build without it and logs what is in force.

use std::sync::atomic::{AtomicI32, Ordering};

use windows_sys::Win32::Foundation::{GetLastError, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, GdiFlush, HDC, HFONT, MONITOR_DEFAULTTOPRIMARY, MonitorFromWindow, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor,
    GetSystemMetricsForDpi, GetThreadDpiAwarenessContext, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, FindWindowW, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LoadImageW, SM_CXICON,
    SM_CXSMICON, SendMessageW, WM_SETICON,
};

/// Makes the process per-monitor DPI aware (v2) if the manifest has not
/// already, and logs whether it is.
pub fn make_aware() {
    // SAFETY: plain process and thread queries.
    unsafe {
        let set = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0;
        let error = if set { 0 } else { GetLastError() };
        let v2 = AreDpiAwarenessContextsEqual(
            GetThreadDpiAwarenessContext(),
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        ) != 0;
        // With the manifest the call fails with ERROR_ACCESS_DENIED (5):
        // the awareness was set before it.
        debug!("per-monitor DPI aware (v2): {v2}; set in code: {set} (error {error})");
        if !v2 {
            debug!("not per-monitor aware: Windows will stretch PhitPup on scaled screens");
        }
    }
}

/// The small-icon size in pixels at `dpi` (16 at 100 %).
pub fn small_icon(dpi: u32) -> i32 {
    // SAFETY: plain query.
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(16) }
}

/// The DPI of the screen holding the taskbar with the notification area
/// (the main screen's). Not `GetDpiForSystem`, which keeps the scale of
/// the screen at sign-in.
pub fn taskbar() -> u32 {
    // SAFETY: plain queries; a missing taskbar gives the main screen.
    unsafe {
        let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let bar = FindWindowW(class.as_ptr(), std::ptr::null());
        let monitor = MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY);
        let (mut x, mut y) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) < 0 {
            x = 96;
        }
        x
    }
}

/// The tray icon size last drawn ([`tray_size`]).
static TRAY_PX: AtomicI32 = AtomicI32::new(0);

/// The tray icon's size for the taskbar now, remembered for
/// [`tray_changed`] (and forgotten by [`tray_shown`] if the shell refuses
/// it, so the next check draws it again).
pub fn tray_size() -> i32 {
    let size = small_icon(taskbar());
    TRAY_PX.store(size, Ordering::Relaxed);
    size
}

/// The taskbar's scale changed since the tray icon was drawn. A hidden
/// window gets no WM_DPICHANGED, so the tray asks this on its timer and on
/// display and setting changes.
pub fn tray_changed() -> bool {
    small_icon(taskbar()) != TRAY_PX.load(Ordering::Relaxed)
}

/// Passes on whether the shell took the icon just drawn; if not, its size
/// is forgotten so [`tray_changed`] asks for it again.
pub fn tray_shown(ok: bool) -> bool {
    if !ok {
        TRAY_PX.store(0, Ordering::Relaxed);
    }
    ok
}

/// Gives `hwnd` the exe's icon at its small and big sizes for `dpi` (title
/// bar, taskbar button, Alt+Tab); `dpi` 0 only frees the ones set before.
/// A size the exe cannot load keeps the icon it has.
///
/// # Safety
/// `hwnd` is a window of this process whose icons are set only through this
/// function (the ones it replaces are destroyed).
pub unsafe fn set_icons(hwnd: HWND, dpi: u32) {
    for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        // SAFETY: per the contract above; LoadImageW makes an icon we own.
        unsafe {
            let icon = if dpi == 0 {
                std::ptr::null_mut()
            } else {
                let size = GetSystemMetricsForDpi(metric, dpi).max(16);
                let exe = GetModuleHandleW(std::ptr::null());
                let icon = LoadImageW(exe, 1 as _, IMAGE_ICON, size, size, 0);
                if icon.is_null() {
                    continue;
                }
                icon
            };
            let old = SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
            if old != 0 {
                DestroyIcon(old as HICON);
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    // Pixels of text that fell off the opaque card in the last `ink_text`
    // (dropped there); the DPI shots require none.
    pub(crate) static OFF_CARD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    // Box (left, top, right, bottom) around the text the last `ink_text` drew.
    pub(crate) static INK: std::cell::Cell<(i32, i32, i32, i32)> = const { std::cell::Cell::new((0, 0, -1, -1)) };
}

/// Measures the last `ink_text` for the DPI shots: text pixels off the
/// opaque card, and the box around all text pixels.
#[cfg(test)]
fn record(before: &[u32], after: &[u32], w: i32) {
    let (mut off, mut ink) = (0, (i32::MAX, i32::MAX, -1, -1));
    for (i, (&p, &d)) in before.iter().zip(after).enumerate() {
        let c = |s: u32| ((p >> s) & 0xFF).abs_diff((d >> s) & 0xFF);
        if c(0).max(c(8)).max(c(16)) == 0 {
            continue;
        }
        if p >> 24 != 0xFF {
            off += 1;
        }
        if c(0).max(c(8)).max(c(16)) > 0x20 {
            let (x, y) = (i as i32 % w, i as i32 / w);
            ink = (
                ink.0.min(x),
                ink.1.min(y),
                ink.2.max(x + 1),
                ink.3.max(y + 1),
            );
        }
    }
    OFF_CARD.set(off);
    INK.set(ink);
}

/// Draws each `(font, x, y, text, COLORREF)` straight onto `px` (`w`×`h`
/// premultiplied BGRA) with the font's quality (ClearType for the bubble),
/// so GDI blends it against the real colours under it. Text must lie on
/// opaque pixels; GDI clears the alpha byte it touches, so every opaque
/// pixel gets alpha 255 back, and every other pixel stays as it was.
///
/// Draws nothing if `px` is not `w`×`h` or the DIB cannot be made.
///
/// # Safety
/// `dc` is a memory DC; the fonts are valid; the caller restores the font
/// that was selected into `dc` before deleting its own.
pub unsafe fn ink_text(
    dc: HDC,
    px: &mut [u32],
    w: i32,
    h: i32,
    texts: &[(HFONT, i32, i32, &[u16], u32)],
) {
    // SAFETY: the DIB holds w*h pixels (checked below) and is written through
    // its raw pointer; it is read only after GdiFlush, while it still exists.
    // The caller's fonts outlive the calls.
    unsafe {
        if w <= 0 || h <= 0 || px.len() != w as usize * h as usize {
            return;
        }
        let (bitmap, bits) = crate::bubble::dib(dc, w, h);
        if bits.is_null() {
            DeleteObject(bitmap);
            return;
        }
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits, px.len());
        let old = SelectObject(dc, bitmap);
        SetBkMode(dc, TRANSPARENT as i32);
        for &(font, x, y, text, color) in texts {
            SelectObject(dc, font);
            SetTextColor(dc, color);
            TextOutW(dc, x, y, text.as_ptr(), text.len() as i32);
        }
        GdiFlush();
        // Borrowed only now that GDI has finished writing, and dropped before the bitmap is.
        let drawn = std::slice::from_raw_parts(bits, px.len());
        #[cfg(test)]
        record(px, drawn, w);
        for (p, &d) in px.iter_mut().zip(drawn) {
            if *p >> 24 == 0xFF {
                *p = d | 0xFF00_0000;
            }
        }
        SelectObject(dc, old);
        DeleteObject(bitmap);
    }
}
