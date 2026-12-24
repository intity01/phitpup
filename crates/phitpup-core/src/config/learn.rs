//! The learned-word lists: how words get into them, their limits, and forgetting overlong entries.

use super::*;

/// How many times Esc hides a word's suggestion before it is left alone.
pub const DISMISSALS: usize = 3;
/// The most Esc presses `dismissed_words` remembers; older ones are dropped.
/// `accepted_words` and `passed_words` keep as many.
pub(super) const KEEP_DISMISSED: usize = 100;
/// How many times the fix of a word is taken before it is made on its own.
pub const AUTO_AFTER: usize = 5;
/// How many times a word is typed on past before it is the user's own.
pub const OWN_AFTER: usize = 5;
/// The longest text, in characters, that PitPup saves on its own. Thai has no
/// spaces, so a longer "word" may be a whole phrase the user typed.
pub const MAX_LEARNED: usize = 30;
/// The lists PitPup fills on its own; `ignore_words` also holds chosen words.
pub(super) const LEARNED_LISTS: [&str; 6] = [
    "learned_words",
    "dismissed_words",
    "accepted_words",
    "auto_words",
    "passed_words",
    "own_words",
];

/// Adds `word` to `counts` and returns how many times it is there now,
/// keeping the newest [`KEEP_DISMISSED`].
fn count(counts: &mut Vec<String>, word: String) -> usize {
    counts.push(word);
    let extra = counts.len().saturating_sub(KEEP_DISMISSED);
    counts.drain(..extra);
    let last = counts.last().unwrap();
    counts.iter().filter(|w| *w == last).count()
}

/// What is counted about a word before PhitPup does something about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// Esc hid its suggestion (`dismissed_words`).
    Hidden,
    /// Its fix was taken (`accepted_words`).
    Taken,
    /// It was typed on past (`passed_words`).
    Passed,
}

impl Count {
    pub const ALL: [Count; 3] = [Count::Hidden, Count::Taken, Count::Passed];

    /// How many times it takes.
    pub fn of(self) -> usize {
        match self {
            Count::Hidden => DISMISSALS,
            Count::Taken => AUTO_AFTER,
            Count::Passed => OWN_AFTER,
        }
    }
}

impl Config {
    fn counted(&mut self, what: Count) -> &mut Vec<String> {
        match what {
            Count::Hidden => &mut self.dismissed_words,
            Count::Taken => &mut self.accepted_words,
            Count::Passed => &mut self.passed_words,
        }
    }

    /// The words still being counted, each once for each thing that is
    /// counted, with how many times so far.
    pub fn counting(&self) -> Vec<(String, Count, usize)> {
        let mut found: Vec<(String, Count, usize)> = Vec::new();
        let lists = [
            &self.dismissed_words,
            &self.accepted_words,
            &self.passed_words,
        ];
        for (list, what) in lists.into_iter().zip(Count::ALL) {
            for word in list {
                match found.iter_mut().find(|f| f.0 == *word && f.1 == what) {
                    Some(f) => f.2 += 1,
                    None => found.push((word.clone(), what, 1)),
                }
            }
        }
        found
    }

    /// Starts counting `word` from nothing again.
    pub fn forget_count(&mut self, word: &str, what: Count) {
        self.counted(what).retain(|w| w != word);
    }

    /// Forgets every word: the chosen, the learned and the counted.
    pub fn forget_words(&mut self) {
        self.ignore_words.clear();
        self.own_words.clear();
        self.learned_words.clear();
        self.auto_words.clear();
        for what in Count::ALL {
            self.counted(what).clear();
        }
    }

    /// Whether any word is in the settings file.
    pub fn has_words(&self) -> bool {
        let lists = [
            &self.ignore_words,
            &self.own_words,
            &self.learned_words,
            &self.auto_words,
            &self.dismissed_words,
            &self.accepted_words,
            &self.passed_words,
        ];
        lists.iter().any(|l| !l.is_empty())
    }

    /// Leave `word` alone from now on (it moves out of the learned words).
    /// False if it was already there or cannot be stored.
    pub fn ignore(&mut self, word: &str) -> bool {
        let word = word.to_lowercase();
        self.learned_words.retain(|w| *w != word);
        self.dismissed_words.retain(|w| *w != word);
        self.accepted_words.retain(|w| *w != word);
        self.auto_words.retain(|w| *w != word);
        if !storable(&word) || self.ignore_words.contains(&word) {
            return false;
        }
        self.ignore_words.push(word);
        true
    }

    /// A fix was undone: leave `word` alone, unless it is too long to be
    /// saved without being asked. False if nothing changed.
    pub fn reject(&mut self, word: &str) -> bool {
        learnable(&word.to_lowercase()) && self.ignore(word)
    }

