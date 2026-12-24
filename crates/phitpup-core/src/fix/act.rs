//! The three ways a fix is made: auto mode on a space, auto mode partway through a word, and the hotkey.

use super::*;

impl Fixer {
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
            erase: self.buf[start..].iter().collect(),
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
            erase: self.buf[start..].iter().collect(),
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
                erase: self.buf[u.start..].iter().collect(),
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
                erase: self.buf[start..].iter().collect(),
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
                    erase: self.buf[start..].iter().collect(),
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
                    erase: self.buf[s.start..].iter().collect(),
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
