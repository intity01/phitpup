//! What the worker does on a key: fix the last word, check a word as it is typed, accept or convert a selection.

use super::*;
use phitpup_core::fix;

/// `tapped`: asked for by tapping Shift twice, not by the hotkey.
pub(super) fn fix(owner: HWND, tapped: bool) {
    let app = APP.get().unwrap();
    if layout::foreground_is_elevated() {
        debug!("hotkey: the window in front runs as administrator; Windows blocks typing into it");
    }
    let edit = app.fixer.lock().unwrap().hotkey(&app.detector);
    hook::learn(app); // an undo right after a fix
    match edit {
        Some(e) => {
            let delete = erase_count(&e.erase);
            debug!(
                "hotkey: erase {} chars, type {} chars, switch to {:?}",
                delete,
                e.insert.chars().count(),
                e.switch_to
            );
            inject::replace(delete, &e.insert);
            switch_to(e.switch_to);
            settings::count_fix();
        }
        None => {
            debug!("hotkey: nothing typed since the caret moved; trying the selection");
            // Nothing to fix: Shift+Backspace behaves like Backspace.
            let backspace = app.config.lock().unwrap().hotkey.vk == VK_BACK && !tapped;
            if !convert_selection(owner) && !fix_at_caret() && backspace {
                debug!("hotkey: no selection either; sent a plain Backspace");
                inject::backspace();
            }
        }
    }
}

/// Typing started where the caret was put by a click or an arrow key.
/// Asks the app what comes right before it (a plain edit box by window
/// message, others through UI Automation): a letter of the same script
/// means a piece is being typed into a word that was already there,
/// which is not judged as a word. Apps that cannot say are treated as
/// before.
pub(super) fn probe() {
    let app = APP.get().unwrap();
    // Not asked for its caret here: it may be too busy with the key to say.
    let plain = edit::in_front();
    if !plain && bubble::automation(|a| a.reads_text()) != Some(true) {
        return;
    }
    // The key that woke us reaches the app after the hook returns, so
    // the app may need a moment before its text ends with what we saw.
    // It is given four tries, not counting those during which more was typed.
    let mut tries = 4;
    let mut last_keys = None;
    // Nor for ever: the worker has other things to do.
    for _ in 0..40 {
        if tries == 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
        let (epoch, keys, typed, shorter) = {
            let f = app.fixer.lock().unwrap();
            (f.epoch(), f.keys(), f.text(), f.shorter())
        };
        if typed.is_empty() || typed.chars().count() > 30 {
            return;
        }
        // A Backspace may still be on its way to the app.
        if shorter {
            if last_keys.replace(keys) == Some(keys) {
                tries -= 1;
            }
            continue;
        }
        let before = if plain {
            edit::Caret::focused().and_then(|c| c.char_before(&typed))
        } else {
            bubble::automation(|a| a.char_before(&typed)).flatten()
        };
        let Some(before) = before else {
            if app.fixer.lock().unwrap().keys() == keys {
                tries -= 1;
            }
            continue;
        };
        let mut f = app.fixer.lock().unwrap();
        if f.epoch() != epoch {
            return;
        }
        // More was typed while the app was asked, so its text may end with
        // `typed` further on: "l;yl" also ends with "l", and the y would
        // count as there before. Counted, not compared: the text is the same
        // again after a letter and a Backspace.
        if f.keys() != keys || f.text() != typed {
            continue;
        }
        let piece = f.text_before(before);
        drop(f);
        if piece {
            debug!("typing continues a word that was already there: not judged");
            hook::recheck(app);
        }
        return;
    }
}

/// The hotkey with nothing typed and nothing selected: if the caret
/// was put in or right after a word typed in the wrong layout, fixes
/// that word. Only a word the detector is sure about, so Shift+Backspace
/// stays a plain Backspace everywhere else. Needs an app that says what
/// text is around its caret: a plain edit box, or UI Automation.
fn fix_at_caret() -> bool {
    let app = APP.get().unwrap();
    // SAFETY: plain query.
    let fg = unsafe { GetForegroundWindow() };
    if context::gate(app, fg) != context::Gate::On {
        return false;
    }
    let plain = edit::Caret::focused().and_then(|c| c.word());
    let found = match &plain {
        Some(_) => None,
        None => bubble::automation(|a| a.word_at_caret()).flatten(),
    };
    let Some(text) = (plain.as_ref().map(|w| &w.text)).or(found.as_ref().map(|w| &w.text)) else {
        return false;
    };
    if app.config.lock().unwrap().leaves_alone(text) {
        return false;
    }
    let Some(v) = app.detector.judge(text).filter(|v| v.flip) else {
        debug!("hotkey: the word at the caret looks right as it is");
        return false;
    };
    let selected = match (&plain, &found) {
        (Some(w), _) => w.select(),
        (None, Some(w)) => w.select(),
        (None, None) => false,
    };
    if !selected {
        return false;
    }
    debug!(
        "hotkey: fixing the word at the caret ({} chars)",
        v.converted.chars().count()
    );
    inject::replace(0, &v.converted);
    switch_to(match v.direction {
        Direction::ToThai => Lang::Thai,
        Direction::ToEnglish => Lang::English,
    });
    settings::count_fix();
    true
}

