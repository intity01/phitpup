//! What each key does: it is remembered as part of the word, it answers the
//! bubble, or it fixes a word. Nothing here waits for another program or for
//! PhitPup's own windows: the Mac holds every key back until this is done.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use phitpup_core::config::{Config, Mode};
use phitpup_core::fix::{Edit, Kind, Suggestion};
use phitpup_core::hotkey::DoubleTap;
use phitpup_core::model::Lang;
use phitpup_core::{Detector, Direction, Fixer, Layout};

use crate::sys::{self, Event, Key};
use crate::{ax, ui};

/// Whether PhitPup may act in the app in front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gate {
    #[default]
    On,
    /// No bubble and nothing on its own; the keys that fix still work.
    Quiet,
    /// Keys pass untouched and nothing is remembered.
    Off,
}

#[derive(Default)]
pub struct State {
    pub fixer: Fixer,
    pub config: Config,
    pub gate: Gate,
    /// Paused from the menu.
    pub paused: bool,
    /// What the bubble offers, or will in a moment.
    pub offer: Option<Suggestion>,
    /// The offer was hidden with Esc: nothing more until the word changes.
    dismissed: bool,
    /// The word it was hidden for, kept as typed when Space ends it.
    escaped: Option<String>,
    /// The word last taken with Tab, and how many times it had been left
    /// alone before: undone, the taking does not count.
    taken: Option<(String, usize)>,
    taps: DoubleTap,
    /// The settings changed and are to be written to the file.
    save: bool,
    /// The process the last key went to; 0 if macOS did not say.
    target: i32,
}

pub struct App {
    /// For the two keyboards in use; another one when they change.
    detector: Mutex<Arc<Detector>>,
    state: Mutex<State>,
}

static APP: OnceLock<App> = OnceLock::new();

/// Set while the bubble can be seen: only then are Tab and Esc PhitPup's.
pub static ON_SCREEN: AtomicBool = AtomicBool::new(false);

/// Whether macOS corrects words by itself, as last seen.
pub static MACOS_CORRECTS: AtomicBool = AtomicBool::new(false);

/// How much to erase for `typed`, a word and the space after it, when macOS
/// may have put another word there. `text` is what is before the caret.
fn held(typed: &str, text: &str) -> usize {
    let all = typed.chars().count();
    let word = typed.trim_end();
    let end = &typed[word.len()..];
    if text.ends_with(typed) || word.contains(char::is_whitespace) {
        return all;
    }
    // Not there yet if it does not end the same.
    let Some(rest) = text.strip_suffix(end) else {
        return all;
    };
    let there = rest
        .chars()
        .rev()
        .take_while(|c| !c.is_whitespace())
        .count();
    if there == 0 {
        all
    } else {
        there + end.chars().count()
    }
}

pub fn app() -> &'static App {
    APP.get_or_init(|| App {
        // Until the Mac says which keyboards it has.
        detector: Mutex::new(Arc::new(Detector::new(
            &Layout::us_qwerty(),
            &Layout::kedmanee(),
        ))),
        state: Mutex::new(State::default()),
    })
}

impl App {
    /// Hold it only for a moment, and never while asking another program.
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn detector(&self) -> Arc<Detector> {
        self.detector.lock().unwrap().clone()
    }

    /// The person types on these two from now on.
    pub fn keyboards(&self, english: &Layout, thai: &Layout) {
        let detector = Arc::new(Detector::new(english, thai));
        *self.detector.lock().unwrap() = detector;
        self.state().forget();
    }
}

/// What to do with a key.
#[derive(Debug, PartialEq, Eq)]
pub enum Do {
    /// Nothing: the app gets it.
    Pass,
    /// PhitPup's own: the app does not get it.
    Eat,
    /// The app gets this instead. `true`: nobody pressed a key for it.
    Fix(Edit, bool),
}

/// Watches the keys; returns only if macOS refuses to show them.
pub fn watch() -> Result<(), String> {
    sys::watch(on_event)
}

