//! What the hotkey does to recently typed text.
//!
//! The front end reports every character the user types, plus backspaces and
//! anything that moves the caret (clicks, arrows, focus changes). [`Fixer`]
//! mirrors the text just before the caret, so on the hotkey it can say how many
//! characters to erase and what to type instead, without reading the app.
//!
//! Pressing the hotkey again right away reaches one more word back (up to
//! [`MAX_WORDS`]). Once there is no earlier word, the next press restores the
//! original text, which doubles as undo.
//!
//! In suggest mode the front end asks for a [`Suggestion`] after every key
//! and shows it beside the caret; Tab hands it back to [`Fixer::accept`].
//! In auto mode a space after a word goes to [`Fixer::auto`] instead of
//! [`Fixer::typed`]. Either way, Shift+Backspace right after puts the word
//! back as it was typed.
//!
//! The fixer also notices lessons for the front end to keep:
//! [`take_rejected`](Fixer::take_rejected) is a word whose fix was undone
//! right away (leave it alone from now on), and
//! [`take_learned`](Fixer::take_learned) a word the user converted with the
//! hotkey and kept (fix it without asking next time). Words in the
//! `learned` list passed to [`suggestion`](Fixer::suggestion) and
//! [`auto`](Fixer::auto) are fixed whatever the detector thinks.

use crate::model::Lang;
use crate::{Detector, Direction, Thresholds, thai, typo};

mod act;
mod held;
mod words;

pub use held::{held, may_be_refused};

use words::*;

/// Characters remembered before the caret. Older ones are forgotten.
pub const MAX_CHARS: usize = 300;
/// Words one run of repeated presses can reach.
pub const MAX_WORDS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The text before the caret this edit erases, as it was typed. The
    /// field may hold less of it (see [`held`]).
    pub erase: String,
    pub insert: String,
    /// Keyboard layout to switch to afterwards, so typing continues correctly.
    pub switch_to: Lang,
}

impl Edit {
    /// Characters (code points) to erase with Backspace, if the field holds
    /// all of [`erase`](Self::erase).
    pub fn delete(&self) -> usize {
        self.erase.chars().count()
    }
}

/// What kind of slip a suggestion fixes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Typed with the wrong keyboard layout.
    Layout,
    /// Thai in an order that looks right but is not ([`thai::respell`]).
    Spelling,
    /// Caps Lock left on ([`typo::caps`]).
    Caps,
    /// The same word twice ([`typo::doubled`]); `word` holds both.
    Doubled,
    /// A word with a slip of the finger in it ([`crate::near::Near`]).
    Slip,
}

/// A fix offered for the word being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// The word as typed (both copies for [`Kind::Doubled`]), so a stale
    /// suggestion is never applied.
    pub word: String,
    pub edit: Edit,
    pub kind: Kind,
}

#[derive(Debug)]
struct Session {
    /// The buffer before the first press of this run.
    original: Vec<char>,
    direction: Direction,
    words: usize,
    /// Where the replaced part starts, in both `original` and the buffer.
    start: usize,
}

/// What an accepted suggestion replaced, while it can still be undone.
#[derive(Debug)]
struct Undo {
    original: Vec<char>,
    start: usize,
    back_to: Lang,
}

/// The layout to go back to when a fix is undone: the other one for a
/// layout fix, the same one otherwise.
fn back_to(edit: &Edit, kind: Kind) -> Lang {
    match (edit.switch_to, kind) {
        (Lang::Thai, Kind::Layout) => Lang::English,
        (Lang::English, Kind::Layout) => Lang::Thai,
        (lang, _) => lang,
    }
}

#[derive(Debug, Default)]
pub struct Fixer {
    buf: Vec<char>,
    session: Option<Session>,
    undo: Option<Undo>,
    /// Converted with the hotkey; learned once the user moves on with it.
    pending: Option<String>,
    learned: Option<String>,
    rejected: Option<String>,
    /// Where the word starts whose fix was just undone: it is left alone
    /// until it ends, however it goes on.
    kept: Option<usize>,
    /// Also offer [`thai::respell`] fixes (suggest and auto mode).
    pub spelling: bool,
    /// Also offer [`typo`] fixes: Caps Lock slips (suggest and auto mode)
    /// and doubled words (suggest mode only).
    pub typos: bool,
    /// Also offer [`crate::near`] fixes (suggest mode only).
    pub slips: bool,
    /// The buffer starts inside a word that was already there (the caret
    /// was put in the middle of it, or its end was erased), so the first
    /// word in the buffer is only a piece of one and is not judged. Set by
    /// [`text_before`](Fixer::text_before).
    joined: bool,
    /// Counts the times the text before the buffer changed unseen, so the
    /// front end knows to look again, and a late answer is not used for
    /// another place.
    epoch: u64,
    /// Counts everything the person did to the buffer.
    keys: u64,
    /// The longest the buffer has been in this epoch.
    peak: usize,
}

