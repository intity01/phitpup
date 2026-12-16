//! Decides whether a word was typed with the wrong layout.
//!
//! Manual mode does not need this: the user pressed the hotkey, so the text
//! is flipped toward the other script. Suggest and auto mode do. They compare
//! how Thai and how English the word looks as typed and as converted, and veto
//! any Thai reading that breaks Thai spelling rules.

use crate::model::{Lang, Model};
use crate::near::Near;
use crate::{Converter, Layout, thai};

mod shape;

pub use shape::ABBREVIATIONS;
use shape::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Latin text that was meant to be Thai.
    ToThai,
    /// Thai text that was meant to be English.
    ToEnglish,
}

/// How sure the detector must be before it suggests or applies a fix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thresholds {
    /// Bits per char the Thai reading must beat the English one by.
    pub to_thai: f32,
    /// Bits per char the English reading must beat the Thai one by.
    pub to_english: f32,
    /// Shorter words are never flipped automatically.
    pub min_chars: usize,
}

// Numbers from `cargo xtask eval-detector` on held-out words, Kedmanee
// (Thai recall weighted by word frequency):
//   suggest: Thai recall 99.8% / 0.35% English words misread;
//            English recall 99.2% / 0.04% Thai (by frequency) misread.
//   auto:    Thai recall 95.7% / 0.12%; English recall 97.6% / 0.0005%.
impl Thresholds {
    /// For the suggestion bubble: a wrong guess costs one ignored popup.
    pub const SUGGEST: Thresholds = Thresholds {
        to_thai: 0.5,
        to_english: 0.5,
        min_chars: 2,
    };
    /// For auto-fix on space: a wrong guess rewrites the user's text.
    pub const AUTO: Thresholds = Thresholds {
        to_thai: 1.5,
        to_english: 1.5,
        min_chars: 3,
    };
    /// For auto-fix partway through a word, switching the language for the
    /// rest of it: stricter still, as the word is not finished. In
    /// `cargo xtask eval-detector` no word typed right is switched on
    /// Kedmanee at this setting.
    pub const MIDWORD: Thresholds = Thresholds {
        to_thai: 2.5,
        to_english: 2.5,
        min_chars: 4,
    };
}

impl Default for Thresholds {
    fn default() -> Self {
        Self::SUGGEST
    }
}

/// The bubble's shortest word: see [`Detector::judge_typing`].
const TYPING_MIN_CHARS: usize = 3;

/// Extra Thai cost for text that breaks Thai spelling rules.
const INVALID_THAI_PENALTY: f32 = 4.0;
/// Extra English cost for capitals mid-word ("gLL", "lkEd"), which is what
/// Thai Shift-layer letters turn into when read as English.
const MIXED_CASE_PENALTY: f32 = 2.0;

/// English cost including the capitalisation pattern. lower, Capitalised and
/// UPPER are normal; anything else is not.
fn english_cost(model: &Model, text: &str, open: bool) -> f32 {
    let letters: Vec<char> = text.chars().filter(char::is_ascii_alphabetic).collect();
    let upper = letters.iter().filter(|c| c.is_ascii_uppercase()).count();
    let normal =
        upper == 0 || upper == letters.len() || (upper == 1 && letters[0].is_ascii_uppercase());
    let en = model.lang(Lang::English);
    (if open {
        en.cost_open(text)
    } else {
        en.cost(text)
    }) + if normal { 0.0 } else { MIXED_CASE_PENALTY }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub direction: Direction,
    pub converted: String,
    /// Bits per char by which the converted reading wins, after the threshold.
    /// Positive means flip.
    pub margin: f32,
    /// A hard rule rules the flip out: the Thai reading breaks Thai spelling,
    /// or there is nothing but digits and punctuation.
    pub vetoed: bool,
    pub flip: bool,
}

pub struct Detector {
    to_th: Converter,
    to_en: Converter,
    /// Kept for [`Detector::near`].
    english: Layout,
    thai: Layout,
    model: &'static Model,
    /// The Thai lexicon, sorted, to see what a word being typed could become.
    thai_words: Vec<String>,
    pub thresholds: Thresholds,
}

impl Detector {
    pub fn new(english: &Layout, thai: &Layout) -> Self {
        Self::with_model(english, thai, Model::embedded())
    }

    pub fn with_model(english: &Layout, thai: &Layout, model: &'static Model) -> Self {
        Self {
            to_th: Converter::new(english, thai),
            to_en: Converter::new(thai, english),
            english: english.clone(),
            thai: thai.clone(),
            model,
            thai_words: {
                let mut w: Vec<String> = model
                    .lang(Lang::Thai)
                    .lexicon()
                    .map(|(w, _)| w.to_owned())
                    .collect();
                w.sort_unstable();
                w
            },
            thresholds: Thresholds::default(),
        }
    }

