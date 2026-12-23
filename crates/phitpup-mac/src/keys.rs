//! What each key does: it is remembered as part of the word, or it fixes one.

use std::sync::{Mutex, OnceLock};

use phitpup_core::fix::Edit;
use phitpup_core::model::Lang;
use phitpup_core::{Detector, Fixer, Layout};

use crate::sys::{self, Event, Key};

struct App {
    detector: Detector,
    fixer: Mutex<Fixer>,
    /// The language to go on in, once the fix is on its way.
    next: Mutex<Option<Lang>>,
    auto: bool,
}

static APP: OnceLock<App> = OnceLock::new();

/// Fixes words until the program is stopped.
pub fn run(auto: bool) -> Result<(), String> {
    if !sys::allowed() {
        return Err("not allowed yet: System Settings > Privacy & Security > Accessibility".into());
    }
    APP.get_or_init(|| App {
        // The Mac's Thai keyboard is taken to be Kedmanee as on Windows.
        // To do: read the two keyboards that are turned on (UCKeyTranslate).
        detector: Detector::new(&Layout::us_qwerty(), &Layout::kedmanee()),
        fixer: Mutex::new(Fixer::new()),
        next: Mutex::new(None),
        auto,
    });
    eprintln!("[phitpup] ready (auto: {auto})");
    sys::watch(on_event, after_event)
}

fn after_event() {
    let next = APP.get().and_then(|app| app.next.lock().unwrap().take());
    if let Some(lang) = next.filter(|lang| !sys::switch_to(*lang)) {
        eprintln!("[phitpup] no {lang:?} keyboard is turned on");
    }
}

/// What to do with a key.
#[derive(Debug, PartialEq, Eq)]
enum Do {
    /// Nothing: the app gets it.
    Pass,
    /// The app does not get it; this happens instead.
    Fix(Edit),
}

extern "C" fn on_event(
    proxy: *mut std::ffi::c_void,
    kind: u32,
    event: Event,
    _user: *mut std::ffi::c_void,
) -> Event {
    match kind {
        sys::KEY_DOWN => {}
        sys::TAP_TIMED_OUT | sys::TAP_OFF => {
            sys::watch_again();
            return event;
        }
        _ => {
            // A click: the caret may be anywhere now.
            if let Some(app) = APP.get() {
                app.fixer.lock().unwrap().reset();
            }
            return event;
        }
    }
    let key = Key::of(event);
    let Some(app) = APP.get() else {
        return event;
    };
    if sys::secure_input() {
        app.fixer.lock().unwrap().reset();
        return event;
    }
    match key_down(
        &mut app.fixer.lock().unwrap(),
        &app.detector,
        app.auto,
        &key,
    ) {
        Do::Pass => event,
        Do::Fix(edit) => {
            // Counts only, never the text.
            eprintln!(
                "[phitpup] fixed: erase {}, type {}, go on in {:?}",
                edit.delete,
                edit.insert.chars().count(),
                edit.switch_to
            );
            sys::replace(proxy, edit.delete, &edit.insert);
            *app.next.lock().unwrap() = Some(edit.switch_to);
            std::ptr::null_mut()
        }
    }
}

fn key_down(fixer: &mut Fixer, detector: &Detector, auto: bool, key: &Key) -> Do {
    let held = key.flags & (sys::SHIFT | sys::CONTROL | sys::OPTION | sys::COMMAND);
    if key.code == sys::DELETE {
        match held {
            0 => fixer.backspace(),
            sys::SHIFT => {
                // With nothing to fix it stays a plain Delete.
                return fixer.hotkey(detector).map_or(Do::Pass, Do::Fix);
            }
            _ => fixer.reset(),
        }
        return Do::Pass;
    }
    if held & (sys::CONTROL | sys::COMMAND) != 0 {
        fixer.reset();
        return Do::Pass;
    }
    if auto && key.code == sys::SPACE && held == 0 {
        // The fixer notes the space itself.
        return fixer
            .auto(detector, " ", |_| false, &[])
            .map_or(Do::Pass, Do::Fix);
    }
    // Arrows and function keys "type" private characters.
    let types = |c: char| !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c);
    if !key.text.is_empty() && key.text.chars().all(types) {
        fixer.typed(&key.text);
    } else {
        fixer.reset();
    }
    Do::Pass
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: u16, flags: u64, text: &str) -> Key {
        Key {
            code,
            flags,
            text: text.into(),
        }
    }

    #[test]
    fn a_word_is_fixed_and_put_back() {
        let d = Detector::new(&Layout::us_qwerty(), &Layout::kedmanee());
        let mut f = Fixer::new();
        let mut go = |k: Key| key_down(&mut f, &d, false, &k);
        for c in ["l", ";", "y", "l", "f", "u"] {
            assert_eq!(go(key(0, 0, c)), Do::Pass);
        }
        let Do::Fix(edit) = go(key(sys::DELETE, sys::SHIFT, "\u{7f}")) else {
            panic!("not fixed");
        };
        assert_eq!((edit.delete, edit.insert.as_str()), (6, "สวัสดี"));
        let Do::Fix(back) = go(key(sys::DELETE, sys::SHIFT, "\u{7f}")) else {
            panic!("not put back");
        };
        assert_eq!(back.insert, "l;ylfu");
        // An arrow key: what was typed is no longer before the caret.
        assert_eq!(go(key(123, 0, "\u{F702}")), Do::Pass);
        assert_eq!(go(key(sys::DELETE, sys::SHIFT, "\u{7f}")), Do::Pass);
    }
}