extern "C" fn on_event(
    proxy: *mut std::ffi::c_void,
    kind: u32,
    event: Event,
    _user: *mut std::ffi::c_void,
) -> Event {
    if matches!(kind, sys::TAP_TIMED_OUT | sys::TAP_OFF) {
        sys::watch_again();
        return event;
    }
    let app = app();
    let detector = app.detector();
    let mut s = app.state();
    let before = s.offer.clone();
    let mut done = Do::Pass;
    let mut selection = false;
    if sys::secure_input() {
        s.forget();
    } else {
        match kind {
            sys::KEY_DOWN => {
                let key = Key::of(event);
                s.goes_to(sys::target(event));
                done = s.key_down(&detector, &key, ON_SCREEN.load(Ordering::Relaxed));
                selection = done == Do::Pass && key.is_fix() && s.may_fix() && s.fixer.is_empty();
            }
            sys::FLAGS_CHANGED => done = s.flags(&detector, &Key::of(event), sys::now_ms()),
            // A click: the caret may be anywhere now.
            _ => s.forget(),
        }
    }
    s.learn();
    let save = std::mem::take(&mut s.save);
    let offer = s.offer.clone();
    let spelling = s.config.spelling;
    drop(s);

    // Nothing typed here yet, so the key is for what is selected, if anything.
    if selection
        && let Some(text) = ax::selected_text()
        && let Some((direction, insert)) = detector.selection_fix(&text, spelling)
    {
        let edit = Edit {
            erase: String::new(),
            insert,
            switch_to: match direction {
                Some(Direction::ToThai) => Lang::Thai,
                Some(Direction::ToEnglish) => Lang::English,
                // Only respelled: Thai, and it stays so.
                None => Lang::Thai,
            },
        };
        done = Do::Fix(edit, false);
    }
    if save {
        ui::later(ui::save);
    }
    if offer.is_some() || offer != before {
        ui::later(ui::offer_changed);
    }
    match done {
        Do::Pass => event,
        Do::Eat => std::ptr::null_mut(),
        Do::Fix(edit, on_its_own) => {
            // Counts only, never the text.
            eprintln!(
                "[phitpup] fixed: erase {}, type {}, go on in {:?}, process {}",
                edit.delete(),
                edit.insert.chars().count(),
                edit.switch_to,
                sys::target(event)
            );
            let mut delete = edit.delete();
            if MACOS_CORRECTS.load(Ordering::Relaxed)
                && edit.erase.ends_with(char::is_whitespace)
                && let Some(text) = ax::text_before(edit.erase.len() + 40)
            {
                delete = held(&edit.erase, &text);
            }
            sys::replace(proxy, delete, &edit.insert);
            ui::fixed(edit.switch_to, on_its_own);
            if kind == sys::FLAGS_CHANGED {
                return event;
            }
            std::ptr::null_mut()
        }
    }
}

impl State {
    fn may_fix(&self) -> bool {
        !self.paused && self.gate != Gate::Off
    }

    /// Whether to offer a word while it is typed.
    fn may_offer(&self) -> bool {
        !self.paused && self.gate == Gate::On && self.config.mode != Mode::Manual
    }

    /// The caret is, or may be, somewhere else.
    pub fn forget(&mut self) {
        self.fixer.reset();
        self.offer = None;
        self.dismissed = false;
        self.escaped = None;
    }

    /// The process the last key went to.
    pub fn target(&self) -> i32 {
        self.target
    }

    /// The next key goes to `process`.
    fn goes_to(&mut self, process: i32) {
        if process != self.target {
            self.forget();
            self.target = process;
        }
    }

    /// macOS says that `process` came to the front. On a busy Mac that comes
    /// after the first letters typed there, which are then kept.
    pub fn came_to_front(&mut self, process: i32) {
        if process == 0 || process != self.target {
            if !self.fixer.is_empty() {
                // Said without the text, to see that it is not mid-word.
                eprintln!("[phitpup] forgot a word: {process} in front");
            }
            self.forget();
        }
    }

