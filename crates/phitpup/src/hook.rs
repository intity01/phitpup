//! Low-level keyboard and mouse hooks.
//!
//! The keyboard hook keeps [`Fixer`](phitpup_core::Fixer) in step with what
//! is typed before the caret and catches Shift+Backspace. It must return
//! quickly, so the fix itself runs on the worker thread.
//!
//! In suggest mode it also asks the fixer for a suggestion after every key,
//! and the accept key (Tab), Esc or Shift+Esc act on the bubble while one is
//! shown; a word hidden with Esc three times is not suggested again. Both shortcuts come from the settings. In auto mode, Space after
//! a word the detector is sure about is swallowed and the worker types the
//! fixed word and the space instead.
//!
//! After every key it keeps what the fixer learned from the user's
//! corrections (see [`learn`]). With `learn_auto` on, a word whose fix was
//! taken often is fixed on Space and the bubble says so; with `learn_own`
//! on, a word typed on past often is left alone.
//!
//! Where [`context::gate`] says PhitPup is off (password fields and the
//! like), keys pass untouched and nothing is remembered.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicPtr, AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ToUnicodeEx, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_ESCAPE,
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_OEM_3, VK_PACKET, VK_RCONTROL,
    VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, HC_ACTION, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WM_XBUTTONDOWN,
};

use phitpup_core::Kind;
use phitpup_core::config::Mode;
use phitpup_core::hotkey::DoubleTap;

use crate::context::{self, Gate};
use crate::{APP, App, WM_ACCEPT, WM_BUBBLE, WM_FIX, WM_PROBE, WM_SAVE, bubble, inject, layout};

mod keys;

use keys::*;

/// CapsLock as we last saw it; GetKeyState is stale for other threads' input.
static CAPS: AtomicBool = AtomicBool::new(false);
/// Foreground window at the last key; a change means the caret moved.
static LAST_FOREGROUND: AtomicIsize = AtomicIsize::new(0);
/// Esc dismissed the bubble; it stays away until the word ends.
static DISMISSED: AtomicBool = AtomicBool::new(false);
/// The gate at the last key, to log only its changes.
static LAST_GATE: std::sync::Mutex<Gate> = std::sync::Mutex::new(Gate::On);
/// The [`Fixer::epoch`](phitpup_core::Fixer::epoch) the worker was last
/// asked to look at the text before the caret for.
static PROBED: AtomicU64 = AtomicU64::new(u64::MAX);
/// For `double_shift`.
static SHIFT_TAPS: std::sync::Mutex<DoubleTap> = std::sync::Mutex::new(DoubleTap::new());
/// The layout a fix partway through a word just switched to, and when. The
/// app takes a moment to switch; the next keys are read in this layout
/// meanwhile, as the app will read them.
static SWITCHING: std::sync::Mutex<Option<(isize, std::time::Instant)>> =
    std::sync::Mutex::new(None);
/// The word Esc was pressed on: auto mode leaves it as typed when it ends.
static ESCAPED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// How long [`SWITCHING`] is believed over what the app says.
const SWITCH_GRACE: std::time::Duration = std::time::Duration::from_millis(600);

/// ToUnicodeEx: leave the keyboard state (dead keys) alone. Windows 10 1607+.
const NO_STATE_CHANGE: u32 = 0x4;

/// The installed hooks, so that [`rearm`] can take them out first.
pub static KEYBOARD: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static MOUSE: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

pub fn install() -> Result<(), String> {
    // SAFETY: the hook procedures are 'static functions, and this thread runs
    // a message loop for as long as the process lives.
    unsafe {
        CAPS.store(GetKeyState(VK_CAPITAL.into()) & 1 != 0, Ordering::Relaxed);
        let module = GetModuleHandleW(std::ptr::null());
        let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0);
        if kb.is_null() {
            return Err("could not install the keyboard hook".into());
        }
        KEYBOARD.store(kb, Ordering::Relaxed);
        let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0);
        if ms.is_null() {
            UnhookWindowsHookEx(KEYBOARD.swap(std::ptr::null_mut(), Ordering::Relaxed));
            return Err("could not install the mouse hook".into());
        }
        MOUSE.store(ms, Ordering::Relaxed);
    }
    Ok(())
}

/// Takes the hooks out, even if Windows already removed them, and puts
/// them back: never two of each. Only on the thread that called [`install`].
pub fn rearm() -> Result<(), String> {
    for hook in [&KEYBOARD, &MOUSE] {
        let old = hook.swap(std::ptr::null_mut(), Ordering::Relaxed);
        if !old.is_null() {
            // SAFETY: a handle from SetWindowsHookExW on this thread; fails
            // harmlessly if Windows removed the hook already.
            unsafe { UnhookWindowsHookEx(old) };
        }
    }
    install()
}

