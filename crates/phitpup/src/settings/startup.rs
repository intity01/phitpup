//! The "start with Windows" entry in the registry.

use super::*;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager and Settings keep the on/off of each Run value.
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const RUN_VALUE: &str = "PhitPup";

pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A value under HKCU, or None if it is not there.
pub(super) fn read_value(key: &str, name: &str) -> Option<Vec<u8>> {
    let (key, name) = (wide(key), wide(name));
    let mut buf: Vec<u8> = Vec::new();
    // Asks for the size first (no buffer), then reads; again if it grew.
    for _ in 0..3 {
        let mut len = buf.len() as u32;
        let data = if buf.is_empty() {
            std::ptr::null_mut()
        } else {
            buf.as_mut_ptr().cast()
        };
        // SAFETY: NUL-terminated names; data is null or len bytes long.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_ANY,
                std::ptr::null_mut(),
                data,
                &mut len,
            )
        };
        match r {
            ERROR_SUCCESS if !buf.is_empty() || len == 0 => {
                buf.truncate(len as usize);
                return Some(buf);
            }
            ERROR_SUCCESS | ERROR_MORE_DATA => buf = vec![0; len.max(1) as usize],
            _ => return None,
        }
    }
    None
}

/// Whether and how Windows starts PhitPup at sign-in.
pub fn startup() -> Startup {
    if crate::store::packaged() {
        return crate::store::startup();
    }
    let run = read_value(RUN_KEY, RUN_VALUE).is_some();
    Startup::from_run(run, read_value(APPROVED_KEY, RUN_VALUE).as_deref())
}

/// Whether Windows starts PhitPup at sign-in.
pub fn starts_with_windows() -> bool {
    startup().on()
}

/// The "Start with Windows" switch was clicked. A state only Windows can
/// change opens Settings' Startup apps page instead.
pub fn toggle_start_with_windows() {
    match startup() {
        Startup::On => set_start_with_windows(false),
        Startup::Off => set_start_with_windows(true),
        Startup::OffInWindows | Startup::OffByPolicy | Startup::OnByPolicy => {
            open("ms-settings:startupapps");
        }
    }
}

/// Adds or removes this exe in the current user's Run key.
fn set_start_with_windows(on: bool) {
    if crate::store::packaged() {
        return crate::store::set_start_with_windows(on);
    }
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: NUL-terminated strings; the data length is in bytes and
    // includes the terminator; the key is closed afterwards.
    unsafe {
        let path = wide(RUN_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_SET_VALUE, &mut key)
            != ERROR_SUCCESS
        {
            return;
        }
        let name = wide(RUN_VALUE);
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let data = wide(&format!("\"{}\"", exe.display()));
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                );
            }
        } else {
            RegDeleteValueW(key, name.as_ptr());
        }
        RegCloseKey(key);
    }
}
