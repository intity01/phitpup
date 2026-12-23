//! Keeps the keyboard hook alive: Windows can remove it without a word, and
//! Modern Standby wakes without the old resume messages. A hidden window on
//! the hook's thread hooks again on resume, unlock and display changes, and a
//! watchdog there when keyboard keys (`GetLastInputInfo` and Raw Input both)
//! reached Windows but not the hook, unless the lock screen or an
//! administrator window blinds it by design.

use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{
    POWERBROADCAST_SETTING, RegisterPowerSettingNotification, RegisterSuspendResumeNotification,
};
use windows_sys::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_INPUTSINK, RegisterRawInputDevices};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, GetForegroundWindow,
    GetMessageTime, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_POWERSETTINGCHANGE,
    PostMessageW, RegisterClassW, SetTimer, UnhookWindowsHookEx, WM_APP, WM_DISPLAYCHANGE,
    WM_INPUT, WM_POWERBROADCAST, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_POPUP, WTS_CONSOLE_CONNECT, WTS_SESSION_LOGON, WTS_SESSION_UNLOCK,
};

/// A key this long after the hook's last one was missed by the hook.
const GRACE_MS: u32 = 400;
const SPACING_MS: u32 = 2000; // at most one re-hook this often
const WATCHDOG_MS: u32 = 500;
/// While typing, the hook goes back to the front at most this often: often
/// enough to beat a program just started, too seldom to fight one that does
/// the same.
const FRONT_MS: u32 = 1000;
const WM_FRONT: u32 = WM_APP + 22;
/// Test builds answer the keyboard hook calls (and remove the hook with
/// `PHITPUP_E2E_DROP_HOOK` on F23) for `cargo xtask e2e resume`.
const WM_HOOK_CALLS: u32 = WM_APP + 20;
/// {6FE69556-704A-47A0-8F24-C28D936FDA47}: the display turned off, on or dim.
const GUID_CONSOLE_DISPLAY_STATE: windows_sys::core::GUID =
    windows_sys::core::GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
/// Session changes after which the keyboard is the user's again.
const UNLOCKED: [u32; 3] = [WTS_SESSION_UNLOCK, WTS_SESSION_LOGON, WTS_CONSOLE_CONNECT];
const DROP_KEY: u32 = 0x86;
const WM_DROP_HOOK: u32 = WM_APP + 21;
const OLD_MS: u32 = 1 << 30; // older times count as this old: `as i32` holds

/// `GetTickCount` times of the last hooked key, Raw Input key and re-hook;
/// the display (0 off, 1 on, 2 dim); test builds: window and hook calls.
static HOOK_KEY: AtomicU32 = AtomicU32::new(0);
static RAW_KEY: AtomicU32 = AtomicU32::new(0);
static REARMED: AtomicU32 = AtomicU32::new(0);
static DISPLAY: AtomicU32 = AtomicU32::new(1);
static WINDOW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
/// The hidden window, for [`typing`], and when it last asked.
static OWNER: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static FRONT: AtomicU32 = AtomicU32::new(0);
static HOOK_CALLS: AtomicU32 = AtomicU32::new(0);

/// What the watchdog looks at, in `GetTickCount` ms (`input`: any kind).
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub now: u32,
    pub input: u32,
    pub raw_key: u32,
    pub hook_key: u32,
    pub rearmed: u32,
}

/// `a` is more than `ms` after `b` (tick counts wrap; see [`OLD_MS`]).
fn later(a: u32, b: u32, ms: u32) -> bool {
    a.wrapping_sub(b) as i32 > ms as i32
}

/// Whether the keyboard hook looks removed: input reached Windows, a real
/// keyboard key among it, well after the hook last ran, and after the last
/// re-hook (keys lost before that are not counted twice).
pub fn evicted(s: Seen) -> bool {
    let t = |t: u32| match s.now.wrapping_sub(t) {
        d if d > OLD_MS => s.now.wrapping_sub(OLD_MS),
        _ => t,
    };
    let (input, raw, hook, rearmed) = (t(s.input), t(s.raw_key), t(s.hook_key), t(s.rearmed));
    later(input, hook, GRACE_MS)
        && later(raw, hook, GRACE_MS)
        && later(raw, rearmed, 0)
        && later(s.now, rearmed, SPACING_MS - 1)
}

fn now() -> u32 {
    // SAFETY: plain query.
    unsafe { GetTickCount() }
}