/// Hooks the keyboard again so that PhitPup is asked first: Windows asks the
/// newest hook first, so a program started later could take PhitPup's keys.
/// Unlike [`rearm`], what was typed is kept. Only on the thread that called
/// [`install`]; no key can arrive between the calls, as this thread has to
/// answer each one.
pub fn to_front() {
    // SAFETY: as in `install`; the old handle is one of ours, taken out only
    // once the new hook is in.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let new = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0);
        if new.is_null() {
            debug!("could not move the keyboard hook to the front");
            return;
        }
        let old = KEYBOARD.swap(new, Ordering::Relaxed);
        if !old.is_null() {
            UnhookWindowsHookEx(old);
        }
    }
}

fn down(vk: u16) -> bool {
    // SAFETY: plain key-state query.
    unsafe { GetAsyncKeyState(vk.into()) < 0 }
}

/// The bubble's keep button was clicked: like Shift+Esc, the word stays as
/// typed and is not suggested again. Runs on the worker thread.
pub fn keep_as_typed() {
    let Some(app) = APP.get() else { return };
    let Some(s) = app.suggestion.lock().unwrap().take() else {
        return;
    };
    DISMISSED.store(true, Ordering::Relaxed);
    debug!("keep button: the word will not be suggested again");
    if app.config.lock().unwrap().ignore(&s.word) {
        post(app, WM_SAVE);
    }
    post(app, WM_BUBBLE);
}

/// How often [`reset`] was called: it changes when the caret moves away, but
/// not when a key erases before it.
pub static MOVES: AtomicU64 = AtomicU64::new(0);

/// Forgets what was typed and hides the bubble.
pub fn reset(why: &str) {
    MOVES.fetch_add(1, Ordering::Relaxed);
    if let Some(app) = APP.get() {
        let mut fixer = app.fixer.lock().unwrap();
        if !fixer.is_empty() {
            debug!("forgot what was typed: {why}");
        }
        fixer.reset();
        drop(fixer);
        DISMISSED.store(false, Ordering::Relaxed);
        *ESCAPED.lock().unwrap() = None;
        set_suggestion(app, None);
        learn(app);
    }
}

/// Keeps what the fixer learned from the user's corrections, if learning is
/// on: an undone fix means leave that word alone; a hotkey fix the user kept
/// means fix that word without asking next time. Saved by the worker.
pub fn learn(app: &App) {
    let (learned, rejected) = {
        let mut f = app.fixer.lock().unwrap();
        (f.take_learned(), f.take_rejected())
    };
    if learned.is_none() && rejected.is_none() {
        return;
    }
    let mut c = app.config.lock().unwrap();
    let mut changed = false;
    if let Some(word) = &rejected
        && c.unauto(word)
    {
        debug!("a fix made on its own was undone: that word will be offered again");
        post(app, WM_SAVE);
        return;
    }
    if !c.learn {
        return;
    }
    if let Some(word) = rejected {
        debug!("a fix was undone: that word will be left alone");
        changed |= c.reject(&word);
    }
    if let Some(word) = learned {
        debug!("a hotkey fix was kept: that word will be fixed without asking");
        changed |= c.learn_word(&word);
    }
    if changed {
        post(app, WM_SAVE);
    }
}

fn post(app: &App, msg: u32) {
    // SAFETY: posting to the worker thread's queue.
    unsafe { PostThreadMessageW(app.worker, msg, 0, 0) };
}

/// Shows `s` in the bubble (or hides it), telling the worker only on change.
fn set_suggestion(app: &App, s: Option<phitpup_core::Suggestion>) {
    let mut current = app.suggestion.lock().unwrap();
    if *current != s {
        if current.is_none() && s.is_some() {
            debug!("a fix is offered");
        }
        *current = s;
        post(app, WM_BUBBLE);
    }
}

/// The worker found that the text typed since the caret moved continues a
/// word that was already there: take back a suggestion made for it alone.
pub fn recheck(app: &App) {
    refresh(app, false);
}