    /// Looks again at the word before the caret.
    pub fn refresh(&mut self, detector: &Detector) {
        if !self.may_offer() {
            self.offer = None;
            return;
        }
        let c = &self.config;
        (self.fixer.spelling, self.fixer.typos, self.fixer.slips) = (c.spelling, c.typos, c.slips);
        let found = (self.fixer.suggestion(detector, &c.learned_words))
            .filter(|s| !c.leaves_alone(&s.word));
        if found.is_none() {
            self.dismissed = false;
        }
        self.offer = found.filter(|_| !self.dismissed);
    }

    /// Takes over what the fixer learned from the last key.
    fn learn(&mut self) {
        let (learned, rejected) = (self.fixer.take_learned(), self.fixer.take_rejected());
        // Not fixed again right away. After a space the word is done with,
        // and the next one is a new one.
        if let Some(word) = &rejected
            && !self.fixer.text().ends_with(char::is_whitespace)
        {
            self.dismissed = true;
            self.escaped = Some(word.clone());
        }
        let taken = (self.taken).take_if(|t| rejected.as_ref() == Some(&t.0));
        if let Some(word) = &rejected
            && self.config.unauto(word)
        {
            self.save = true;
            return;
        }
        if let Some((word, left)) = taken {
            let taken = &mut self.config.accepted_words;
            if let Some(at) = taken.iter().rposition(|w| *w == word) {
                taken.remove(at);
                self.save = true;
            }
            if self.config.learn {
                for _ in 0..left {
                    self.config.dismiss(&word);
                }
            }
        }
        if !self.config.learn {
            return;
        }
        self.save |= rejected.is_some_and(|w| self.config.dismiss(&w));
        self.save |= learned.is_some_and(|w| self.config.learn_word(&w));
    }

    /// Shift going down or up: tapped twice, it fixes the last word, if on.
    fn flags(&mut self, detector: &Detector, key: &Key, ms: u32) -> Do {
        if !matches!(key.code, sys::SHIFT_KEY | sys::RIGHT_SHIFT) {
            self.taps.key_down(false, ms);
            return Do::Pass;
        }
        if key.flags & sys::SHIFT != 0 {
            self.taps.key_down(true, ms);
            return Do::Pass;
        }
        if !self.taps.key_up(true, ms) || !self.config.double_shift || !self.may_fix() {
            return Do::Pass;
        }
        self.by_hand(detector)
    }

    fn by_hand(&mut self, detector: &Detector) -> Do {
        self.offer = None;
        match self.fixer.hotkey(detector) {
            Some(edit) => Do::Fix(edit, false),
            None => Do::Pass,
        }
    }

    pub fn key_down(&mut self, detector: &Detector, key: &Key, on_screen: bool) -> Do {
        self.taps.key_down(false, 0);
        if !self.may_fix() {
            self.forget();
            return Do::Pass;
        }
        let held = key.held();
        let shift = held == sys::SHIFT;
        if on_screen && let Some(offer) = self.offer.clone() {
            if key.code == sys::ESCAPE && (held == 0 || shift) {
                return self.escape(&offer, shift);
            }
            if key.code == sys::TAB && held == 0 {
                self.offer = None;
                if let Some(edit) = self.fixer.accept(&offer) {
                    let layout = offer.kind == Kind::Layout;
                    let word = offer.word.to_lowercase();
                    let left = self.config.dismissed_words.iter();
                    let left = left.filter(|w| **w == word).count();
                    self.taken = Some((word, left));
                    self.save |= self.config.accepted(&offer.word, layout);
                    return Do::Fix(edit, false);
                }
            }
        }
        if key.code == sys::DELETE {
            match held {
                0 => {
                    self.fixer.backspace();
                    self.refresh(detector);
                }
                // With nothing to fix it stays a plain Delete.
                sys::SHIFT => return self.by_hand(detector),
                _ => self.forget(),
            }
            return Do::Pass;
        }
        // Option types a letter on some keyboards, and moves the caret with
        // the arrows: either way it is not a key of the word.
        if held & !sys::SHIFT != 0 {
            self.forget();
            return Do::Pass;
        }
        let enter = matches!(key.code, sys::RETURN | sys::KEYPAD_ENTER);
        if held == 0 && (key.code == sys::SPACE || enter) {
            return self.word_ends(detector, enter);
        }
        if key.types() {
            if let Some(edit) = self.midword(detector, &key.text) {
                return Do::Fix(edit, true);
            }
            self.fixer.typed(&key.text);
            self.refresh(detector);
        } else {
            self.forget();
        }
        Do::Pass
    }

