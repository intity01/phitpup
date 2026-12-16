//! `train-model` and `eval-detector`.

use std::path::Path;

use phitpup_core::model::{Lang, Model, Trainer};
use phitpup_core::{Detector, Direction, Layout, Thresholds, thai};

use crate::corpus::{self, Word};

mod english;
mod eval;

pub use english::english_words;
use english::*;
pub use eval::eval;

/// Thai weights are ln(1 + freq), so common words count more without
/// drowning out the long tail; English words weigh 1 each.
const MIN_TRIGRAM_THAI: f64 = 2.0;
const MIN_TRIGRAM_ENGLISH: f64 = 2.0;
/// Most frequent Thai words kept as a lexicon in the shipped model.
pub const THAI_LEXICON: usize = 20_000;

/// Trigrams come from the train split only unless `include_test`. The lexicon
/// always comes from the whole corpus: it stands for "words the user will
/// type often", which in real use are known words, so it is judged by the
/// frequency-weighted numbers.
pub fn build(dir: &Path, include_test: bool, thai_lexicon: usize) -> Model {
    let thai_words = corpus::thai(dir);
    let mut th = Trainer::new(Lang::Thai);
    for w in &thai_words {
        if include_test || !w.test {
            th.add(&w.text, (1.0 + w.freq).ln());
        }
    }
    let mut th = th.finish(MIN_TRIGRAM_THAI);

    let total: f64 = thai_words.iter().map(|w| w.freq).sum();
    let mut by_freq: Vec<&Word> = thai_words.iter().collect();
    by_freq.sort_by(|a, b| b.freq.total_cmp(&a.freq).then_with(|| a.text.cmp(&b.text)));
    th.set_lexicon(
        by_freq
            .iter()
            .take(thai_lexicon)
            .map(|w| (w.text.clone(), w.freq / total)),
    );

    let mut en = Trainer::new(Lang::English);
    for w in corpus::english(dir) {
        if include_test || !w.test {
            en.add(&w.text, 1.0);
        }
    }
    let mut en = en.finish(MIN_TRIGRAM_ENGLISH);
    // Words typed every day that the trigrams alone take for odd English
    // (cpu, pdf, idk): as common as the dictionary's most common words.
    let p = (-ENGLISH_LEXICON_BITS).exp2();
    let mut lexicon: std::collections::HashMap<String, f64> = scowl(dir, ENGLISH_LEXICON_LEVELS)
        .into_iter()
        .map(|(w, bits)| (w, (-bits).exp2()))
        .collect();
    for w in ENGLISH_COMMON {
        lexicon.insert((*w).to_owned(), p);
    }
    en.set_lexicon(lexicon);
    Model::new(th, en)
}

pub fn train(root: &Path) {
    let model = build(&root.join("corpus"), true, THAI_LEXICON);
    let bytes = model.to_bytes();
    let dest = root.join("crates/phitpup-core/src/model.bin");
    std::fs::write(&dest, &bytes).expect("write model.bin");
    println!(
        "wrote {} ({} KB; trigrams: thai {}, english {}; thai lexicon {})",
        dest.display(),
        bytes.len() / 1024,
        model.lang(Lang::Thai).trigram_count(),
        model.lang(Lang::English).trigram_count(),
        model.lang(Lang::Thai).lexicon_len(),
    );
}
