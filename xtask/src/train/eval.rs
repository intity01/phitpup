//! `eval-detector`: how often the detector fixes a real slip and how often it changes a right word.

use super::*;

/// One test case: what was typed, what the user meant, how often it occurs.
struct Case {
    typed: String,
    meant: String,
    weight: f64,
}

struct Scored {
    typed: String,
    converted: String,
    margin: f32,
    vetoed: bool,
    len: usize,
    weight: f64,
    right_text: bool,
}

pub fn eval(root: &Path, thai_lexicon: usize) {
    println!("Thai lexicon: {thai_lexicon} words");
    let dir = root.join("corpus");
    // Train without the held-out words so the numbers mean something.
    let model: &'static Model = Box::leak(Box::new(build(&dir, false, thai_lexicon)));
    let thai_words: Vec<Word> = corpus::thai(&dir).into_iter().filter(|w| w.test).collect();
    let english_words: Vec<Word> = corpus::english(&dir)
        .into_iter()
        .filter(|w| w.test)
        .collect();

    let bad: Vec<&str> = thai_words
        .iter()
        .filter(|w| thai::check(&w.text).is_err())
        .map(|w| w.text.as_str())
        .collect();
    let bad_weight: f64 = thai_words
        .iter()
        .filter(|w| thai::check(&w.text).is_err())
        .map(|w| w.freq)
        .sum();
    let all_weight: f64 = thai_words.iter().map(|w| w.freq).sum();
    println!(
        "Thai rules reject {} of {} held-out words ({:.3}% by frequency), e.g. {:?}",
        bad.len(),
        thai_words.len(),
        100.0 * bad_weight / all_weight,
        &bad[..bad.len().min(12)]
    );

    let en = Layout::us_qwerty();
    for th in [Layout::kedmanee(), Layout::pattachote()] {
        let mut det = Detector::with_model(&en, &th, model);
        // Raw margins; `report` applies the thresholds it sweeps.
        det.thresholds = Thresholds {
            to_thai: 0.0,
            to_english: 0.0,
            min_chars: 0,
        };
        println!("\n== {} ==", th.name());

        // Thai meant, typed on the English layout / English meant, typed on Thai.
        let mut thai_on_en = Vec::new();
        let mut thai_ok = Vec::new();
        for w in &thai_words {
            let typed = det.convert(&w.text, Direction::ToEnglish);
            if det.convert(&typed, Direction::ToThai) == w.text {
                thai_on_en.push(Case {
                    typed,
                    meant: w.text.clone(),
                    weight: w.freq,
                });
            }
            thai_ok.push(Case {
                typed: w.text.clone(),
                meant: w.text.clone(),
                weight: w.freq,
            });
        }
        let mut en_on_th = Vec::new();
        let mut en_ok = Vec::new();
        for w in &english_words {
            let typed = det.convert(&w.text, Direction::ToThai);
            if det.convert(&typed, Direction::ToEnglish) == w.text {
                en_on_th.push(Case {
                    typed,
                    meant: w.text.clone(),
                    weight: 1.0,
                });
            }
            en_ok.push(Case {
                typed: w.text.clone(),
                meant: w.text.clone(),
                weight: 1.0,
            });
        }

        let score = |cases: &[Case]| -> Vec<Scored> {
            cases
                .iter()
                .filter_map(|c| {
                    let v = det.judge(&c.typed)?;
                    Some(Scored {
                        typed: c.typed.clone(),
                        right_text: v.converted == c.meant,
                        converted: v.converted,
                        margin: v.margin,
                        vetoed: v.vetoed,
                        len: c.typed.chars().count(),
                        weight: c.weight,
                    })
                })
                .collect()
        };

        report("ToThai", &score(&thai_on_en), &score(&en_ok));
        report("ToEnglish", &score(&en_on_th), &score(&thai_ok));
        midword(&det, &thai_on_en, &en_ok, "ToThai");
        midword(&det, &en_on_th, &thai_ok, "ToEnglish");
    }
}

