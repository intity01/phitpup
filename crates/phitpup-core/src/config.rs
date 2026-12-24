//! The settings file, `config.toml`.
//!
//! Only a flat subset of TOML is needed: `key = value` lines whose values are
//! strings, booleans or one-line string arrays. Anything else is reported and
//! skipped, so a typo never stops the program; the setting keeps its default.

use crate::hotkey::Hotkey;

mod learn;
mod syntax;

pub use learn::{AUTO_AFTER, Count, DISMISSALS, MAX_LEARNED, OWN_AFTER, forget_long, storable};
pub use syntax::set;
use syntax::*;

/// When PhitPup offers fixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Only on Shift+Backspace.
    Manual,
    /// Also a bubble while typing; Tab accepts it.
    Suggest,
    /// Like suggest, and Space fixes the word just typed when the detector
    /// is sure ([`Thresholds::AUTO`](crate::Thresholds::AUTO)).
    Auto,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Manual => "manual",
            Mode::Suggest => "suggest",
            Mode::Auto => "auto",
        }
    }
}

/// The language of the settings window, the tray and the messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// The Windows display language: Thai if it is Thai, else English.
    Auto,
    Thai,
    English,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Language::Auto => "auto",
            Language::Thai => "th",
            Language::English => "en",
        }
    }

    pub fn parse(s: &str) -> Option<Language> {
        match s {
            "auto" => Some(Language::Auto),
            "th" => Some(Language::Thai),
            "en" => Some(Language::English),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub mode: Mode,
    pub language: Language,
    /// Turn off in windows that cover the whole screen (games, videos).
    pub off_in_fullscreen: bool,
    /// Programs (exe names) where PhitPup does nothing at all.
    pub off_apps: Vec<String>,
    /// Programs where only the bubble is off; Shift+Backspace still works.
    pub quiet_apps: Vec<String>,
    /// Terminals and code editors (normally without the bubble) where the
    /// bubble shows anyway, such as an editor used for chat.
    pub bubble_apps: Vec<String>,
    /// Words (as typed) the bubble never suggests fixing, lowercased.
    pub ignore_words: Vec<String>,
    /// Words (as typed) fixed without asking: the user converted them with
    /// the hotkey and kept the result.
    pub learned_words: Vec<String>,
    /// Words whose suggestion Esc hid, once per time, oldest first; at
    /// [`DISMISSALS`] the word moves to `ignore_words`.
    pub dismissed_words: Vec<String>,
    /// Learn from corrections: an undone fix adds the word to
    /// `ignore_words`, a kept hotkey fix to `learned_words`, and Esc counts
    /// in `dismissed_words`.
    pub learn: bool,
    /// Opt in: a word whose layout fix was taken with the accept key
    /// [`AUTO_AFTER`] times is fixed on Space from then on.
    pub learn_auto: bool,
    /// For `learn_auto`: words whose fix was taken, once per time.
    pub accepted_words: Vec<String>,
    /// Words fixed on Space without asking (`learn_auto`).
    pub auto_words: Vec<String>,
    /// Opt in: a word PhitPup offered to fix that the user typed on past
    /// [`OWN_AFTER`] times is theirs and is no longer offered.
    pub learn_own: bool,
    /// For `learn_own`: words typed on past, once per time.
    pub passed_words: Vec<String>,
    /// The user's own words (`learn_own`), left alone.
    pub own_words: Vec<String>,
    /// Show suggestions as a wavy line under the word instead of a bubble,
    /// in apps that say where the word is.
    pub underline: bool,
    /// Also offer to fix Thai typed in a look-alike order (เเ for แ, ํา for
    /// ำ, a mark typed twice, a tone mark before its vowel).
    pub spelling: bool,
    /// Also offer to fix a word typed with Caps Lock left on (hELLO) and
    /// the same word typed twice (the the).
    pub typos: bool,
    /// Also offer the common word a slip of the finger turned into
    /// something else (ส้วสดี for สวัสดี, teh for the). Suggested only,
    /// never automatic.
    pub slips: bool,
    /// Show the bubble above the line instead of under the caret.
    pub bubble_above: bool,
    /// A small TH or EN by the caret for a moment when the keyboard
    /// language changes.
    pub show_language: bool,
    /// Auto mode: fix a word partway through when its start is surely in
    /// the wrong layout, and switch the language for the rest of it.
    pub switch_midword: bool,
    /// Tapping Shift twice also fixes the last word.
    pub double_shift: bool,
    /// A tray reminder to look for a new version once this one is old.
    pub remind_updates: bool,
    /// Fixes the last word.
    pub hotkey: Hotkey,
    /// Accepts the suggestion.
    pub accept_key: Hotkey,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::Suggest,
            language: Language::Auto,
            off_in_fullscreen: true,
            off_apps: Vec::new(),
            quiet_apps: Vec::new(),
            bubble_apps: Vec::new(),
            ignore_words: Vec::new(),
            learned_words: Vec::new(),
            dismissed_words: Vec::new(),
            learn: true,
            learn_auto: false,
            accepted_words: Vec::new(),
            auto_words: Vec::new(),
            learn_own: false,
            passed_words: Vec::new(),
            own_words: Vec::new(),
            underline: false,
            spelling: true,
            typos: true,
            slips: true,
            bubble_above: false,
            show_language: true,
            switch_midword: true,
            double_shift: false,
            remind_updates: true,
            hotkey: Hotkey::FIX,
            accept_key: Hotkey::ACCEPT,
        }
    }
}

