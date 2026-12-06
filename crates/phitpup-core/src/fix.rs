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

/// Characters remembered before the caret. Older ones are forgotten.
pub const MAX_CHARS: usize = 300;
/// Words one run of repeated presses can reach.
pub const MAX_WORDS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// Characters (code points) to erase with Backspace.
    pub delete: usize,
    pub insert: String,
    /// Keyboard layout to switch to afterwards, so typing continues correctly.
    pub switch_to: Lang,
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
}

impl Fixer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn typed(&mut self, text: &str) {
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
    }

    pub fn backspace(&mut self) {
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
            self.epoch += 1;
        }
    }

    /// The caret moved somewhere we cannot follow.
    pub fn reset(&mut self) {
        self.keep_pending();
        self.kept = None;
        self.buf.clear();
        self.session = None;
        self.undo = None;
        self.joined = false;
        self.epoch += 1;
    }

    /// Changes every time the caret moves somewhere we cannot follow, or
    /// text from before the buffer is erased.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The front end found the character right before the text in the
    /// buffer (`None`: nothing, or it could not tell). A letter of the same
    /// script as what was typed next means the caret was put inside a word:
    /// "ื่อ" typed into "เพน" is a piece of เพื่อน, not "njv" in the wrong
    /// layout. A letter of the other script is a switch made on purpose,
    /// as in [`last_word`]. Returns whether the first word is now left alone.
    pub fn text_before(&mut self, before: Option<char>) -> bool {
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
        let delete = self.buf.len() - start;
        if let Some((direction, converted)) =
            judge(detector, &word, detector.thresholds, learned, true)
        {
            return Some(Suggestion {
                edit: Edit {
                    delete,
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
                    delete,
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
                    delete: n,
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
                delete: n,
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

    /// Auto mode: `sep` (a space or line break) was just typed after a word. If the
    /// detector is sure at [`Thresholds::AUTO`] that the word was typed in
    /// the wrong layout, and `skip` does not exempt it, returns the edit that
    /// replaces the word and types `sep` after it; the caller then must not
    /// let the key through. Otherwise records `sep` like [`typed`](Self::typed)
    /// and returns `None`.
    pub fn auto(
        &mut self,
        detector: &Detector,
        sep: &str,
        skip: impl Fn(&str) -> bool,
        learned: &[String],
    ) -> Option<Edit> {
        let fix = (|| {
            if self.buf.last().is_none_or(|c| c.is_whitespace()) || self.piece() {
                return None;
            }
            let start = last_word(&self.buf)?;
            let word: String = self.buf[start..].iter().collect();
            if skip(&word) || self.kept == Some(start) {
                return None;
            }
            if let Some((direction, converted)) =
                judge(detector, &word, Thresholds::AUTO, learned, false)
            {
                return Some((start, converted, target(direction), Kind::Layout));
            }
            let (fixed, lang, kind) = self.other_slip(&word)?;
            Some((start, fixed, lang, kind))
        })();
        let Some((start, converted, switch_to, kind)) = fix else {
            self.typed(sep);
            return None;
        };
        self.keep_pending();
        let edit = Edit {
            delete: self.buf.len() - start,
            insert: converted + sep,
            switch_to,
        };
        let mut original = std::mem::take(&mut self.buf);
        original.extend(sep.chars());
        self.buf = original[..start]
            .iter()
            .copied()
            .chain(edit.insert.chars())
            .collect();
        self.session = None;
        self.undo = Some(Undo {
            original,
            start,
            back_to: back_to(&edit, kind),
        });
        Some(edit)
    }

    /// Auto mode, partway through a word: `text` is the key just pressed,
    /// not yet recorded. If the word with it is surely typed in the wrong
    /// layout ([`Thresholds::MIDWORD`]) and `skip` does not exempt it,
    /// returns the edit that types the word so far in the right layout, the
    /// key's character included, and switches the language for the rest; the
    /// caller then must not let the key through. Otherwise records nothing
    /// and returns `None`: the caller goes on to [`typed`](Self::typed).
    /// The hotkey right after undoes it, as after [`auto`](Self::auto).
    pub fn auto_midword(
        &mut self,
        detector: &Detector,
        text: &str,
        skip: impl Fn(&str) -> bool,
    ) -> Option<Edit> {
        if text.is_empty() || text.chars().any(char::is_whitespace) || self.piece() {
            return None;
        }
        let mut with: Vec<char> = self.buf.clone();
        with.extend(text.chars());
        let start = last_word(&with)?;
        // The word must have been in the buffer before this key.
        if start >= self.buf.len() || self.kept == Some(start) {
            return None;
        }
        let word: String = with[start..].iter().collect();
        if skip(&word) {
            return None;
        }
        let v = detector
            .judge_typing(&word, Thresholds::MIDWORD)
            .filter(|v| v.flip)?;
        self.keep_pending();
        let edit = Edit {
            delete: self.buf.len() - start,
            insert: v.converted,
            switch_to: target(v.direction),
        };
        self.buf = with[..start]
            .iter()
            .copied()
            .chain(edit.insert.chars())
            .collect();
        self.session = None;
        self.undo = Some(Undo {
            original: with,
            start,
            back_to: back_to(&edit, Kind::Layout),
        });
        Some(edit)
    }

    /// The edit for one hotkey press, or `None` if there is no word to fix.
    pub fn hotkey(&mut self, detector: &Detector) -> Option<Edit> {
        if let Some(u) = self.undo.take() {
            let word: String = u.original[u.start..].iter().collect();
            self.rejected = Some(word.trim_end().to_lowercase());
            self.kept = Some(u.start);
            let edit = Edit {
                delete: self.buf.len() - u.start,
                insert: u.original[u.start..].iter().collect(),
                switch_to: u.back_to,
            };
            self.buf = u.original;
            return Some(edit);
        }
        let Some(s) = self.session.take() else {
            let start = last_word(&self.buf)?;
            let tail: String = self.buf[start..].iter().collect();
            let direction = detector.direction(&tail)?;
            let insert = detector.convert(&tail, direction);
            let edit = Edit {
                delete: self.buf.len() - start,
                insert,
                switch_to: target(direction),
            };
            self.pending = Some(tail.trim_end().to_lowercase());
            let original = std::mem::take(&mut self.buf);
            self.buf = original[..start]
                .iter()
                .copied()
                .chain(edit.insert.chars())
                .collect();
            self.session = Some(Session {
                original,
                direction,
                words: 1,
                start,
            });
            return Some(edit);
        };

        self.pending = None; // more than one word, or undone: nothing to learn
        let words = s.words + 1;
        match word_start(&s.original, words).filter(|_| words <= MAX_WORDS) {
            Some(start) => {
                let tail: String = s.original[start..].iter().collect();
                let insert = detector.convert(&tail, s.direction);
                let edit = Edit {
                    delete: self.buf.len() - start,
                    insert,
                    switch_to: target(s.direction),
                };
                self.buf = s.original[..start]
                    .iter()
                    .copied()
                    .chain(edit.insert.chars())
                    .collect();
                self.session = Some(Session { words, start, ..s });
                Some(edit)
            }
            // Nothing further back: put the original text back.
            None => {
                let edit = Edit {
                    delete: self.buf.len() - s.start,
                    insert: s.original[s.start..].iter().collect(),
                    switch_to: match s.direction {
                        Direction::ToThai => Lang::English,
                        Direction::ToEnglish => Lang::Thai,
                    },
                };
                self.buf = s.original;
                Some(edit)
            }
        }
    }
}

/// The fix for `word`: always for a learned word, otherwise when the
/// detector says so at `thresholds`. `typing` is for the bubble, which
/// judges the word before it is finished.
fn judge(
    detector: &Detector,
    word: &str,
    thresholds: Thresholds,
    learned: &[String],
    typing: bool,
) -> Option<(Direction, String)> {
    if learned.contains(&word.to_lowercase()) {
        let d = detector.direction(word)?;
        return Some((d, detector.convert(word, d)));
    }
    let v = if typing {
        detector.judge_typing(word, thresholds)
    } else {
        detector.judge_with(word, thresholds)
    };
    let v = v.filter(|v| v.flip)?;
    Some((v.direction, v.converted))
}

fn target(direction: Direction) -> Lang {
    match direction {
        Direction::ToThai => Lang::Thai,
        Direction::ToEnglish => Lang::English,
    }
}

/// Start of the last word, or of its last part when it runs Thai and Latin
/// letters together: in "ไฟล์pdf" and "คือl;ylfu" the layout was switched
/// on purpose partway, so only the part after the switch is judged.
fn last_word(chars: &[char]) -> Option<usize> {
    let start = word_start(chars, 1)?;
    let word = &chars[start..];
    let thai = word.iter().rposition(|&c| thai::is_thai(c));
    let latin = word.iter().rposition(char::is_ascii_alphabetic);
    let start = match (thai, latin) {
        // After the last letter of the script that came first.
        (Some(t), Some(l)) => start + t.min(l) + 1,
        _ => start,
    };
    // A number from the keypad, @ or # before Thai (5โมง, @สมชาย) was typed
    // on purpose: the Thai layout's own keys never type them.
    let lead = chars[start..]
        .iter()
        .take_while(|&&c| c.is_ascii_digit() || c == '@' || c == '#')
        .count();
    Some(match chars.get(start + lead) {
        Some(&c) if lead > 0 && thai::is_thai(c) => start + lead,
        _ => start,
    })
}

/// Start of the `n`-th word from the end on the current line. Spaces
/// after the last word belong to it, so "l;ylfu " fixes to "สวัสดี ",
/// while a line break ends the line so the hotkey never reaches across
/// Enter into an earlier line or a sent chat message.
fn word_start(chars: &[char], n: usize) -> Option<usize> {
    let mut i = chars.len();
    for _ in 0..n {
        while i > 0 && chars[i - 1].is_whitespace() && chars[i - 1] != '\n' {
            i -= 1;
        }
        if i == 0 || chars[i - 1] == '\n' {
            return None;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
    }
    Some(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Layout;

    fn det() -> Detector {
        Detector::new(&Layout::us_qwerty(), &Layout::kedmanee())
    }

    /// Applies an edit to `screen` the way the front end would.
    fn apply(screen: &mut String, e: &Edit) {
        for _ in 0..e.delete {
            screen.pop();
        }
        screen.push_str(&e.insert);
    }

    #[test]
    fn fixes_last_word_and_keeps_trailing_space() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("hello l;ylfu ");
        let e = f.hotkey(&d).unwrap();
        assert_eq!(
            e,
            Edit {
                delete: 7,
                insert: "สวัสดี ".into(),
                switch_to: Lang::Thai
            }
        );
        assert_eq!(f.text(), "hello สวัสดี ");
    }

    #[test]
    fn repeat_reaches_back_then_undoes() {
        let d = det();
        let mut f = Fixer::new();
        let mut screen = String::from("ok l;ylfu 8iy[");
        f.typed(&screen);

        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "ok l;ylfu ครับ");

        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "ok สวัสดี ครับ");

        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "นา สวัสดี ครับ");

        // No fourth word: undo everything.
        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "ok l;ylfu 8iy[");
        assert_eq!(e.switch_to, Lang::English);
        assert_eq!(f.text(), screen);

        // And the next press starts over.
        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "ok l;ylfu ครับ");
    }

    #[test]
    fn extending_keeps_the_first_direction() {
        let d = det();
        let mut f = Fixer::new();
        let mut screen = String::from("ครับ l;ylfu");
        f.typed(&screen);
        apply(&mut screen, &f.hotkey(&d).unwrap());
        apply(&mut screen, &f.hotkey(&d).unwrap());
        // ครับ is already Thai; converting toward Thai leaves it alone.
        assert_eq!(screen, "ครับ สวัสดี");
    }

    /// Types `keys` (as the English layout gives them) one at a time the
    /// way the hook does in auto mode; once switched, the rest come out of
    /// the Thai layout. Returns the screen and how many keys were in.
    fn type_midword(d: &Detector, f: &mut Fixer, screen: &mut String, keys: &str) -> Option<usize> {
        let mut switched_at = None;
        for (i, k) in keys.chars().enumerate() {
            let k = if switched_at.is_some() {
                d.convert(&k.to_string(), Direction::ToThai)
            } else {
                k.to_string()
            };
            match f.auto_midword(d, &k, |_| false) {
                Some(e) => {
                    assert_eq!(e.switch_to, Lang::Thai);
                    apply(screen, &e);
                    switched_at = Some(i + 1);
                }
                None => {
                    f.typed(&k);
                    screen.push_str(&k);
                }
            }
            assert_eq!(f.text(), *screen);
        }
        switched_at
    }

    #[test]
    fn auto_switches_partway_through_a_word() {
        let d = det();
        let mut f = Fixer::new();
        let mut screen = String::from("hello ");
        f.typed(&screen);
        let at = type_midword(&d, &mut f, &mut screen, "l;ylfu");
        assert!(at.is_some_and(|n| (4..6).contains(&n)), "{at:?}");
        assert_eq!(screen, "hello สวัสดี");
        // Words typed right are never switched.
        let mut f = Fixer::new();
        let mut screen = String::new();
        assert_eq!(type_midword(&d, &mut f, &mut screen, "hello world"), None);
    }

    #[test]
    fn undoing_a_switch_partway_leaves_the_word_alone() {
        let d = det();
        let mut f = Fixer::new();
        let mut screen = String::new();
        for k in "l;yl".chars() {
            f.typed(&k.to_string());
            screen.push(k);
        }
        let e = f.auto_midword(&d, "f", |_| false).expect("switched");
        apply(&mut screen, &e);
        apply(&mut screen, &f.hotkey(&d).unwrap());
        assert_eq!(screen, "l;ylf");
        assert_eq!(f.text(), screen);
        // Back in English: the rest of it, and Space, change nothing.
        assert!(f.auto_midword(&d, "u", |_| false).is_none());
        f.typed("u");
        assert!(f.auto(&d, " ", |_| false, &[]).is_none());
        // The next word is judged again.
        for k in "l;yl".chars() {
            f.typed(&k.to_string());
        }
        assert!(f.auto_midword(&d, "f", |_| false).is_some());
    }

    #[test]
    fn auto_fixes_on_space_and_hotkey_undoes() {
        let d = det();
        let mut f = Fixer::new();
        let mut screen = String::from("hello l;ylfu");
        f.typed(&screen);
        let e = f.auto(&d, " ", |_| false, &[]).unwrap();
        assert_eq!(e.delete, 6);
        assert_eq!(e.switch_to, Lang::Thai);
        apply(&mut screen, &e);
        assert_eq!(screen, "hello สวัสดี ");
        assert_eq!(f.text(), screen);

        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "hello l;ylfu ");
        assert_eq!(e.switch_to, Lang::English);
        assert_eq!(f.text(), screen);
    }

    #[test]
    fn auto_leaves_right_short_and_skipped_words() {
        let d = det();
        for (typed, skip) in [
            ("hello", ""),
            ("ok", ""),
            ("l;ylfu", "l;ylfu"),
            ("สวัสดี", ""),
        ] {
            let mut f = Fixer::new();
            f.typed(typed);
            assert_eq!(f.auto(&d, " ", |w| w == skip, &[]), None, "{typed}");
            assert_eq!(f.text(), format!("{typed} "), "the space is recorded");
        }
        let mut f = Fixer::new();
        f.typed("l;ylfu ");
        assert_eq!(
            f.auto(&d, " ", |_| false, &[]),
            None,
            "after a space: no word"
        );
    }

    #[test]
    fn typing_after_auto_ends_the_undo() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("l;ylfu");
        f.auto(&d, " ", |_| false, &[]).unwrap();
        f.typed("ok");
        // The hotkey now fixes the new word instead of undoing.
        assert_eq!(f.hotkey(&d).unwrap().insert, "นา");
    }

    #[test]
    fn undoing_a_fix_rejects_the_word() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("l;ylfu");
        f.auto(&d, " ", |_| false, &[]).unwrap();
        f.hotkey(&d).unwrap();
        assert_eq!(f.take_rejected().as_deref(), Some("l;ylfu"));
        assert_eq!(f.take_rejected(), None);
        assert_eq!(f.take_learned(), None, "undo is not something to learn");

        let mut f = Fixer::new();
        f.typed("l;ylfu");
        let s = f.suggestion(&d, &[]).unwrap();
        f.accept(&s).unwrap();
        f.hotkey(&d).unwrap();
        assert_eq!(f.take_rejected().as_deref(), Some("l;ylfu"));
    }

    #[test]
    fn a_kept_hotkey_fix_is_learned() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("Muj");
        f.hotkey(&d).unwrap();
        assert_eq!(f.take_learned(), None, "not until the user moves on");
        f.typed(" ");
        assert_eq!(f.take_learned().as_deref(), Some("muj"));

        // Reaching a second word back, or erasing the fix, teaches nothing.
        let mut f = Fixer::new();
        f.typed("ok muj");
        f.hotkey(&d).unwrap();
        f.hotkey(&d).unwrap();
        f.typed(" ");
        assert_eq!(f.take_learned(), None);
        let mut f = Fixer::new();
        f.typed("muj");
        f.hotkey(&d).unwrap();
        f.backspace();
        f.reset();
        assert_eq!(f.take_learned(), None);
    }

    impl Fixer {
        /// What auto mode would do, without changing this fixer.
        fn clone_text_auto(&self, d: &Detector, learned: &[String]) -> Option<Edit> {
            let mut f = Fixer::new();
            f.typed(&self.text());
            f.auto(d, " ", |_| false, learned)
        }
    }

    #[test]
    fn learned_words_are_fixed_without_asking() {
        let d = det();
        let learned = vec!["ok".to_string()];
        let mut f = Fixer::new();
        f.typed("ok");
        assert_eq!(f.suggestion(&d, &learned).unwrap().edit.insert, "นา");
        assert_eq!(f.clone_text_auto(&d, &[]), None, "too short for auto mode");
        assert_eq!(f.auto(&d, " ", |_| false, &learned).unwrap().insert, "นา ");
    }

    #[test]
    fn thai_to_english() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("้ำสสน");
        let e = f.hotkey(&d).unwrap();
        assert_eq!(e.insert, "hello");
        assert_eq!(e.switch_to, Lang::English);
    }

    #[test]
    fn typing_or_backspace_ends_the_run() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("l;ylfu");
        f.hotkey(&d).unwrap();
        f.typed(" 8iy[");
        let e = f.hotkey(&d).unwrap();
        assert_eq!(e.insert, "ครับ");
        assert_eq!(f.text(), "สวัสดี ครับ");
        f.backspace();
        assert_eq!(f.text(), "สวัสดี ครั"); // one code point, like Backspace
    }

    #[test]
    fn nothing_to_fix() {
        let d = det();
        let mut f = Fixer::new();
        assert_eq!(f.hotkey(&d), None);
        f.typed("   ");
        assert_eq!(f.hotkey(&d), None);
        f.reset();
        assert!(f.is_empty());
    }

    #[test]
    fn suggests_while_typing_and_accepts() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("hello l");
        assert_eq!(f.suggestion(&d, &[]), None, "too early to tell");
        f.typed(";ylfu");
        let s = f.suggestion(&d, &[]).unwrap();
        assert_eq!(s.word, "l;ylfu");
        assert_eq!(
            s.edit,
            Edit {
                delete: 6,
                insert: "สวัสดี".into(),
                switch_to: Lang::Thai
            }
        );
        assert_eq!(f.accept(&s), Some(s.edit.clone()));
        assert_eq!(f.text(), "hello สวัสดี");
    }

    #[test]
    fn thai_typed_on_purpose_gets_no_english_bubble_on_the_way() {
        let d = det();
        for word in ["กับ", "หรือ", "เรื่อง", "ประเทศ", "อะไร", "ระบบ", "ทำให้", "ที่สุด"]
        {
            let mut f = Fixer::new();
            for c in word.chars() {
                f.typed(&c.to_string());
                assert_eq!(f.suggestion(&d, &[]), None, "{word} at {}", f.text());
            }
        }
        // English typed on the Thai layout is still caught as it is typed.
        let mut f = Fixer::new();
        f.typed("้ำสส");
        assert_eq!(f.suggestion(&d, &[]).unwrap().edit.insert, "hell");
    }

    #[test]
    fn a_run_of_thai_then_latin_is_judged_from_the_switch() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("คือl;ylfu");
        let s = f.suggestion(&d, &[]).unwrap();
        assert_eq!(
            (s.word.as_str(), s.edit.insert.as_str()),
            ("l;ylfu", "สวัสดี")
        );
        assert_eq!(s.edit.delete, 6);
        for typed in ["ใช้app", "เปิดExcel", "ดูyoutube"] {
            let mut f = Fixer::new();
            f.typed(typed);
            assert_eq!(f.suggestion(&d, &[]), None, "{typed}");
        }
    }

    #[test]
    fn contractions_and_chat_are_not_slips() {
        let d = det();
        for word in [
            "don't", "can't", "isn't", "we'll", "you're", "they've", "haha", "hehe", "bruh",
        ] {
            let mut f = Fixer::new();
            f.slips = true;
            for c in word.chars() {
                f.typed(&c.to_string());
                assert_eq!(f.suggestion(&d, &[]), None, "{word} at {}", f.text());
            }
        }
    }

    #[test]
    fn thai_after_a_number_or_mention_is_judged_alone() {
        let d = Detector::new(&Layout::us_qwerty(), &Layout::pattachote());
        for typed in ["5โมง", "3ชม.", "@สมชาย"] {
            let mut f = Fixer::new();
            for c in typed.chars() {
                f.typed(&c.to_string());
                assert_eq!(f.suggestion(&d, &[]), None, "{typed} at {}", f.text());
            }
        }
    }

    #[test]
    fn no_suggestion_for_right_words_or_after_space() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("hello");
        assert_eq!(f.suggestion(&d, &[]), None);
        f.reset();
        f.typed("l;ylfu ");
        assert_eq!(f.suggestion(&d, &[]), None);
    }

    #[test]
    fn stale_suggestion_is_refused() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("l;ylfu");
        let s = f.suggestion(&d, &[]).unwrap();
        f.typed("x");
        assert_eq!(f.accept(&s), None);
        f.backspace();
        f.reset();
        f.typed("al;ylfu");
        assert_eq!(f.accept(&s), None, "word must start at a boundary");
    }

    #[test]
    fn hotkey_right_after_accept_undoes_it() {
        let d = det();
        let mut f = Fixer::new();
        let mut screen = String::from("hello l;ylfu");
        f.typed(&screen);
        let s = f.suggestion(&d, &[]).unwrap();
        apply(&mut screen, &f.accept(&s).unwrap());
        assert_eq!(screen, "hello สวัสดี");

        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "hello l;ylfu");
        assert_eq!(e.switch_to, Lang::English);
        assert_eq!(f.text(), screen);

        // Typing after Tab keeps the fix: the hotkey works as usual again.
        f.typed(" ");
        let e = f.hotkey(&d).unwrap();
        assert_eq!(e.insert, "สวัสดี ");
    }

    #[test]
    fn spelling_fix_is_offered_only_when_on_and_undoes_in_thai() {
        let d = det();
        let mut f = Fixer::new();
        let mut screen = String::from("ไป เเม่");
        f.typed(&screen);
        assert_eq!(f.suggestion(&d, &[]), None, "off by default");
        f.spelling = true;
        let s = f.suggestion(&d, &[]).unwrap();
        assert_eq!(s.kind, Kind::Spelling);
        assert_eq!(s.edit.insert, "แม่");
        apply(&mut screen, &f.accept(&s).unwrap());
        assert_eq!(screen, "ไป แม่");

        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "ไป เเม่");
        assert_eq!(e.switch_to, Lang::Thai, "still typing Thai");
        assert_eq!(f.take_rejected().as_deref(), Some("เเม่"));
    }

    #[test]
    fn auto_mode_respells_on_space() {
        let d = det();
        let mut f = Fixer::new();
        f.spelling = true;
        f.typed("ทํางาน");
        let e = f.auto(&d, " ", |_| false, &[]).unwrap();
        assert_eq!(e.insert, "ทำงาน ");
        assert_eq!(e.switch_to, Lang::Thai);
        assert_eq!(f.text(), "ทำงาน ");
    }

    #[test]
    fn caps_lock_slip_is_fixed_and_doubled_word_offered() {
        let d = det();
        let mut f = Fixer::new();
        f.typos = true;
        let mut screen = String::from("say hELLO");
        f.typed(&screen);
        let s = f.suggestion(&d, &[]).unwrap();
        assert_eq!((s.kind, s.edit.insert.as_str()), (Kind::Caps, "Hello"));
        apply(&mut screen, &f.accept(&s).unwrap());
        assert_eq!(screen, "say Hello");

        let mut f = Fixer::new();
        f.typos = true;
        let mut screen = String::from("I saw the the");
        f.typed(&screen);
        let s = f.suggestion(&d, &[]).unwrap();
        assert_eq!(s.kind, Kind::Doubled);
        apply(&mut screen, &f.accept(&s).unwrap());
        assert_eq!(screen, "I saw the");
        let e = f.hotkey(&d).unwrap();
        apply(&mut screen, &e);
        assert_eq!(screen, "I saw the the", "undo");
        assert_eq!(e.switch_to, Lang::English);

        // Off unless asked for, and never automatic for doubled words.
        let mut f = Fixer::new();
        f.typed("the the");
        assert_eq!(f.suggestion(&d, &[]), None);
        f.typos = true;
        assert_eq!(f.auto(&d, " ", |_| false, &[]), None);
    }

    #[test]
    fn thai_slip_is_offered_but_never_automatic() {
        let d = det();
        let mut f = Fixer::new();
        f.slips = true;
        let mut screen = String::from("วันนี้ ส้วสดี");
        f.typed(&screen);
        let s = f.suggestion(&d, &[]).unwrap();
        assert_eq!((s.kind, s.word.as_str()), (Kind::Slip, "ส้วสดี"));
        apply(&mut screen, &f.accept(&s).unwrap());
        assert_eq!(screen, "วันนี้ สวัสดี");

        let mut f = Fixer::new();
        f.slips = true;
        f.typed("ส้วสดี");
        assert_eq!(f.auto(&d, " ", |_| false, &[]), None);
        f.slips = false;
        assert_eq!(f.suggestion(&d, &[]), None);
    }

    #[test]
    fn capitalised_slip_only_at_a_sentence_start() {
        let d = det();
        let offered = |text: &str| {
            let mut f = Fixer::new();
            f.slips = true;
            f.typed(text);
            f.suggestion(&d, &[]).map(|s| s.edit.insert)
        };
        assert_eq!(offered("Teh").as_deref(), Some("The"));
        assert_eq!(offered("Done. Teh").as_deref(), Some("The"));
        assert_eq!(offered("ok?  Becuase").as_deref(), Some("Because"));
        assert_eq!(offered("I met Teh"), None, "a name, maybe");
        assert_eq!(offered("Done. TEh"), None);
    }

    #[test]
    fn a_piece_typed_into_a_word_is_left_alone() {
        let d = det();
        // The caret was put inside เพน and ื่อ typed: by itself it reads as
        // "njv" in the wrong layout.
        let mut f = Fixer::new();
        f.typed("ื่อ");
        assert!(f.suggestion(&d, &[]).is_some(), "judged alone, it is wrong");
        assert!(f.text_before(Some('พ')));
        assert_eq!(f.suggestion(&d, &[]), None);
        assert_eq!(f.auto(&d, " ", |_| false, &[]), None);
        // The next word starts fresh.
        f.typed("l;ylfu");
        assert_eq!(f.suggestion(&d, &[]).unwrap().edit.insert, "สวัสดี");
        // And so does everything after the caret moves again.
        f.reset();
        f.typed("l;ylfu");
        assert!(f.suggestion(&d, &[]).is_some());
    }

    #[test]
    fn text_before_of_the_other_script_or_none_changes_nothing() {
        let d = det();
        for before in [None, Some(' '), Some('.'), Some('5'), Some('ก')] {
            let mut f = Fixer::new();
            f.typed("l;ylfu");
            assert!(!f.text_before(before), "{before:?}");
            assert!(f.suggestion(&d, &[]).is_some(), "{before:?}");
        }
        let mut f = Fixer::new();
        f.typed("l;ylfu");
        assert!(f.text_before(Some('a')), "Latin right after Latin");
        assert_eq!(f.suggestion(&d, &[]), None);
    }

    #[test]
    fn erasing_text_from_before_asks_to_look_again() {
        let d = det();
        // "hello " was there; the caret is after the space.
        let mut f = Fixer::new();
        f.typed("l");
        assert!(!f.text_before(Some(' ')));
        let seen = f.epoch();
        // The l and then the space are erased: the front end must look again.
        f.backspace();
        assert_eq!(
            f.epoch(),
            seen,
            "erasing what was typed here changes nothing"
        );
        f.backspace();
        assert_ne!(f.epoch(), seen);
        f.typed("l;ylfu");
        assert!(f.text_before(Some('o')), "now it continues hello");
        assert_eq!(f.suggestion(&d, &[]), None);
        // The hotkey still does as told.
        assert_eq!(f.hotkey(&d).unwrap().insert, "สวัสดี");
    }

    #[test]
    fn buffer_is_capped() {
        let mut f = Fixer::new();
        f.typed(&"a".repeat(MAX_CHARS + 50));
        assert_eq!(f.text().len(), MAX_CHARS);
    }

    #[test]
    fn auto_on_enter_fixes_and_can_be_undone() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("l;ylfu");
        let e = f.auto(&d, "\n", |_| false, &[]).unwrap();
        assert_eq!(
            e,
            Edit {
                delete: 6,
                insert: "สวัสดี\n".into(),
                switch_to: Lang::Thai,
            }
        );
        assert_eq!(f.text(), "สวัสดี\n");

        let undo = f.hotkey(&d).unwrap();
        assert_eq!(
            undo,
            Edit {
                delete: 7,
                insert: "l;ylfu\n".into(),
                switch_to: Lang::English,
            }
        );
        assert_eq!(f.take_rejected().as_deref(), Some("l;ylfu"));
        assert_eq!(f.hotkey(&d), None);
    }

    #[test]
    fn auto_on_enter_respects_skip() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("l;ylfu");
        assert_eq!(f.auto(&d, "\n", |w| w == "l;ylfu", &[]), None);
        assert_eq!(f.text(), "l;ylfu\n");
    }

    #[test]
    fn hotkey_never_crosses_newline_after_auto_enter() {
        let d = det();
        let mut f = Fixer::new();
        f.typed("l;ylfu");
        assert!(f.auto(&d, "\n", |_| false, &[]).is_some());
        f.typed("ok");

        let e1 = f.hotkey(&d).unwrap();
        assert_eq!(e1.insert, "นา");
        // Second press must undo back to "ok" rather than crossing '\n' into "สวัสดี".
        let e2 = f.hotkey(&d).unwrap();
        assert_eq!(e2.insert, "ok");
        assert_eq!(f.text(), "สวัสดี\nok");
    }

    #[test]
    fn word_start_stops_at_newline() {
        let nl: Vec<char> = "hello\nworld".chars().collect();
        assert_eq!(word_start(&nl, 1), Some(6));
        assert_eq!(word_start(&nl, 2), None);

        let sp: Vec<char> = "hello world ".chars().collect();
        assert_eq!(word_start(&sp, 1), Some(6));
        assert_eq!(word_start(&sp, 2), Some(0));
    }
}
