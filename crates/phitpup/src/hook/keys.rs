//! One key going down: what it does to the word being typed, when a fix fires, and which keys are swallowed.

use super::*;

/// Returns true to swallow the key.
pub(super) fn key_down(k: &KBDLLHOOKSTRUCT) -> bool {
    let Some(app) = APP.get() else { return false };
    let vk = k.vkCode as u16;

    // SAFETY: plain query.
    let fg = unsafe { GetForegroundWindow() };
    if LAST_FOREGROUND.swap(fg as isize, Ordering::Relaxed) != fg as isize {
        reset("switched to another window");
    }

    let gate = context::gate(app, fg);
    {
        let mut last = LAST_GATE.lock().unwrap();
        if *last != gate {
            match gate {
                Gate::On => debug!("on"),
                Gate::Quiet(why) => debug!("bubble off: {why}"),
                Gate::Off(why) => debug!("off: {why}"),
            }
            *last = gate;
        }
    }
    if let Gate::Off(why) = gate {
        if vk == VK_CAPITAL {
            CAPS.fetch_xor(true, Ordering::Relaxed);
        }
        reset(why);
        return false;
    }
    let quiet = matches!(gate, Gate::Quiet(_));

    let shift = down(VK_SHIFT);
    let ctrl = down(VK_CONTROL);
    let alt = down(VK_MENU);
    let win = down(VK_LWIN) || down(VK_RWIN);
    let (hotkey, accept) = {
        let c = app.config.lock().unwrap();
        (c.hotkey, c.accept_key)
    };
    let escape = !ctrl && !alt && !win && vk == VK_ESCAPE;
    let accepting = !win && accept.matches(vk, ctrl, shift, alt);

    // Only while the bubble is on screen: a suggestion not drawn (yet, or
    // at all, as in a game) must not cost the app its Tab or Esc.
    if (escape || accepting)
        && takes_key(
            app.suggestion.lock().unwrap().is_some(),
            bubble::on_screen(),
        )
    {
        let shown = app.suggestion.lock().unwrap().take();
        if let Some(s) = shown {
            post(app, WM_BUBBLE);
            if escape {
                DISMISSED.store(true, Ordering::Relaxed);
                *ESCAPED.lock().unwrap() = Some(s.word.to_lowercase());
                if shift {
                    debug!("Shift+Esc: the word will not be suggested again");
                    if app.config.lock().unwrap().ignore(&s.word) {
                        post(app, WM_SAVE);
                    }
                } else {
                    debug!("Esc: suggestion dismissed");
                    let mut c = app.config.lock().unwrap();
                    if c.learn && c.dismiss(&s.word) {
                        if c.ignore_words.contains(&s.word.to_lowercase()) {
                            debug!("Esc for the third time: the word will not be suggested again");
                        }
                        post(app, WM_SAVE);
                    }
                }
                return true;
            }
            let edit = app.fixer.lock().unwrap().accept(&s);
            if let Some(edit) = edit {
                // Counted only once the fix is really made.
                let layout = s.kind == Kind::Layout;
                if app.config.lock().unwrap().accepted(&s.word, layout) {
                    post(app, WM_SAVE);
                }
                *app.accepted.lock().unwrap() = Some(edit);
                post(app, WM_ACCEPT);
                return true;
            }
            debug!("accept key: the suggestion was out of date; the key passed through");
        }
    }

    // The word the bubble offers to fix, as Space or Enter ends it.
    let plain = !ctrl && !alt && !win;
    let offered = if plain && matches!(vk, VK_SPACE | VK_RETURN) {
        app.suggestion.lock().unwrap().clone()
    } else {
        None
    };
    // Fixing on its own types into the app, so only where there is a box
    // for typing in (not in a game).
    let field = context::typing_field(fg);
    // A word whose fix the user always takes (learn_auto).
    let learned_fix = field
        && offered.as_ref().is_some_and(|s| {
            s.kind == Kind::Layout
                && (app.config.lock().unwrap().auto_words).contains(&s.word.to_lowercase())
        });
    let auto = app.mode() == Mode::Auto && field;

    if let Some(sep) = auto_trigger(vk, plain, shift, quiet, auto, learned_fix) {
        let edit = {
            let config = app.config.lock().unwrap().clone();
            let mut learned = config.learned_words.clone();
            learned.extend(config.auto_words.iter().cloned());
            // Esc on this word: keep it as typed.
            let escaped = ESCAPED.lock().unwrap().take();
            let skip = |w: &str| {
                escaped.as_deref() == Some(w.to_lowercase().as_str())
                    || config.leaves_alone(w)
                    || (!auto && !config.auto_words.contains(&w.to_lowercase()))
            };
            let mut fixer = app.fixer.lock().unwrap();
            (fixer.spelling, fixer.typos, fixer.slips) =
                (config.spelling, config.typos, config.slips);
            fixer.auto(&app.detector, sep, skip, &learned)
        };
        set_suggestion(app, None);
        DISMISSED.store(false, Ordering::Relaxed);
        if let Some(edit) = edit {
            let key = if vk == VK_RETURN { "Enter" } else { "Space" };
            if learned_fix && !auto {
                debug!("{key}: a word whose fix is always taken is fixed on its own");
            } else {
                debug!("{key}: the word is fixed automatically");
            }
            // Either way, say so with a small "Fixed · TH" by the caret
            // (wParam 1), so nothing changes behind the person's back.
            *app.accepted.lock().unwrap() = Some(edit);
            // SAFETY: posting to the worker thread's queue.
            unsafe { PostThreadMessageW(app.worker, WM_ACCEPT, 1, 0) };
            return true;
        }
        typed_past(app, offered.as_ref());
        if vk == VK_RETURN {
            reset("Enter");
        }
        return false; // Space was recorded by the fixer; Enter reset it
    }
    typed_past(app, offered.as_ref());

    if !win
        && hotkey.matches(vk, ctrl, shift, alt)
        && takes_hotkey(field, !app.fixer.lock().unwrap().is_empty())
    {
        debug!(
            "hotkey caught ({} chars remembered)",
            app.fixer.lock().unwrap().text().chars().count()
        );
        set_suggestion(app, None);
        post(app, WM_FIX);
        return true;
    }

    // With ~ as Windows' switch key, it types nothing: it switches the
    // language, and the word ends there.
    if vk == VK_OEM_3 && plain && !shift && crate::switch_key::grave() {
        reset("switched the language with ~");
        return false;
    }

    match vk {
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU
        | VK_LMENU | VK_RMENU | VK_LWIN | VK_RWIN => {}
        VK_CAPITAL => {
            CAPS.fetch_xor(true, Ordering::Relaxed);
        }
        VK_BACK if !ctrl && !alt && !win => {
            app.fixer.lock().unwrap().backspace();
            refresh(app, quiet);
        }
        // A character sent as Unicode (IMEs, automation, on-screen keyboards).
        VK_PACKET => match char::from_u32(k.scanCode) {
            Some(c) if !c.is_control() => {
                app.fixer.lock().unwrap().typed(c.encode_utf8(&mut [0; 4]));
                refresh(app, quiet);
            }
            _ => reset("control character"),
        },
        // Shortcuts (and AltGr) do not type into the buffer we mirror.
        _ if ctrl || alt || win => reset("shortcut key"),
        _ => {
            let text = translate(k.vkCode, k.scanCode, shift);
            if text.is_empty() {
                reset("a key that moves the caret or types nothing (arrows, Enter, Tab…)");
            } else if !quiet && auto && midword(app, &text) {
                return true;
            } else {
                if field {
                    crate::power::typing();
                }
                app.fixer.lock().unwrap().typed(&text);
                refresh(app, quiet);
            }
        }
    }
    false
}