/// Called first by the keyboard hook. Stores the time by its own clock (a
/// key's time is whatever an injecting app chose); test builds count keys.
pub fn key_seen(vk: u32, down: bool) {
    HOOK_KEY.store(now(), Ordering::Relaxed);
    if cfg!(debug_assertions) {
        HOOK_CALLS.fetch_add(1, Ordering::Relaxed);
        let window = WINDOW.load(Ordering::Relaxed);
        if down && vk == DROP_KEY && !window.is_null() {
            // SAFETY: a plain post to this thread's own window.
            unsafe { PostMessageW(window, WM_DROP_HOOK, 0, 0) };
        }
    }
}

/// Called by the keyboard hook for a letter typed into a text box: sees to it
/// that PhitPup's hook is asked before other programs' (`hook::to_front`),
/// once the hook has returned.
pub fn typing() {
    let t = now();
    if t.wrapping_sub(FRONT.load(Ordering::Relaxed)) < FRONT_MS {
        return;
    }
    let window = OWNER.load(Ordering::Relaxed);
    if !window.is_null() {
        FRONT.store(t, Ordering::Relaxed);
        // SAFETY: a plain post to this thread's own window.
        unsafe { PostMessageW(window, WM_FRONT, 0, 0) };
    }
}

/// `PHITPUP_E2E_NO_REARM`: test builds never hook again (the e2e's control).
fn test_no_rearm() -> bool {
    cfg!(debug_assertions) && std::env::var_os("PHITPUP_E2E_NO_REARM").is_some()
}

/// Creates the hidden window and watchdog, on the thread with the hooks.
pub fn start() {
    let t = now();
    for at in [&HOOK_KEY, &RAW_KEY, &REARMED] {
        at.store(t, Ordering::Relaxed);
    }
    let class: Vec<u16> = "PhitPupPower".encode_utf16().chain([0]).collect();
    let null = std::ptr::null_mut();
    // SAFETY: the class name is NUL-terminated and outlives the calls; an
    // all-zero WNDCLASSW is valid; the window lives as long as the process.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        // Top-level (not message-only), so that broadcasts reach it.
        let (ex, name) = (WS_EX_TOOLWINDOW, class.as_ptr());
        let hwnd = CreateWindowExW(
            ex, name, name, WS_POPUP, 0, 0, 0, 0, null, null, instance, null,
        );
        if cfg!(debug_assertions) && std::env::var_os("PHITPUP_E2E_DROP_HOOK").is_some() {
            WINDOW.store(hwnd, Ordering::Relaxed);
        }
        if hwnd.is_null() {
            debug!("no power window: the hook is not watched");
            return;
        }
        OWNER.store(hwnd, Ordering::Relaxed);
        RegisterSuspendResumeNotification(hwnd, DEVICE_NOTIFY_WINDOW_HANDLE);
        RegisterPowerSettingNotification(
            hwnd,
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let keyboard = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 6,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        RegisterRawInputDevices(&keyboard, 1, size_of::<RAWINPUTDEVICE>() as u32);
        SetTimer(hwnd, 1, WATCHDOG_MS, None);
    }
}

/// Re-checks the tray icon; hooks again once per [`SPACING_MS`], or at once
/// after a failure (then no hook is in).
fn rearm(why: &str) {
    crate::tray::recheck_icon();
    let t = now();
    if t.wrapping_sub(REARMED.load(Ordering::Relaxed)) < SPACING_MS {
        return;
    }
    REARMED.store(t, Ordering::Relaxed);
    if test_no_rearm() {
        debug!("test build: not hooking again ({why})");
        return;
    }
    if let Err(e) = crate::hook::rearm() {
        REARMED.store(t.wrapping_sub(SPACING_MS), Ordering::Relaxed);
        debug!("could not hook again ({why}): {e}");
    } else {
        debug!("keyboard hook re-armed: {why}");
    }
    crate::hook::reset("the hook was put back");
}

/// The lock screen or an administrator window has the keyboard.
fn blind() -> bool {
    // SAFETY: plain query.
    unsafe { GetForegroundWindow() }.is_null() || crate::layout::foreground_is_elevated()
}