impl Fixer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn typed(&mut self, text: &str) {
        self.keys += 1;
        self.keep_pending();
        self.session = None;
        self.undo = None;
        if text.chars().any(char::is_whitespace) {
            self.kept = None;
        }
        self.buf.extend(text.chars());
        if self.buf.len() > MAX_CHARS {
            self.buf.drain(..self.buf.len() - MAX_CHARS);
        }
        self.peak = self.peak.max(self.buf.len());
    }

    pub fn backspace(&mut self) {
        self.keys += 1;
        self.pending = None; // erasing the fix is not keeping it
        self.session = None;
        self.undo = None;
        if self.kept.is_some_and(|k| self.buf.len() <= k + 1) {
            self.kept = None;
        }
        if self.buf.pop().is_none() {
            // Erased something typed before we were watching: the text
            // before the caret is not what it was.
            self.joined = false;
            self.peak = 0;
            self.epoch += 1;
        }
    }

    /// The caret moved somewhere we cannot follow.
    pub fn reset(&mut self) {
        self.keys += 1;
        self.keep_pending();
        self.kept = None;
        self.buf.clear();
        self.session = None;
        self.undo = None;
        self.joined = false;
        self.peak = 0;
        self.epoch += 1;
    }

    /// Changes every time the caret moves somewhere we cannot follow, or
    /// text from before the buffer is erased.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Changes with every letter, Backspace and move of the caret, also when
    /// the text ends up as it was: an answer about the text is only good
    /// while this stays the same.
    pub fn keys(&self) -> u64 {
        self.keys
    }

    /// Whether something was erased and not yet made up for by typing. The
    /// app may be a few keys behind and still hold it, and it would look like
    /// text that was there before the buffer.
    pub fn shorter(&self) -> bool {
        self.buf.len() < self.peak
    }

    /// The front end found the character right before the text in the
    /// buffer (`None`: nothing, or it could not tell). A letter of the same
    /// script as what was typed next means the caret was put inside a word:
    /// "ื่อ" typed into "เพน" is a piece of เพื่อน, not "njv" in the wrong
    /// layout. A letter of the other script is a switch made on purpose,
    /// as in [`last_word`]. Returns whether the first word is now left alone.
    pub fn text_before(&mut self, before: Option<char>) -> bool {
        if self.shorter() {
            return self.joined;
        }
        let (Some(b), Some(&first)) = (before, self.buf.first()) else {
            return self.joined;
        };
        let same = (thai::is_thai(b) && thai::is_thai(first))
            || (b.is_ascii_alphabetic() && first.is_ascii_alphabetic());
        self.joined |= same;
        self.joined
    }

    /// Whether the word at the end of the buffer is a piece of a word that
    /// was already there.
    fn piece(&self) -> bool {
        self.joined && word_start(&self.buf, 1) == Some(0)
    }

    fn keep_pending(&mut self) {
        if let Some(word) = self.pending.take() {
            self.learned = Some(word);
        }
    }

    /// A word converted with the hotkey and kept: fix it by itself next
    /// time. Lowercase, as typed (before the fix).
    pub fn take_learned(&mut self) -> Option<String> {
        self.learned.take()
    }

    /// A word whose fix was undone right after it was made: leave it alone
    /// from now on. Lowercase, as typed (before the fix).
    pub fn take_rejected(&mut self) -> Option<String> {
        self.rejected.take()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn text(&self) -> String {
        self.buf.iter().collect()
    }

    /// The word right before the caret, if the detector (at its own
    /// thresholds) says it was typed with the wrong layout. Nothing while the
    /// caret sits after whitespace: the word is finished.
    pub fn suggestion(&self, detector: &Detector, learned: &[String]) -> Option<Suggestion> {
        if self.buf.last().is_none_or(|c| c.is_whitespace()) || self.piece() {
            return None;
        }
        let start = last_word(&self.buf)?;
        let word: String = self.buf[start..].iter().collect();
        if let Some((direction, converted)) =
            judge(detector, &word, detector.thresholds, learned, true)
        {
            return Some(Suggestion {
                edit: Edit {
                    erase: word.clone(),
                    insert: converted,
                    switch_to: target(direction),
                },
                word,
                kind: Kind::Layout,
            });
        }
        if let Some((insert, switch_to, kind)) = self.other_slip(&word) {
            return Some(Suggestion {
                edit: Edit {
                    erase: word.clone(),
                    insert,
                    switch_to,
                },
                word,
                kind,
            });
        }
        let lang = if word.chars().any(thai::is_thai) {
            Lang::Thai
        } else {
            Lang::English
        };
        if let Some((n, insert)) = self.slip(detector, lang, &word, start) {
            return Some(Suggestion {
                word: self.buf[self.buf.len() - n..].iter().collect(),
                edit: Edit {
                    erase: self.buf[self.buf.len() - n..].iter().collect(),
                    insert,
                    switch_to: lang,
                },
                kind: Kind::Slip,
            });
        }
        let (n, insert) = typo::doubled(&self.buf).filter(|_| self.typos)?;
        Some(Suggestion {
            word: self.buf[self.buf.len() - n..].iter().collect(),
            edit: Edit {
                erase: self.buf[self.buf.len() - n..].iter().collect(),
                insert,
                switch_to: Lang::English,
            },
            kind: Kind::Doubled,
        })
    }

    /// A slip-of-the-finger fix for the end of `word`, which starts at
    /// `start` in the buffer: how many characters to replace, and with what.
    /// A capitalised English word is only looked at where a sentence starts
    /// (elsewhere it is likely a name), and the fix keeps the capital.
    fn slip(
        &self,
        detector: &Detector,
        lang: Lang,
        word: &str,
        start: usize,
    ) -> Option<(usize, String)> {
        if !self.slips {
            return None;
        }
        let near = detector.near(lang);
        let mut chars = word.chars();
        let first = chars.next()?;
        if lang == Lang::English && first.is_ascii_uppercase() {
            let before = self.buf[..start].iter().rev().find(|c| !c.is_whitespace());
            let sentence_start = before.is_none_or(|c| matches!(c, '.' | '!' | '?'))
                || self.buf[..start].ends_with(&['\n']);
            if !sentence_start || !chars.as_str().chars().all(|c| c.is_ascii_lowercase()) {
                return None;
            }
            let lower = word.to_ascii_lowercase();
            let (n, fixed) = near.fix(&lower)?;
            let mut fixed = fixed.chars();
            let capital = fixed.next()?.to_ascii_uppercase();
            return Some((n, std::iter::once(capital).chain(fixed).collect()));
        }
        near.fix(word)
    }

    /// A Thai spelling or Caps Lock fix for `word`, if those are on.
    fn other_slip(&self, word: &str) -> Option<(String, Lang, Kind)> {
        if let Some(fixed) = thai::respell(word).filter(|_| self.spelling) {
            return Some((fixed, Lang::Thai, Kind::Spelling));
        }
        let fixed = typo::caps(word).filter(|_| self.typos)?;
        Some((fixed, Lang::English, Kind::Caps))
    }

    /// Applies an accepted suggestion. Returns `None` if the text before the
    /// caret no longer ends with that word.
    pub fn accept(&mut self, s: &Suggestion) -> Option<Edit> {
        let word: Vec<char> = s.word.chars().collect();
        let start = self.buf.len().checked_sub(word.len())?;
        let fresh =
            self.buf[start..] == word[..] && (start == 0 || self.buf[start - 1].is_whitespace());
        if !fresh {
            return None;
        }
        self.session = None;
        self.undo = Some(Undo {
            original: self.buf.clone(),
            start,
            back_to: back_to(&s.edit, s.kind),
        });
        self.buf.truncate(start);
        self.buf.extend(s.edit.insert.chars());
        Some(s.edit.clone())
    }
}

#[cfg(test)]
mod tests;