    /// Esc hid the suggestion for `word`; the [`DISMISSALS`]th time it is
    /// left alone. False if nothing changed.
    pub fn dismiss(&mut self, word: &str) -> bool {
        let word = word.to_lowercase();
        if !learnable(&word) || self.ignore_words.contains(&word) {
            return false;
        }
        let n = self.dismissed_words.iter().filter(|w| **w == word).count();
        if n + 1 >= DISMISSALS {
            return self.ignore(&word);
        }
        self.dismissed_words.push(word);
        let extra = self.dismissed_words.len().saturating_sub(KEEP_DISMISSED);
        self.dismissed_words.drain(..extra);
        true
    }

    /// The suggestion for `word` was taken: Esc presses and times typed on
    /// past no longer count. With `layout` (a fix of the keyboard layout)
    /// and `learn_auto`, the [`AUTO_AFTER`]th time the word moves to
    /// `auto_words`. False if nothing changed.
    pub fn accepted(&mut self, word: &str, layout: bool) -> bool {
        let word = word.to_lowercase();
        let n = self.dismissed_words.len() + self.passed_words.len();
        self.dismissed_words.retain(|w| *w != word);
        self.passed_words.retain(|w| *w != word);
        let mut changed = self.dismissed_words.len() + self.passed_words.len() != n;
        if self.learn_auto && layout && learnable(&word) && !self.auto_words.contains(&word) {
            if count(&mut self.accepted_words, word.clone()) >= AUTO_AFTER {
                self.accepted_words.retain(|w| *w != word);
                self.auto_words.push(word);
            }
            changed = true;
        }
        changed
    }

    /// PhitPup offered to fix `word` and the user typed on: with
    /// `learn_own`, the [`OWN_AFTER`]th time it moves to `own_words`.
    /// False if nothing changed.
    pub fn passed(&mut self, word: &str) -> bool {
        let word = word.to_lowercase();
        if !self.learn_own || !learnable(&word) || self.own_words.contains(&word) {
            return false;
        }
        if count(&mut self.passed_words, word.clone()) >= OWN_AFTER {
            self.passed_words.retain(|w| *w != word);
            self.own_words.push(word);
        }
        true
    }

    /// A fix made on its own was undone: `word` goes back to being offered,
    /// counting from zero. False if it was not one of `auto_words`.
    pub fn unauto(&mut self, word: &str) -> bool {
        let word = word.to_lowercase();
        let n = self.auto_words.len();
        self.auto_words.retain(|w| *w != word);
        self.accepted_words.retain(|w| *w != word);
        self.auto_words.len() != n
    }

    /// Whether the bubble leaves `word` alone.
    pub fn leaves_alone(&self, word: &str) -> bool {
        let word = word.to_lowercase();
        self.ignore_words.contains(&word) || self.own_words.contains(&word)
    }

    /// Turns `learn_auto` on or off; off forgets its words.
    pub fn set_learn_auto(&mut self, on: bool) {
        self.learn_auto = on;
        if !on {
            self.accepted_words.clear();
            self.auto_words.clear();
        }
    }

    /// Turns `learn_own` on or off; off forgets its words.
    pub fn set_learn_own(&mut self, on: bool) {
        self.learn_own = on;
        if !on {
            self.passed_words.clear();
            self.own_words.clear();
        }
    }

    /// Fix `word` without asking from now on (it moves out of the ignored
    /// words). False if it was already there or cannot be stored.
    pub fn learn_word(&mut self, word: &str) -> bool {
        let word = word.to_lowercase();
        self.ignore_words.retain(|w| *w != word);
        self.passed_words.retain(|w| *w != word);
        self.own_words.retain(|w| *w != word);
        if !learnable(&word) || word.chars().count() < 2 || self.learned_words.contains(&word) {
            return false;
        }
        self.learned_words.push(word);
        true
    }
}

/// Whether `s` can be stored in a settings list.
pub fn storable(s: &str) -> bool {
    !s.trim().is_empty() && !s.contains(['"', '\\', '\n', '\r'])
}

/// Whether PitPup may save `word` on its own.
fn learnable(word: &str) -> bool {
    storable(word) && word.chars().count() <= MAX_LEARNED
}

/// The settings `text` without the entries longer than [`MAX_LEARNED`] in the
/// lists PitPup fills on its own (earlier versions saved them). Every other
/// line is left exactly as it is. `None` if there is nothing to drop.
pub fn forget_long(text: &str) -> Option<String> {
    let mut changed = false;
    let out = text
        .split_inclusive('\n')
        .map(|line| {
            let body = line.trim_end_matches(['\r', '\n']);
            let kept = strip_comment(body)
                .split_once('=')
                .filter(|(key, _)| LEARNED_LISTS.contains(&key.trim()))
                .and_then(|(key, value)| {
                    let words = list(value.trim())?;
                    let kept: Vec<String> = words
                        .iter()
                        .filter(|w| w.chars().count() <= MAX_LEARNED)
                        .map(|w| format_string(w))
                        .collect();
                    (kept.len() < words.len())
                        .then(|| format!("{} = [{}]", key.trim(), kept.join(", ")))
                });
            match kept {
                Some(new) => {
                    changed = true;
                    new + &line[body.len()..]
                }
                None => line.to_string(),
            }
        })
        .collect();
    changed.then_some(out)
}