fn watchdog() {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: an initialised struct.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return;
    }
    let seen = Seen {
        now: now(),
        input: info.dwTime,
        raw_key: RAW_KEY.load(Ordering::Relaxed),
        hook_key: HOOK_KEY.load(Ordering::Relaxed),
        rearmed: REARMED.load(Ordering::Relaxed),
    };
    if evicted(seen) && !blind() {
        rearm("keys reached Windows but not the hook");
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => watchdog(),
        WM_FRONT if !test_no_rearm() => crate::hook::to_front(),
        WM_INPUT => {
            // SAFETY: plain query of the message being handled.
            RAW_KEY.store(unsafe { GetMessageTime() } as u32, Ordering::Relaxed);
        }
        WM_POWERBROADCAST => match wparam as u32 {
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => rearm("resumed from sleep"),
            PBT_POWERSETTINGCHANGE if lparam != 0 => {
                // SAFETY: for PBT_POWERSETTINGCHANGE, lparam points to the setting.
                let s = unsafe { &*(lparam as *const POWERBROADCAST_SETTING) };
                // The only setting registered; data1 is enough to be sure.
                let display = s.PowerSetting.data1 == GUID_CONSOLE_DISPLAY_STATE.data1;
                // Off to on only: dim to on is a key waking the screen.
                let was = display.then(|| DISPLAY.swap(s.Data[0].into(), Ordering::Relaxed));
                if was == Some(0) && s.Data[0] == 1 {
                    rearm("the display turned on");
                }
            }
            _ => {}
        },
        WM_WTSSESSION_CHANGE if UNLOCKED.contains(&(wparam as u32)) => rearm("unlocked"),
        WM_DISPLAYCHANGE => rearm("the display changed"),
        WM_HOOK_CALLS if cfg!(debug_assertions) => {
            return HOOK_CALLS.load(Ordering::Relaxed) as LRESULT;
        }
        WM_DROP_HOOK if cfg!(debug_assertions) => {
            // SAFETY: the hook handle stays stored, as when Windows removes it.
            unsafe { UnhookWindowsHookEx(crate::hook::KEYBOARD.load(Ordering::Relaxed)) };
            debug!("test build: removed the keyboard hook without a word");
        }
        _ => {}
    }
    // SAFETY: default handling (WM_INPUT needs it to free its data).
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Offsets from `base`: now, input, Raw Input key, hook key, re-hook.
    fn evicted_at(base: u32, [now, input, raw, hook, rearmed]: [i64; 5]) -> bool {
        let t = |d: i64| base.wrapping_add(d as u32);
        evicted(Seen {
            now: t(now),
            input: t(input),
            raw_key: t(raw),
            hook_key: t(hook),
            rearmed: t(rearmed),
        })
    }

    const T: u32 = 1_000_000;

    #[test]
    fn watchdog_leaves_an_idle_pc_alone() {
        // No input for an hour.
        assert!(!evicted_at(T, [3_600_000, 0, 0, 0, -60_000]));
        // Touch, pen or a gesture moved the input time; no keyboard key came.
        assert!(!evicted_at(T, [10_000, 9_000, 0, 0, -60_000]));
    }

    #[test]
    fn watchdog_leaves_typing_alone() {
        // The hook saw every key, at or a moment before Raw Input did.
        assert!(!evicted_at(T, [500, 400, 400, 400, -60_000]));
        assert!(!evicted_at(T, [500, 450, 450, 100, -60_000]));
    }

    #[test]
    fn watchdog_rearms_an_evicted_hook() {
        // Keys for a second; the hook last ran ten seconds ago.
        assert!(evicted_at(T, [11_000, 10_900, 10_900, 0, -60_000]));
        // Across the 49.7-day wrap of the tick count.
        assert!(evicted_at(u32::MAX, [9_000, 8_000, 8_000, 0, -60_000]));
        // No key and no re-hook for 25 days, past the 24.8 days of `as i32`.
        let d25 = 25 * 86_400_000;
        assert!(evicted_at(T, [d25, d25 - 100, d25 - 100, 0, 0]));
        assert!(!evicted_at(T, [d25, 0, 0, 0, 0]));
    }

    #[test]
    fn watchdog_rearms_once_after_resume() {
        // Put back on resume at 0: keys lost before that do not count again.
        assert!(!evicted_at(T, [500, -100, -100, -10_000, 0]));
        // Keys after the re-hook reach the hook: fine.
        assert!(!evicted_at(T, [3_000, 2_900, 2_900, 2_900, 0]));
        // Missed again after it: hooked once more, but not within the spacing.
        assert!(!evicted_at(T, [1_500, 1_400, 1_400, -100, 0]));
        assert!(evicted_at(T, [2_500, 2_400, 2_400, -100, 0]));
    }
}