/// Types the fix taken; `on_its_own` when nobody pressed a key for it.
pub(super) fn accept(on_its_own: bool) {
    bubble::hide();
    let app = APP.get().unwrap();
    // Taken out first: the hook takes this lock too and must not wait while
    // the field is asked what it holds.
    let edit = app.accepted.lock().unwrap().take();
    if let Some(e) = edit {
        let delete = erase_count(&e.erase);
        debug!(
            "accepted: erase {} chars, type {} chars, switch to {:?}",
            delete,
            e.insert.chars().count(),
            e.switch_to
        );
        inject::replace(delete, &e.insert);
        switch_to(e.switch_to);
        settings::count_fix();
        if on_its_own {
            crate::stamp::fixed(e.switch_to);
        }
    }
}

/// How many characters to erase for `erase`, which was typed right before
/// the caret. Fewer than typed when the field refused some Thai marks, as
/// Notepad keeps only one ำ of ทำำะรืเ ("meeting"): erasing by the keys
/// would take the space before the word too. Only then is the field asked
/// what it holds, a few times in case the last key is still on its way.
fn erase_count(erase: &str) -> usize {
    let typed = erase.chars().count();
    if !fix::may_be_refused(erase) {
        return typed;
    }
    let mut found = None;
    for attempt in 0..4 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(25));
        }
        let text = match edit::Caret::focused() {
            Some(c) => Some(c.text_before()),
            None => bubble::automation(|a| a.text_before(typed + 2)).flatten(),
        };
        let Some(text) = text else {
            return typed; // the field cannot say
        };
        found = fix::held(erase, &text);
        if found == Some(typed) {
            return typed;
        }
    }
    match found {
        Some(held) => {
            debug!("the field refused {} of the marks typed", typed - held);
            held
        }
        None => typed,
    }
}

pub(crate) fn switch_to(lang: Lang) {
    let app = APP.get().unwrap();
    let hkl = match lang {
        Lang::Thai => app.thai,
        Lang::English => app.english,
    };
    if layout::lang_of(layout::foreground()) != Some(lang) {
        crate::stamp::own_switch();
        layout::activate(hkl);
    }
}

/// Whether something is selected in the focused field, as far as it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selected {
    Yes,
    No,
    /// The field cannot say: only the copy tells.
    Unsure,
}

impl Selected {
    /// A plain edit box answers either way; through UI Automation only a
    /// selection that is there counts, as some apps say nothing is
    /// selected when it is.
    fn ask() -> Self {
        match edit::selected() {
            Some(true) => Selected::Yes,
            Some(false) => Selected::No,
            None if bubble::automation(|a| a.has_selection()) == Some(true) => Selected::Yes,
            None => Selected::Unsure,
        }
    }

    /// How long to wait for the copy to reach the clipboard; `None`: do not
    /// copy. A busy PC or a clipboard manager can take well over 250 ms,
    /// so a selection that is surely there is given longer. When it is not
    /// sure, a copy that never comes may only mean nothing is selected,
    /// and the hotkey then goes on to its plain Backspace.
    fn copy_wait(self) -> Option<Duration> {
        match self {
            Selected::Yes => Some(Duration::from_millis(2000)),
            Selected::Unsure => Some(Duration::from_millis(600)),
            Selected::No => None,
        }
    }

    /// When the copy did not come: whether the hotkey stops there. With a
    /// selection, fixing the one word at the caret or a Backspace would
    /// change the wrong text.
    fn stops_without_copy(self) -> bool {
        self == Selected::Yes
    }
}

/// Where the typing goes: the window in front and what the hook has seen
/// typed there. It changes when the person switches windows, clicks, moves
/// the caret or types, after which a selection may no longer be there.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    window: isize,
    moves: u64,
    epoch: u64,
    typed: String,
}

impl Place {
    fn now() -> Self {
        let fixer = APP.get().unwrap().fixer.lock().unwrap();
        Place {
            // SAFETY: plain query.
            window: unsafe { GetForegroundWindow() } as isize,
            moves: hook::MOVES.load(std::sync::atomic::Ordering::Relaxed),
            epoch: fixer.epoch(),
            typed: fixer.text(),
        }
    }