/// Whether the accept key or Esc is PhitPup's: only when there is a
/// suggestion and the person can see it.
pub(super) fn takes_key(suggestion: bool, on_screen: bool) -> bool {
    suggestion && on_screen
}

/// Whether the hotkey is PhitPup's: only where the person is typing, in a
/// box for typing in or, in an app that does not say it has one, with a word
/// just typed.
pub(super) fn takes_hotkey(field: bool, typed: bool) -> bool {
    field || typed
}

/// Separator that triggers automatic fixing on key press, if any.
/// Space fixes in Auto mode or for a learned auto-word; plain Enter
/// (never Shift+Enter) fixes in Auto mode only.
pub(super) fn auto_trigger(
    vk: u16,
    plain: bool,
    shift: bool,
    quiet: bool,
    auto: bool,
    learned_fix: bool,
) -> Option<&'static str> {
    if !plain || quiet {
        return None;
    }
    if vk == VK_SPACE && (auto || learned_fix) {
        Some(" ")
    } else if vk == VK_RETURN && !shift && auto {
        Some("\n")
    } else {
        None
    }
}

/// Auto mode: `text` was just typed. If the word with it is surely in the
/// wrong layout, fixes it now and switches the language for the rest of it;
/// true means the key is swallowed (the fix types its character).
fn midword(app: &App, text: &str) -> bool {
    let config = app.config.lock().unwrap();
    if !config.switch_midword {
        return false;
    }
    // A word the user keeps as typed, or one that starts like it (only
    // its start has been typed so far).
    let escaped = ESCAPED.lock().unwrap().clone();
    let skip = |w: &str| {
        let w = w.to_lowercase();
        escaped
            .as_deref()
            .is_some_and(|e| e.starts_with(&w) || w.starts_with(e))
            || config.leaves_alone(&w)
            || config
                .ignore_words
                .iter()
                .chain(&config.own_words)
                .any(|i| i.starts_with(&w) || (i.chars().count() >= 4 && w.starts_with(i.as_str())))
    };
    let edit = app
        .fixer
        .lock()
        .unwrap()
        .auto_midword(&app.detector, text, skip);
    drop(config);
    let Some(edit) = edit else { return false };
    debug!("partway through a word: fixed and switched the language");
    let hkl = match edit.switch_to {
        phitpup_core::model::Lang::Thai => app.thai,
        phitpup_core::model::Lang::English => app.english,
    };
    *SWITCHING.lock().unwrap() = Some((hkl, std::time::Instant::now()));
    set_suggestion(app, None);
    DISMISSED.store(false, Ordering::Relaxed);
    *app.accepted.lock().unwrap() = Some(edit);
    // SAFETY: posting to the worker thread's queue; wParam 1 shows the
    // small "Fixed" note, as for a fix on Space.
    unsafe { PostThreadMessageW(app.worker, WM_ACCEPT, 1, 0) };
    true
}