/// Asks the fixer whether the word being typed needs fixing.
fn refresh(app: &App, quiet: bool) {
    if quiet || app.mode() == Mode::Manual {
        return;
    }
    // The first key typed somewhere new: have the worker see whether it
    // lands inside a word that is already there.
    let (epoch, typing) = {
        let f = app.fixer.lock().unwrap();
        (f.epoch(), !f.is_empty())
    };
    if typing && PROBED.swap(epoch, Ordering::Relaxed) != epoch {
        post(app, WM_PROBE);
    }
    let config = app.config.lock().unwrap().clone();
    let mut fixer = app.fixer.lock().unwrap();
    (fixer.spelling, fixer.typos, fixer.slips) = (config.spelling, config.typos, config.slips);
    let s = fixer
        .suggestion(&app.detector, &config.learned_words)
        .filter(|s| !config.leaves_alone(&s.word));
    drop(fixer);
    if s.is_none() {
        DISMISSED.store(false, Ordering::Relaxed);
    }
    set_suggestion(app, s.filter(|_| !DISMISSED.load(Ordering::Relaxed)));
}

unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let k = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        crate::power::key_seen(k.vkCode, down);
    }
    if code == HC_ACTION as i32 && down {
        // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let k = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != inject::TAG {
            SHIFT_TAPS
                .lock()
                .unwrap()
                .key_down(is_shift(k.vkCode), k.time);
            let swallow = key_down(k);
            if let Some(app) = APP.get() {
                learn(app);
            }
            if swallow {
                return 1;
            }
        }
    } else if code == HC_ACTION as i32 && matches!(wparam as u32, WM_KEYUP | WM_SYSKEYUP) {
        // SAFETY: for HC_ACTION, lparam points to a KBDLLHOOKSTRUCT.
        let k = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let tapped = k.dwExtraInfo != inject::TAG
            && SHIFT_TAPS
                .lock()
                .unwrap()
                .key_up(is_shift(k.vkCode), k.time);
        if tapped {
            double_shift();
        }
    }
    // SAFETY: forwarding the unchanged arguments.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

fn is_shift(vk: u32) -> bool {
    matches!(vk as u16, VK_SHIFT | VK_LSHIFT | VK_RSHIFT)
}

/// Shift tapped twice: the same as the hotkey, if turned on. Unlike the
/// hotkey, it never falls back to a plain Backspace.
fn double_shift() {
    let Some(app) = APP.get() else { return };
    if !app.config.lock().unwrap().double_shift {
        return;
    }
    // SAFETY: plain query.
    let fg = unsafe { GetForegroundWindow() };
    if matches!(context::gate(app, fg), Gate::Off(_)) {
        return;
    }
    debug!("Shift tapped twice: fixing like the hotkey");
    set_suggestion(app, None);
    // SAFETY: posting to the worker thread's queue.
    unsafe { PostThreadMessageW(app.worker, WM_FIX, 1, 0) };
}

unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(
            wparam as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        // SAFETY: for HC_ACTION, lparam points to an MSLLHOOKSTRUCT.
        let m = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        // A click on the bubble's button must not forget the word it is for.
        if !bubble::under(m.pt.x, m.pt.y) {
            reset("mouse click"); // a click can move the caret anywhere
        }
    }
    // SAFETY: forwarding the unchanged arguments.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_and_esc_are_taken_only_while_the_bubble_shows() {
        assert!(takes_key(true, true));
        // Worked out but not drawn: a game, a page with no text box, or
        // keys pressed before the bubble appears.
        assert!(!takes_key(true, false));
        // Fading out after the word ended.
        assert!(!takes_key(false, true));
        assert!(!takes_key(false, false));
    }

    #[test]
    fn the_hotkey_is_taken_only_while_typing() {
        assert!(takes_hotkey(true, false)); // a selection, or the word at the caret
        assert!(takes_hotkey(true, true));
        // The app does not say it has a text box, but a word was typed.
        assert!(takes_hotkey(false, true));
        // Nobody is typing: the key is the app's.
        assert!(!takes_hotkey(false, false));
    }

    #[test]
    fn auto_trigger_matrix() {
        assert_eq!(
            auto_trigger(VK_SPACE, true, false, false, true, false),
            Some(" ")
        );
        assert_eq!(
            auto_trigger(VK_SPACE, true, true, false, true, false),
            Some(" ")
        );
        assert_eq!(
            auto_trigger(VK_SPACE, true, false, false, false, true),
            Some(" ")
        );
        assert_eq!(
            auto_trigger(VK_RETURN, true, false, false, true, false),
            Some("\n")
        );
        assert_eq!(
            auto_trigger(VK_RETURN, true, true, false, true, false),
            None
        );
        assert_eq!(
            auto_trigger(VK_RETURN, false, false, false, true, false),
            None
        );
        assert_eq!(
            auto_trigger(VK_RETURN, true, false, false, false, true),
            None
        );
        assert_eq!(
            auto_trigger(VK_RETURN, true, false, true, true, false),
            None
        );
        assert_eq!(
            auto_trigger(b'A' as u16, true, false, false, true, true),
            None
        );
    }
}
