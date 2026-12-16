//! What the menu asks of the screen it opens on: the colours of the
//! system's theme (high contrast, dark or light) and where it fits.

use windows_sys::Win32::Foundation::{POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
    GetSysColor,
};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CalculatePopupWindowPosition, SPI_GETHIGHCONTRAST, SystemParametersInfoW, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_VERTICAL, TPM_WORKAREA,
};

use super::paint::Look;

/// Where the menu opens.
#[derive(Clone, Copy)]
pub(crate) struct Anchor {
    /// The click, or the icon when the menu was opened from the keyboard.
    pub(crate) at: POINT,
    /// The tray icon, which the menu should not cover when opened from the
    /// keyboard.
    pub(crate) avoid: Option<RECT>,
    /// Opened from the keyboard: the first row starts selected.
    pub(crate) keyboard: bool,
}

/// The colours to draw with: the high-contrast theme's when it is on,
/// else dark or light as the taskbar is.
pub(super) fn look() -> Look {
    // SAFETY: a HIGHCONTRASTW of the size the call is told.
    let contrast = unsafe {
        let mut hc: HIGHCONTRASTW = std::mem::zeroed();
        hc.cbSize = std::mem::size_of::<HIGHCONTRASTW>() as u32;
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && hc.dwFlags & HCF_HIGHCONTRASTON != 0
    };
    if contrast {
        // SAFETY: plain colour queries.
        unsafe {
            Look::contrast(
                GetSysColor(COLOR_WINDOW),
                GetSysColor(COLOR_WINDOWTEXT),
                GetSysColor(COLOR_HIGHLIGHT),
                GetSysColor(COLOR_HIGHLIGHTTEXT),
                GetSysColor(COLOR_GRAYTEXT),
            )
        }
    } else if crate::bubble::system_dark() {
        Look::DARK
    } else {
        Look::LIGHT
    }
}

/// Where a `w` x `h` menu goes for `anchor`: its bottom left at the point,
/// flipped as needed to stay inside the work area of that point's screen.
pub(super) fn place(anchor: Anchor, w: i32, h: i32) -> RECT {
    let mut out = RECT {
        left: anchor.at.x,
        top: anchor.at.y - h,
        right: anchor.at.x + w,
        bottom: anchor.at.y,
    };
    let mut flags = TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_WORKAREA;
    let avoid = match &anchor.avoid {
        Some(r) => {
            flags |= TPM_VERTICAL;
            r as *const RECT
        }
        None => std::ptr::null(),
    };
    // SAFETY: plain calculation into `out`.
    unsafe {
        CalculatePopupWindowPosition(&anchor.at, &SIZE { cx: w, cy: h }, flags, avoid, &mut out)
    };
    out
}