/// Switching partway through a word: for each setting, how many words typed
/// in the wrong layout are fixed before they end (with the right text so
/// far), and how many typed right would be switched at some point.
fn midword(det: &Detector, positives: &[Case], negatives: &[Case], name: &str) {
    let first_flip = |typed: &str, t: Thresholds| -> Option<(usize, String)> {
        let chars: Vec<char> = typed.chars().collect();
        (1..=chars.len()).find_map(|n| {
            let p: String = chars[..n].iter().collect();
            det.judge_typing(&p, t)
                .filter(|v| v.flip)
                .map(|v| (n, v.converted))
        })
    };
    println!("{name} mid-word: min  thr   fixed  fixed(freq)  wrong  wrong(freq)");
    for min_chars in [3usize, 4, 5] {
        for thr in [1.5f32, 2.0, 2.5, 3.0, 4.0] {
            let t = Thresholds {
                to_thai: thr,
                to_english: thr,
                min_chars,
            };
            let (mut hit, mut hit_w, mut all_w) = (0usize, 0.0, 0.0);
            for c in positives {
                all_w += c.weight;
                if let Some((n, conv)) = first_flip(&c.typed, t)
                    && c.meant.chars().take(n).collect::<String>() == conv
                {
                    hit += 1;
                    hit_w += c.weight;
                }
            }
            let (mut bad, mut bad_w, mut neg_w) = (0usize, 0.0, 0.0);
            let mut examples = Vec::new();
            for c in negatives {
                neg_w += c.weight;
                if let Some((n, conv)) = first_flip(&c.typed, t) {
                    bad += 1;
                    bad_w += c.weight;
                    if examples.len() < 8 {
                        let p: String = c.typed.chars().take(n).collect();
                        examples.push(format!("{}:{p}→{conv}", c.typed));
                    }
                }
            }
            println!(
                "              {min_chars}  {thr:.1}  {:6.2}%  {:6.2}%   {:6.3}%  {:7.4}%  {}",
                100.0 * hit as f64 / positives.len() as f64,
                100.0 * hit_w / all_w,
                100.0 * bad as f64 / negatives.len() as f64,
                100.0 * bad_w / neg_w,
                examples.join(" ")
            );
        }
    }
}

/// Recall on `positives` and false-positive rate on `negatives` across thresholds.
fn report(name: &str, positives: &[Scored], negatives: &[Scored]) {
    println!(
        "{name}: {} positives, {} negatives",
        positives.len(),
        negatives.len()
    );
    println!("  min_len  thr   recall  recall(freq)  false+   false+(freq)");
    for min_len in [2usize, 3, 4] {
        for t in [0.0f32, 0.5, 1.0, 1.5, 2.0, 3.0] {
            let pass = |s: &&Scored| !s.vetoed && s.len >= min_len && s.margin > t;
            let rate = |set: &[Scored], need_right: bool, weighted: bool| -> f64 {
                let w = |s: &Scored| if weighted { s.weight } else { 1.0 };
                let total: f64 = set.iter().map(w).sum();
                let hit: f64 = set
                    .iter()
                    .filter(pass)
                    .filter(|s| !need_right || s.right_text)
                    .map(w)
                    .sum();
                100.0 * hit / total.max(1e-9) + 0.0
            };
            println!(
                "  {min_len:>7}  {t:>3.1}  {:>6.2}%  {:>11.2}%  {:>6.3}%  {:>11.4}%",
                rate(positives, true, false),
                rate(positives, true, true),
                rate(negatives, false, false),
                rate(negatives, false, true),
            );
        }
    }

    // The most costly mistakes at the auto-mode setting.
    let (min_len, t) = (3, 1.5);
    let mut missed: Vec<&Scored> = positives
        .iter()
        .filter(|s| s.len >= min_len && (s.vetoed || s.margin <= t || !s.right_text))
        .collect();
    missed.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    let mut wrong: Vec<&Scored> = negatives
        .iter()
        .filter(|s| s.len >= min_len && !s.vetoed && s.margin > t)
        .collect();
    wrong.sort_by(|a, b| {
        b.weight
            .total_cmp(&a.weight)
            .then(b.margin.total_cmp(&a.margin))
    });
    let show = |v: &[&Scored]| -> String {
        v.iter()
            .take(15)
            .map(|s| {
                format!(
                    "{}→{} ({:+.1}{})",
                    s.typed,
                    s.converted,
                    s.margin,
                    if s.vetoed { " veto" } else { "" }
                )
            })
            .collect::<Vec<_>>()
            .join("  ")
    };
    println!("  missed:  {}", show(&missed));
    println!("  false+:  {}", show(&wrong));
}
