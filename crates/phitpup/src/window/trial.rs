//! The line on the How to use page where PhitPup can be tried. PhitPup
//! stays out of its own window, so the page runs the same [`Fixer`] itself.

use phitpup_core::config::{Config, Mode};
use phitpup_core::model::Lang;
use phitpup_core::{Detector, Fixer, Kind, Suggestion};

use crate::i18n::t;

/// The longest text the line takes, in characters.
const MOST: usize = 36;

#[derive(Default)]
pub(super) struct Trial {
    fixer: Fixer,
    offer: Option<Suggestion>,
    /// Esc was pressed: nothing is offered until the next word.
    hidden: bool,
    said: &'static str,
}

impl Trial {
    pub(super) fn text(&self) -> String {
        self.fixer.text()
    }

    pub(super) fn offer(&self) -> Option<&Suggestion> {
        self.offer.as_ref()
    }

    /// What just happened, in a word or two.
    pub(super) fn said(&self) -> &'static str {
        t(self.said)
    }

    fn look(&mut self, d: &Detector, c: &Config) {
        (self.fixer.spelling, self.fixer.typos, self.fixer.slips) = (c.spelling, c.typos, c.slips);
        self.offer = self
            .fixer
            .suggestion(d, &c.learned_words)
            .filter(|s| !self.hidden && !c.leaves_alone(&s.word));
    }

    /// A letter was typed. Returns the language to go on in, if a fix was
    /// made on its own.
    pub(super) fn typed(&mut self, ch: char, d: &Detector, c: &Config) -> Option<Lang> {
        self.said = "";
        let mut lang = None;
        if ch.is_whitespace() {
            let sure = self.offer.as_ref().is_some_and(|s| s.kind == Kind::Layout);
            if c.mode == Mode::Auto && sure {
                lang = self.take();
            }
            self.hidden = false;
        }
        if self.fixer.text().chars().count() < MOST {
            self.fixer.typed(ch.encode_utf8(&mut [0; 4]));
        }
        self.look(d, c);
        lang
    }

    pub(super) fn backspace(&mut self, d: &Detector, c: &Config) {
        self.said = "";
        if !self.fixer.is_empty() {
            self.fixer.backspace();
        }
        self.look(d, c);
    }

    /// Types the example from the start.
    pub(super) fn example(&mut self, d: &Detector, c: &Config) {
        *self = Trial::default();
        for ch in "l;ylfu".chars() {
            self.typed(ch, d, c);
        }
    }

    /// Takes the fix that is offered; the language to go on in.
    pub(super) fn take(&mut self) -> Option<Lang> {
        let edit = self.fixer.accept(&self.offer.take()?)?;
        self.said = "Fixed";
        Some(edit.switch_to)
    }

    /// Leaves the word as it is. False if nothing was offered.
    pub(super) fn leave(&mut self) -> bool {
        self.hidden |= self.offer.is_some();
        let left = self.offer.take().is_some();
        if left {
            self.said = "Left as typed";
        }
        left
    }

    /// The hotkey: the last word, one more word back, or undo.
    pub(super) fn hotkey(&mut self, d: &Detector) -> Option<Lang> {
        self.offer = None;
        self.said = "";
        let edit = self.fixer.hotkey(d)?;
        Some(edit.switch_to)
    }
}

#[cfg(test)]
mod tests {
    use super::super::pages::detector;
    use super::*;

    #[test]
    fn the_example_is_offered_taken_left_and_undone() {
        let (d, mut c) = (detector(), Config::default());
        let mut trial = Trial::default();
        trial.example(d, &c);
        assert_eq!(trial.offer().unwrap().edit.insert, "สวัสดี");
        assert_eq!(trial.take(), Some(Lang::Thai));
        assert_eq!(trial.text(), "สวัสดี");
        // The hotkey right after puts it back.
        assert_eq!(trial.hotkey(d), Some(Lang::English));
        assert_eq!(trial.text(), "l;ylfu");

        trial.example(d, &c);
        assert!(trial.leave());
        assert!(!trial.leave());
        trial.typed('x', d, &c);
        assert!(trial.offer().is_none(), "left alone until the next word");

        // Fixed on Space only when that is how it is set.
        trial.example(d, &c);
        assert_eq!(trial.typed(' ', d, &c), None);
        assert_eq!(trial.text(), "l;ylfu ");
        c.mode = Mode::Auto;
        trial.example(d, &c);
        assert_eq!(trial.typed(' ', d, &c), Some(Lang::Thai));
        assert_eq!(trial.text(), "สวัสดี ");
    }

    #[test]
    fn the_line_never_overflows() {
        let (d, c) = (detector(), Config::default());
        let mut trial = Trial::default();
        for _ in 0..100 {
            trial.typed('a', d, &c);
        }
        assert_eq!(trial.text().chars().count(), MOST);
        for _ in 0..100 {
            trial.backspace(d, &c);
        }
        assert_eq!(trial.text(), "");
    }
}
