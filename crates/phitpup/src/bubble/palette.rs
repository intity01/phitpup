//! The bubble's colours: paper and red pen, light and dark, and whether Windows is in dark mode.

use super::*;

// Paper and a red pen, as in the settings window.
pub(super) const DARK: Palette = Palette {
    card: hex(0x2A2622),
    text: hex(0xFF7A52),
    hint: hex(0xB3AAA0),
    key: hex(0x35302B),
    accent: hex(0xFF7A52),
    on_accent: hex(0x1E1B18),
    border: (hex(0xFFFFFF), 0.12),
    shadow: 0.42,
};

pub(super) const LIGHT: Palette = Palette {
    card: hex(0xFFFDF8),
    text: hex(0xD93A12),
    hint: hex(0x6A625A),
    key: hex(0xF3ECE1),
    accent: hex(0xD93A12),
    on_accent: hex(0xFFFFFF),
    border: (hex(0x5A4A3A), 0.18),
    shadow: 0.18,
};

/// Whether apps should use the dark theme (Settings → Personalization →
/// Colors → app mode).
pub fn dark_theme() -> bool {
    light_value("AppsUseLightTheme") == Some(0)
}

/// Whether the taskbar and Start are dark (Settings → Personalization →
/// Colors → Windows mode). The tray menu follows this, as Windows' own
/// tray menus do.
pub fn system_dark() -> bool {
    light_value("SystemUsesLightTheme") == Some(0)
}

/// A DWORD under the Personalize key, if it is there.
fn light_value(name: &str) -> Option<u32> {
    let key: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
        .encode_utf16()
        .chain([0])
        .collect();
    let value: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut light = 1u32;
    let mut len = 4u32;
    // SAFETY: a DWORD read into a u32 with its size.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut light as *mut u32).cast(),
            &mut len,
        )
    };
    (r == ERROR_SUCCESS).then_some(light)
}
