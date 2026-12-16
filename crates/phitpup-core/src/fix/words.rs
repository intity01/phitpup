//! Where a word starts, and whether the detector or the learned list wants it fixed.

use super::*;

/// The fix for `word`: always for a learned word, otherwise when the
/// detector says so at `thresholds`. `typing` is for the bubble, which
/// judges the word before it is finished.
pub(super) fn judge(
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

pub(super) fn target(direction: Direction) -> Lang {
    match direction {
        Direction::ToThai => Lang::Thai,
        Direction::ToEnglish => Lang::English,
    }
}

/// Start of the last word, or of its last part when it runs Thai and Latin
/// letters together: in "ไฟล์pdf" and "คือl;ylfu" the layout was switched
/// on purpose partway, so only the part after the switch is judged.
pub(super) fn last_word(chars: &[char]) -> Option<usize> {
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
pub(super) fn word_start(chars: &[char], n: usize) -> Option<usize> {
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