    /// Whether the caret is still at the spot it was at in `before`, though
    /// text before it may have been erased (Backspace held down).
    fn same_spot(&self, before: &Place) -> bool {
        (self.window, self.moves, &self.typed) == (before.window, before.moves, &before.typed)
    }
}

/// Copies the selection, converts it and types the result over it.
/// Returns false if nothing was selected; true once the selection was
/// dealt with, also when its copy never came or the person moved on
/// meanwhile, and it was left as it is.
fn convert_selection(owner: HWND) -> bool {
    let app = APP.get().unwrap();
    // Before anything that waits on another program.
    let place = Place::now();
    let selected = Selected::ask();
    let Some(timeout) = selected.copy_wait() else {
        // Not even a Backspace once the person has moved on.
        return !Place::now().same_spot(&place);
    };
    // Without a copy of what the clipboard holds it could not be put back.
    let Some(saved) = clipboard::snapshot(owner) else {
        debug!("selection: another program holds the clipboard; not copied");
        return selected.stops_without_copy() || !Place::now().same_spot(&place);
    };
    if Place::now() != place {
        debug!("selection: the person moved on; nothing copied");
        return true;
    }
    let before = clipboard::sequence();
    inject::release_shift();
    inject::copy();
    if !wait(timeout, || clipboard::sequence() != before) {
        if selected.stops_without_copy() {
            debug!(
                "selection: the copy did not come within {} ms; left it as it is",
                timeout.as_millis()
            );
            return true;
        }
        // Not even a Backspace once the person has moved on.
        return !Place::now().same_spot(&place);
    }
    let text = clipboard::text(owner);
    clipboard::restore(owner, &saved);
    if Place::now() != place {
        debug!("selection: the person moved on while it was copied; left it as it is");
        return true;
    }

    let spelling = app.config.lock().unwrap().spelling;
    let Some((direction, converted)) = text
        .as_deref()
        .and_then(|t| app.detector.selection_fix(t, spelling))
    else {
        debug!("selection: copied, but nothing in it to convert");
        return true;
    };
    debug!(
        "selection: typing {} chars over it",
        converted.chars().count()
    );
    inject::replace(0, &converted);
    settings::count_fix();
    // Only respelled: the text kept its language, so does the keyboard.
    if let Some(direction) = direction {
        switch_to(match direction {
            Direction::ToThai => Lang::Thai,
            Direction::ToEnglish => Lang::English,
        });
    }
    true
}

/// Polls `done` while still answering messages sent to this thread
/// (clipboard notifications must not block other apps).
fn wait(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if done() {
            return true;
        }
        // SAFETY: PM_NOREMOVE only runs pending sent messages.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_that_is_there_gets_a_longer_wait() {
        let wait = Selected::Yes.copy_wait().unwrap();
        assert!(wait >= Duration::from_secs(1), "{wait:?}");
        assert!(wait > Selected::Unsure.copy_wait().unwrap());
        assert!(Selected::Unsure.copy_wait().unwrap() > Duration::from_millis(250));
    }

    #[test]
    fn erasing_stays_at_the_spot_and_moving_leaves_it() {
        let before = Place {
            window: 1,
            moves: 5,
            epoch: 9,
            typed: String::new(),
        };
        let erased = Place {
            epoch: 10,
            ..before.clone()
        };
        assert!(erased.same_spot(&before));
        assert_ne!(erased, before); // a selection is gone, though
        for moved in [
            Place {
                window: 2,
                ..before.clone()
            },
            Place {
                moves: 6,
                ..before.clone()
            },
            Place {
                typed: "a".into(),
                ..before.clone()
            },
        ] {
            assert!(!moved.same_spot(&before));
        }
    }

    #[test]
    fn nothing_selected_skips_the_copy() {
        assert_eq!(Selected::No.copy_wait(), None);
    }

    #[test]
    fn a_slow_copy_of_a_selection_does_not_fall_back_to_one_word() {
        assert!(Selected::Yes.stops_without_copy());
        assert!(!Selected::Unsure.stops_without_copy());
        assert!(!Selected::No.stops_without_copy());
    }

    #[test]
    fn wait_gives_up_after_its_timeout() {
        let start = Instant::now();
        assert!(!wait(Duration::from_millis(30), || false));
        assert!(start.elapsed() >= Duration::from_millis(30));
        let mut calls = 0;
        assert!(wait(Duration::from_secs(5), || {
            calls += 1;
            calls == 3
        }));
    }
}
