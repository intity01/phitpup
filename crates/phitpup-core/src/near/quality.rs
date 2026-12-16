//! The quality report (ignored test): how often near-miss fixes fire on right words and are right on slips.

use super::Near;
use crate::layouts::Layout;
use crate::model::Lang;

/// How often fixes fire on real words and are right on slips:
/// `cargo test -p phitpup-core --release quality -- --ignored --nocapture`
#[test]
#[ignore]
fn quality() {
    for (lang, layout) in [
        (Lang::Thai, Layout::kedmanee()),
        (Lang::English, Layout::us_qwerty()),
    ] {
        println!("== {lang:?}");
        run(Near::shared(lang, &layout));
    }
}

fn run(n: &Near) {
    let mut words: Vec<(String, u16)> = n
        .list
        .iter()
        .map(|e| (n.spell(n.word(e)), e.cost))
        .collect();
    words.sort_by_key(|x| x.1);
    let t = std::time::Instant::now();
    let mut fired = 0;
    for (w, _) in &words {
        if let Some(f) = n.fix(w) {
            fired += 1;
            if fired < 25 {
                println!("{w} -> {f:?}");
            }
        }
    }
    println!("single: {fired}/{} in {:?}", words.len(), t.elapsed());
    let mut fired = 0;
    let t = std::time::Instant::now();
    for i in 0..2000 {
        let run = format!(
            "{}{}",
            words[(i * 7) % 3000].0,
            words[(i * 13 + 5) % 6000].0
        );
        if n.fix(&run).is_some() {
            fired += 1;
        }
    }
    println!("pairs: {fired}/2000 in {:?}", t.elapsed());
    // One slip in each of the 3000 most common words of 4+ letters.
    let (mut right, mut wrong, mut none) = (0, 0, 0);
    for (k, (w, _)) in words
        .iter()
        .filter(|(w, _)| w.chars().count() >= 4)
        .take(3000)
        .enumerate()
    {
        let mut c: Vec<char> = w.chars().collect();
        let i = 1 + k % (c.len() - 2);
        match k % 3 {
            0 => c.swap(i, i + 1),
            1 => {
                c.remove(i);
            }
            _ => {
                let x = c[i];
                c.insert(i, x);
            }
        }
        let typo: String = c.iter().collect();
        match n.fix(&typo) {
            Some((_, f)) if &f == w => right += 1,
            Some(_) => wrong += 1,
            None => none += 1,
        }
    }
    println!("slips: right {right} wrong {wrong} none {none}");
}