/// Written when there is no settings file yet.
pub const TEMPLATE: &str = r#"# ผิดปุ๊บ PhitPup settings. The tray menu saves its changes here too.
# Saved changes apply within a few seconds; no restart needed.

# "suggest" : show a bubble while you type; Tab accepts, Esc hides
#             (Shift+Backspace works too)
# "manual"  : fix only when you press Shift+Backspace
# "auto"    : like suggest, and Space fixes the word when PhitPup is sure;
#             Shift+Backspace right after puts it back
mode = "suggest"

# With mode = "auto": when the start of a word is clearly in the wrong
# language, fix it and switch the language before the word ends.
switch_midword = true

# The language of the settings window and messages: "auto" follows Windows,
# "th" is Thai, "en" is English.
language = "auto"

# Mark the word with a wavy underline instead of the bubble. Apps that do not
# say where the word is (some games and chat apps) still get the bubble.
underline = false

# Also offer to fix Thai typed in the wrong order that looks right:
# เเ for แ, ํ า for ำ, a mark typed twice, a tone mark before its vowel.
spelling = true

# Also offer to fix a word typed with Caps Lock left on (hELLO -> Hello)
# and the same word typed twice (the the -> the).
typos = true

# Also offer the common word that a slip of the finger turned into something
# else (a key next to the right one, two keys swapped, one too many or one
# missing: ส้วสดี -> สวัสดี, teh -> the). Suggested only, never fixed by itself.
slips = true

# Show the bubble above the line, so it does not cover lists that open under
# the text (search suggestions, the address bar).
bubble_above = false

# A small TH or EN by the text cursor for a moment when the keyboard
# language changes, so you know which one you are typing in.
show_language = true

# Turn PhitPup off in windows that cover the whole screen (games, videos).
off_in_fullscreen = true

# Programs where PhitPup does nothing, by exe name, e.g. ["game.exe"].
# Password managers and remote desktop apps are already included,
# and PhitPup is always off in password fields.
off_apps = []

# Programs where only the bubble is off (Shift+Backspace still works).
# Terminals and code editors are already included.
quiet_apps = []

# Terminals and code editors where the bubble shows anyway, e.g.
# ["antigravity.exe"] for an editor you also chat in.
bubble_apps = []

# Words the bubble never offers to fix, as you type them, e.g. ["gdp"].
# Shift+Esc on the bubble adds the word it shows.
ignore_words = []

# Learn from corrections: undoing a fix right away adds the word to
# ignore_words; converting a word with the hotkey and keeping it adds it to
# learned_words, which are then fixed without asking. Hiding the bubble's
# word with Esc three times adds it to ignore_words; dismissed_words counts.
learn = true
learned_words = []
dismissed_words = []

# Off unless you turn them on; both keep only words PhitPup offered to fix.
# learn_auto: a word whose fix you take with the accept key 5 times is fixed
# on Space from then on (auto_words); accepted_words counts.
# learn_own: a word PhitPup offered to fix that you type on past 5 times is
# yours and is left alone (own_words); passed_words counts.
# Turning one off forgets its words.
learn_auto = false
accepted_words = []
auto_words = []
learn_own = false
passed_words = []
own_words = []

# Shortcuts: modifiers ctrl, shift, alt, then a key such as backspace, tab,
# space, enter, insert, f1-f24, a-z.
hotkey = "shift+backspace"
accept_key = "tab"

# Tapping Shift twice quickly also fixes the last word, like hotkey.
double_shift = false

# Once this version is two months old, a tray note now and then suggests
# looking for a newer one. PhitPup never checks online itself.
remind_updates = true
"#;