    /// Slips of the finger in `lang`, judged on that language's keyboard.
    pub fn near(&self, lang: Lang) -> &'static Near {
        Near::shared(
            lang,
            match lang {
                Lang::Thai => &self.thai,
                Lang::English => &self.english,
            },
        )
    }

    /// Thai text goes to English; Latin text the Thai layout could have typed
    /// goes to Thai.
    pub fn direction(&self, text: &str) -> Option<Direction> {
        if text.chars().any(thai::is_thai) {
            Some(Direction::ToEnglish)
        } else if text.chars().any(|c| self.to_th.maps(c)) {
            Some(Direction::ToThai)
        } else {
            None
        }
    }

    pub fn convert(&self, text: &str, direction: Direction) -> String {
        match direction {
            Direction::ToThai => self.to_th.convert(text),
            Direction::ToEnglish => self.to_en.convert(text),
        }
    }

    /// What the hotkey does: flip toward the other script, no questions asked.
    pub fn manual(&self, text: &str) -> Option<(Direction, String)> {
        let d = self.direction(text)?;
        Some((d, self.convert(text, d)))
    }

    /// What the hotkey does to a selection. A selection often mixes words
    /// that were typed right with ones that were not ("hello l;ylfu"), so
    /// only the words the detector is sure about change, at the strict
    /// [`Thresholds::AUTO`] setting: a short word like "ok" (= นา) stays as
    /// it is. If no word qualifies, the user still asked, so the whole
    /// selection flips like
    /// [`manual`](Self::manual). The direction returned is the last changed
    /// word's: the layout to keep typing in.
    pub fn selection(&self, text: &str) -> Option<(Direction, String)> {
        self.wrong_words(text).or_else(|| self.manual(text))
    }

    /// What Shift+Backspace types over a selection. Words typed in the wrong
    /// layout are flipped and, with `spelling`, every word is then respelled
    /// ([`crate::thai::respell`]: เเ → แ and the like). A selection with
    /// nothing in the wrong layout but Thai typed in the wrong order is only
    /// respelled, keeping its language (the direction is `None`). With
    /// neither, all of it is flipped, as [`Detector::manual`] does.
    pub fn selection_fix(&self, text: &str, spelling: bool) -> Option<(Option<Direction>, String)> {
        let respell = |s: String| {
            if spelling {
                crate::thai::respell_text(&s).unwrap_or(s)
            } else {
                s
            }
        };
        if let Some((d, converted)) = self.wrong_words(text) {
            return Some((Some(d), respell(converted)));
        }
        if let Some(fixed) = crate::thai::respell_text(text).filter(|_| spelling) {
            return Some((None, fixed));
        }
        self.manual(text).map(|(d, s)| (Some(d), s))
    }

    /// The words of `text` typed in the wrong layout, flipped, with the rest
    /// kept; `None` when no word was.
    fn wrong_words(&self, text: &str) -> Option<(Direction, String)> {
        let mut out = String::with_capacity(text.len());
        let mut last = None;
        let mut word = String::new();
        let mut flush = |word: &mut String, out: &mut String| {
            match self.judge_with(word, Thresholds::AUTO).filter(|v| v.flip) {
                Some(v) => {
                    last = Some(v.direction);
                    out.push_str(&v.converted);
                }
                None => out.push_str(word),
            }
            word.clear();
        };
        for c in text.chars() {
            if c.is_whitespace() {
                flush(&mut word, &mut out);
                out.push(c);
            } else {
                word.push(c);
            }
        }
        flush(&mut word, &mut out);
        last.map(|d| (d, out))
    }

    /// Judges one word (no spaces) for suggest and auto mode.
    pub fn judge(&self, word: &str) -> Option<Verdict> {
        self.judge_with(word, self.thresholds)
    }

    /// Judges one word at `thresholds` instead of the detector's own.
    pub fn judge_with(&self, word: &str, thresholds: Thresholds) -> Option<Verdict> {
        self.judge_inner(word, thresholds, false)
    }

    /// Judges a word that is still being typed, for the bubble. Its end has
    /// not come yet: กั and ประเ are fine Thai so far, though neither could
    /// end a word. Two letters are too few to tell the languages apart (ทำ
    /// reads as "me", "gi" as เร), so the bubble waits for a third, as auto
    /// mode does.
    pub fn judge_typing(&self, word: &str, thresholds: Thresholds) -> Option<Verdict> {
        self.judge_inner(word, thresholds, true)
    }

    /// Whether some common Thai word starts with `text`.
    fn starts_thai_word(&self, text: &str) -> bool {
        let i = self.thai_words.partition_point(|w| w.as_str() < text);
        self.thai_words.get(i).is_some_and(|w| w.starts_with(text))
    }

    fn judge_inner(&self, word: &str, thresholds: Thresholds, open: bool) -> Option<Verdict> {
        let direction = self.direction(word)?;
        let converted = self.convert(word, direction);
        let th = self.model.lang(Lang::Thai);
        let th_cost = |t: &str| if open { th.cost_open(t) } else { th.cost(t) };
        let en_cost = |t: &str| english_cost(self.model, t, open);
        // A leading vowel waits for its consonant while the word is typed.
        let check = |t: &str| {
            let t = if open {
                t.trim_end_matches(thai::is_leading)
            } else {
                t
            };
            thai::check(t).is_ok()
        };

        let (margin, allowed) = match direction {
            Direction::ToThai => {
                let margin = en_cost(word) - th_cost(&converted) - thresholds.to_thai;
                // A Thai word in an English shape is still Thai (me.h = ทำให้).
                // While typing, "my-" and "google." are on their way to such
                // a shape when the part before the mark is English.
                let stem = word.trim_end_matches(['.', '-', '\'']);
                let on_its_way = open
                    && stem.len() < word.len()
                    && stem.len() >= 2
                    && !self
                        .judge_inner(stem, thresholds, open)
                        .is_some_and(|v| v.flip);
                let shaped =
                    (english_shape(word) || on_its_way) && !self.starts_thai_word(&converted);
                (
                    margin,
                    !looks_numeric(word)
                        && !shaped
                        && !is_abbreviation(word)
                        && !laughs(word)
                        && !camel_case(word)
                        && check(&converted),
                )
            }
            Direction::ToEnglish => {
                let penalty = if check(word) {
                    0.0
                } else {
                    INVALID_THAI_PENALTY
                };
                let margin = th_cost(word) + penalty - en_cost(&converted) - thresholds.to_english;
                // หรื is on its way to หรือ, whatever "sin" looks like.
                let thai_so_far = open && self.starts_thai_word(word);
                // ๆ and ฯ belong to the word before ("ดี ๆเสนอ"), and look
                // odd at either end of a run: the rest must read as English
                // too. "question" typed on Kedmanee starts with ๆ (q).
                let rest = word.trim_start_matches(['ๆ', 'ฯ']);
                let rest = rest.trim_end_matches(['ๆ', 'ฯ']);
                let marks_alone = rest.len() < word.len()
                    && !rest.is_empty()
                    && !self
                        .judge_inner(rest, thresholds, open)
                        .is_some_and(|v| v.flip);
                (
                    margin,
                    !thai_so_far
                        && !marks_alone
                        && !thai_abbreviation(word)
                        && !thai_laughs(word)
                        && converted.chars().any(|c| c.is_ascii_alphabetic()),
                )
            }
        };
        let n = word.chars().count();
        let min_chars = if open {
            thresholds.min_chars.max(TYPING_MIN_CHARS)
        } else {
            thresholds.min_chars
        };
        // "I" and "a" are words on their own, and a lone Thai letter is not:
        // ร or ฟ by itself is that word typed in the wrong layout.
        let english_letter = !open
            && direction == Direction::ToEnglish
            && n == 1
            && thresholds.min_chars <= 2
            && matches!(converted.as_str(), "i" | "I" | "a" | "A");
        Some(Verdict {
            direction,
            converted,
            margin,
            vetoed: !allowed,
            flip: allowed && (english_letter || (n >= min_chars && margin > 0.0)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn abbreviations_are_sorted_and_lowercase() {
        for &w in ABBREVIATIONS {
            assert!(
                !w.is_empty()
                    && w.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()),
                "abbreviation {w:?} must be non-empty ASCII lowercase/digits"
            );
        }
        for pair in ABBREVIATIONS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "ABBREVIATIONS out of order or duplicated: {:?} >= {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn new_abbreviations_do_not_collide_with_thai_lexicon() {
        let lex: HashSet<&str> = Model::embedded()
            .lang(Lang::Thai)
            .lexicon()
            .map(|(w, _)| w)
            .collect();
        let kd = Converter::new(&Layout::us_qwerty(), &Layout::kedmanee());
        let pd = Converter::new(&Layout::us_qwerty(), &Layout::pattachote());
        // Check every entry added in TC-AUTO-ENTER-051 and known Thai-word exclusions.
        for w in [
            "cvv", "dbd", "dhl", "ebitda", "esg", "glhf", "gsb", "kbank", "nbtc", "nhso", "npc",
            "nsfw", "omw", "pdpa", "ptt", "pttep", "rlhf", "rmf", "scgp", "sft", "spx", "uob",
            "vdo", "vlm",
        ] {
            assert!(ABBREVIATIONS.binary_search(&w).is_ok(), "missing {w}");
            let k_th = kd.convert(w);
            let p_th = pd.convert(w);
            assert!(
                !lex.contains(k_th.as_str()) && !lex.contains(p_th.as_str()),
                "{w} collides with Thai lexicon: kd={k_th} pd={p_th}"
            );
        }
        for forbidden in ["cd", "fb", "gm", "kha", "ok", "pc", "pr", "rd", "wfh"] {
            assert!(
                ABBREVIATIONS.binary_search(&forbidden).is_err(),
                "{forbidden} spells a common Thai word and must stay out of ABBREVIATIONS"
            );
        }
    }
}