/// The layout the next key is read in: the foreground window's, or the one
/// just switched to while the app catches up.
fn reading_layout() -> isize {
    let now = layout::foreground();
    let mut s = SWITCHING.lock().unwrap();
    match *s {
        Some((hkl, at)) if hkl != now && at.elapsed() < SWITCH_GRACE => hkl,
        _ => {
            *s = None;
            now
        }
    }
}

/// The user ended the word `offered` was for without taking its fix: with
/// `learn_own`, count it towards their own words.
fn typed_past(app: &App, offered: Option<&phitpup_core::Suggestion>) {
    let Some(s) = offered else { return };
    let mut c = app.config.lock().unwrap();
    if c.passed(&s.word) {
        if c.leaves_alone(&s.word) {
            debug!("a word typed on past often is now one of the user's own");
        }
        post(app, WM_SAVE);
    }
}

/// What the key types in the foreground window's current layout.
fn translate(vk: u32, scan: u32, shift: bool) -> String {
    let mut state = [0u8; 256];
    if shift {
        state[VK_SHIFT as usize] = 0x80;
    }
    if CAPS.load(Ordering::Relaxed) {
        state[VK_CAPITAL as usize] = 0x01;
    }
    let mut buf = [0u16; 8];
    // SAFETY: plain buffers; NO_STATE_CHANGE keeps dead-key state intact.
    let n = unsafe {
        ToUnicodeEx(
            vk,
            scan,
            state.as_ptr(),
            buf.as_mut_ptr(),
            8,
            NO_STATE_CHANGE,
            reading_layout() as _,
        )
    };
    if n <= 0 {
        return String::new();
    }
    let text = String::from_utf16_lossy(&buf[..n as usize]);
    if text.chars().any(char::is_control) {
        String::new()
    } else {
        text
    }
}