impl Config {
    /// Reads `text`, keeping the default for anything missing or invalid.
    /// The second value lists what was skipped, for the user to fix.
    pub fn parse(text: &str) -> (Config, Vec<String>) {
        let mut c = Config::default();
        let mut problems = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = strip_comment(line).trim();
            if line.is_empty() {
                continue;
            }
            let at = format!("line {}", n + 1);
            let Some((key, value)) = line.split_once('=') else {
                problems.push(format!("{at}: expected key = value"));
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            let ok = match key {
                "mode" => match string(value).as_deref() {
                    Some("manual") => Some(Mode::Manual),
                    Some("suggest") => Some(Mode::Suggest),
                    Some("auto") => Some(Mode::Auto),
                    _ => None,
                }
                .map(|m| c.mode = m),
                "language" => string(value)
                    .and_then(|s| Language::parse(&s))
                    .map(|l| c.language = l),
                "off_in_fullscreen" => boolean(value).map(|b| c.off_in_fullscreen = b),
                "off_apps" => list(value).map(|a| c.off_apps = a),
                "quiet_apps" => list(value).map(|a| c.quiet_apps = a),
                "bubble_apps" => list(value).map(|a| c.bubble_apps = a),
                "ignore_words" => list(value).map(|w| c.ignore_words = w),
                "learned_words" => list(value).map(|w| c.learned_words = w),
                "dismissed_words" => list(value).map(|w| c.dismissed_words = w),
                "learn" => boolean(value).map(|b| c.learn = b),
                "learn_auto" => boolean(value).map(|b| c.learn_auto = b),
                "accepted_words" => list(value).map(|w| c.accepted_words = w),
                "auto_words" => list(value).map(|w| c.auto_words = w),
                "learn_own" => boolean(value).map(|b| c.learn_own = b),
                "passed_words" => list(value).map(|w| c.passed_words = w),
                "own_words" => list(value).map(|w| c.own_words = w),
                "underline" => boolean(value).map(|b| c.underline = b),
                "spelling" => boolean(value).map(|b| c.spelling = b),
                "typos" => boolean(value).map(|b| c.typos = b),
                "slips" => boolean(value).map(|b| c.slips = b),
                "bubble_above" => boolean(value).map(|b| c.bubble_above = b),
                "show_language" => boolean(value).map(|b| c.show_language = b),
                "switch_midword" => boolean(value).map(|b| c.switch_midword = b),
                "double_shift" => boolean(value).map(|b| c.double_shift = b),
                "remind_updates" => boolean(value).map(|b| c.remind_updates = b),
                "hotkey" => shortcut(value).map(|k| c.hotkey = k),
                "accept_key" => shortcut(value).map(|k| c.accept_key = k),
                _ => {
                    problems.push(format!("{at}: unknown setting `{key}`"));
                    continue;
                }
            };
            if ok.is_none() {
                problems.push(format!("{at}: invalid value for `{key}`"));
            }
        }
        if c.hotkey == c.accept_key {
            problems.push("hotkey and accept_key are the same key; using the defaults".into());
            (c.hotkey, c.accept_key) = (Hotkey::FIX, Hotkey::ACCEPT);
        }
        (c, problems)
    }

    /// Returns `text` with every setting replaced by this config's value.
    pub fn write_to(&self, text: &str) -> String {
        let array = |v: &[String]| {
            format!(
                "[{}]",
                v.iter()
                    .map(|s| format_string(s))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let mut t = set(text, "mode", &format_string(self.mode.as_str()));
        t = set(&t, "language", &format_string(self.language.as_str()));
        t = set(&t, "underline", &self.underline.to_string());
        t = set(&t, "spelling", &self.spelling.to_string());
        t = set(&t, "typos", &self.typos.to_string());
        t = set(&t, "slips", &self.slips.to_string());
        t = set(&t, "bubble_above", &self.bubble_above.to_string());
        t = set(&t, "show_language", &self.show_language.to_string());
        t = set(&t, "switch_midword", &self.switch_midword.to_string());
        t = set(&t, "off_in_fullscreen", &self.off_in_fullscreen.to_string());
        t = set(&t, "off_apps", &array(&self.off_apps));
        t = set(&t, "quiet_apps", &array(&self.quiet_apps));
        t = set(&t, "bubble_apps", &array(&self.bubble_apps));
        t = set(&t, "ignore_words", &array(&self.ignore_words));
        t = set(&t, "learn", &self.learn.to_string());
        t = set(&t, "learned_words", &array(&self.learned_words));
        t = set(&t, "dismissed_words", &array(&self.dismissed_words));
        t = set(&t, "learn_auto", &self.learn_auto.to_string());
        t = set(&t, "accepted_words", &array(&self.accepted_words));
        t = set(&t, "auto_words", &array(&self.auto_words));
        t = set(&t, "learn_own", &self.learn_own.to_string());
        t = set(&t, "passed_words", &array(&self.passed_words));
        t = set(&t, "own_words", &array(&self.own_words));
        t = set(&t, "hotkey", &format_string(&self.hotkey.to_string()));
        t = set(&t, "double_shift", &self.double_shift.to_string());
        t = set(&t, "remind_updates", &self.remind_updates.to_string());
        set(
            &t,
            "accept_key",
            &format_string(&self.accept_key.to_string()),
        )
    }
}

#[cfg(test)]
mod tests;