    /// Esc on the bubble: not this word, or with Shift never this word.
    fn escape(&mut self, offer: &Suggestion, never: bool) -> Do {
        self.offer = None;
        self.dismissed = true;
        self.escaped = Some(offer.word.to_lowercase());
        self.save |= if never {
            self.config.ignore(&offer.word)
        } else {
            self.config.learn && self.config.dismiss(&offer.word)
        };
        Do::Eat
    }

    /// Space or Enter after a word: in auto mode it is fixed now.
    fn word_ends(&mut self, detector: &Detector, enter: bool) -> Do {
        let offered = self.offer.take();
        let escaped = self.escaped.take();
        self.dismissed = false;
        let c = &self.config;
        let auto = c.mode == Mode::Auto && self.gate == Gate::On;
        let taken = |w: &str| c.auto_words.contains(&w.to_lowercase());
        let always = self.gate == Gate::On
            && !enter
            && (offered.as_ref()).is_some_and(|s| s.kind == Kind::Layout && taken(&s.word));
        let sep = if enter { "\n" } else { " " };
        if auto || always {
            let known: Vec<String> = [&c.learned_words[..], &c.auto_words].concat();
            let skip = |w: &str| {
                escaped.as_deref() == Some(w.to_lowercase().as_str())
                    || c.leaves_alone(w)
                    || !auto && !taken(w)
            };
            (self.fixer.spelling, self.fixer.typos) = (c.spelling, c.typos);
            if let Some(edit) = self.fixer.auto(detector, sep, skip, &known) {
                return Do::Fix(edit, true);
            }
        } else {
            self.fixer.typed(sep);
        }
        if let Some(s) = offered {
            self.save |= self.config.passed(&s.word);
        }
        if enter {
            self.forget();
        }
        Do::Pass
    }

    /// Auto mode, partway through a word that is surely in the wrong layout.
    fn midword(&mut self, detector: &Detector, text: &str) -> Option<Edit> {
        let c = &self.config;
        if c.mode != Mode::Auto || !c.switch_midword || self.gate != Gate::On {
            return None;
        }
        let escaped = self.escaped.as_deref();
        // A word kept as typed, or one that starts like it: only its start
        // has been typed so far.
        let skip = |w: &str| {
            let w = w.to_lowercase();
            escaped.is_some_and(|e| e.starts_with(&w) || w.starts_with(e))
                || (c.ignore_words.iter().chain(&c.own_words))
                    .any(|i| i.starts_with(&w) || i.chars().count() >= 4 && w.starts_with(&**i))
        };
        let edit = self.fixer.auto_midword(detector, text, skip)?;
        self.offer = None;
        Some(edit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELLO: &str = "l;ylfu";

    struct Typist {
        d: Detector,
        s: State,
        seen: bool,
    }

    impl Typist {
        fn new(mode: Mode) -> Typist {
            let mut s = State::default();
            s.config.mode = mode;
            Typist {
                d: Detector::new(&Layout::us_qwerty(), &Layout::kedmanee()),
                s,
                seen: true,
            }
        }

        fn key(&mut self, code: u16, flags: u64, text: &str) -> Do {
            let key = Key {
                code,
                flags,
                text: text.into(),
            };
            let done = self.s.key_down(&self.d, &key, self.seen);
            self.s.learn();
            done
        }

        fn types(&mut self, text: &str) {
            for c in text.chars() {
                assert_eq!(self.key(0, 0, &c.to_string()), Do::Pass);
            }
        }

        fn offers(&self) -> Option<&str> {
            self.s.offer.as_ref().map(|s| &*s.edit.insert)
        }
    }

    #[test]
    fn late_news_of_the_app_does_not_cut_the_word() {
        let mut t = Typist::new(Mode::Manual);
        t.s.goes_to(7);
        t.types("l;");
        t.s.came_to_front(7);
        t.types("ylfu");
        assert_eq!(t.s.fixer.text(), HELLO);
        // Another app: that word is not there.
        t.s.goes_to(8);
        assert!(t.s.fixer.is_empty());
        t.types("l;");
        t.s.came_to_front(9);
        assert!(t.s.fixer.is_empty());
    }

    #[test]
    fn erases_the_word_macos_put_there() {
        assert_eq!(held("muj ", "so muj "), 4);
        assert_eq!(held("muj ", "so much "), 5);
        assert_eq!(held("l;ylfu ", "L;ylfu "), 7);
        // The app has not got the space yet, or says nothing useful.
        assert_eq!(held("muj ", "so muj"), 4);
        assert_eq!(held("muj ", " "), 4);
        assert_eq!(held("a muj ", "a much "), 6);
    }

    #[test]
    fn undone_once_is_only_this_time() {
        let mut t = Typist::new(Mode::Auto);
        t.s.config.switch_midword = false;
        for undone in 1..=3 {
            t.types(HELLO);
            let space = t.key(sys::SPACE, 0, " ");
            assert_eq!(fixed(space).1, "สวัสดี ", "before undo {undone}");
            assert_eq!(fixed(t.key(sys::DELETE, sys::SHIFT, "")).1, "l;ylfu ");
            assert_eq!(t.s.config.ignore_words.len(), usize::from(undone == 3));
        }
        t.types(HELLO);
        assert_eq!(t.key(sys::SPACE, 0, " "), Do::Pass);
    }

    #[test]
    fn taken_with_tab_and_undone_counts_too() {
        let mut t = Typist::new(Mode::Suggest);
        t.s.config.learn_auto = true;
        for undone in 1..=3 {
            t.types(HELLO);
            assert_eq!(t.offers(), Some("สวัสดี"), "before undo {undone}");
            fixed(t.key(sys::TAB, 0, "\t"));
            assert_eq!(fixed(t.key(sys::DELETE, sys::SHIFT, "")).1, HELLO);
            // Not offered again for this one.
            assert_eq!(t.offers(), None);
            assert!(t.s.config.accepted_words.is_empty());
            t.key(sys::RETURN, 0, "\r");
            assert_eq!(t.s.config.ignore_words.len(), usize::from(undone == 3));
        }
    }

    #[test]
    fn undone_inside_a_word_is_not_fixed_again_at_its_end() {
        let mut t = Typist::new(Mode::Auto);
        t.types("l;y");
        fixed(t.key(0, 0, "l"));
        assert_eq!(fixed(t.key(sys::DELETE, sys::SHIFT, "")).1, "l;yl");
        t.types("fu");
        assert_eq!(t.key(sys::SPACE, 0, " "), Do::Pass);
        assert!(t.s.config.ignore_words.is_empty());
    }

    fn fixed(done: Do) -> (usize, String) {
        match done {
            Do::Fix(edit, _) => (edit.delete(), edit.insert),
            other => panic!("not fixed: {other:?}"),
        }
    }

    #[test]
    fn by_hand_and_back() {
        let mut t = Typist::new(Mode::Manual);
        t.types(HELLO);
        assert_eq!(t.offers(), None);
        let fix = t.key(sys::DELETE, sys::SHIFT, "\u{7f}");
        assert_eq!(fixed(fix), (6, "สวัสดี".into()));
        let back = t.key(sys::DELETE, sys::SHIFT, "\u{7f}");
        assert_eq!(fixed(back).1, HELLO);
        // An arrow key: what was typed is no longer before the caret.
        assert_eq!(t.key(123, 0, "\u{F702}"), Do::Pass);
        assert_eq!(t.key(sys::DELETE, sys::SHIFT, "\u{7f}"), Do::Pass);
    }

    #[test]
    fn tab_takes_the_offer_only_if_it_can_be_seen() {
        let mut t = Typist::new(Mode::Suggest);
        t.types(HELLO);
        assert_eq!(t.offers(), Some("สวัสดี"));
        t.seen = false;
        assert_eq!(t.key(sys::TAB, 0, "\t"), Do::Pass);
        t.types(HELLO);
        t.seen = true;
        let fix = t.key(sys::TAB, 0, "\t");
        assert_eq!(fixed(fix), (6, "สวัสดี".into()));
        assert_eq!(t.offers(), None);
        // The next Tab is the app's.
        assert_eq!(t.key(sys::TAB, 0, "\t"), Do::Pass);
    }

    #[test]
    fn escape_three_times_leaves_a_word_alone() {
        let mut t = Typist::new(Mode::Suggest);
        for _ in 0..3 {
            t.types(HELLO);
            assert!(t.offers().is_some());
            assert_eq!(t.key(sys::ESCAPE, 0, "\u{1b}"), Do::Eat);
            assert_eq!(t.offers(), None);
            assert_eq!(t.key(sys::SPACE, 0, " "), Do::Pass);
        }
        t.types(HELLO);
        assert_eq!(t.offers(), None);
        assert!(t.s.config.leaves_alone(HELLO));
    }

    #[test]
    fn auto_fixes_on_space_but_not_an_escaped_word() {
        let mut t = Typist::new(Mode::Auto);
        t.s.config.switch_midword = false;
        t.types(HELLO);
        let fix = t.key(sys::SPACE, 0, " ");
        assert_eq!(fixed(fix), (6, "สวัสดี ".into()));
        t.types(HELLO);
        assert_eq!(t.key(sys::ESCAPE, 0, "\u{1b}"), Do::Eat);
        assert_eq!(t.key(sys::SPACE, 0, " "), Do::Pass);
    }

    #[test]
    fn off_and_paused_keep_nothing() {
        for paused in [true, false] {
            let mut t = Typist::new(Mode::Auto);
            t.s.paused = paused;
            t.s.gate = Gate::Off;
            t.types(HELLO);
            assert_eq!(t.offers(), None);
            assert!(t.s.fixer.is_empty());
            assert_eq!(t.key(sys::DELETE, sys::SHIFT, "\u{7f}"), Do::Pass);
        }
    }

    #[test]
    fn quiet_apps_get_no_bubble_but_the_key_works() {
        let mut t = Typist::new(Mode::Auto);
        t.s.gate = Gate::Quiet;
        t.types(HELLO);
        assert_eq!(t.offers(), None);
        assert_eq!(t.key(sys::SPACE, 0, " "), Do::Pass);
        let fix = t.key(sys::DELETE, sys::SHIFT, "\u{7f}");
        assert_eq!(fixed(fix).1, "สวัสดี ");
    }

    #[test]
    fn shift_tapped_twice() {
        let mut t = Typist::new(Mode::Suggest);
        t.types(HELLO);
        let shift = |flags| Key {
            code: sys::SHIFT_KEY,
            flags,
            text: String::new(),
        };
        let tap = |t: &mut Typist, ms| {
            assert_eq!(t.s.flags(&t.d, &shift(sys::SHIFT), ms), Do::Pass);
            t.s.flags(&t.d, &shift(0), ms + 50)
        };
        assert_eq!(tap(&mut t, 1000), Do::Pass);
        assert_eq!(tap(&mut t, 1200), Do::Pass, "off unless turned on");
        t.s.config.double_shift = true;
        assert_eq!(tap(&mut t, 2000), Do::Pass);
        assert_eq!(fixed(tap(&mut t, 2200)).1, "สวัสดี");
    }
}
