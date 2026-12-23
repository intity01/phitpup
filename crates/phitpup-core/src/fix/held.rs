//! How much of what was typed a field really holds.
//!
//! Plain Windows edit boxes (classic Notepad, rich edit) check Thai as it
//! is typed and quietly refuse a mark that cannot follow the character
//! before it: "meeting" typed on the Thai layout is ทำำะรืเ, but the box
//! keeps only one ำ. The fixer counts keys, so it would erase one character
//! too many (the space before the word). [`held`] compares what was typed
//! with the text the field shows and says how many characters to erase.

use crate::thai::{Class, class};

/// Whether a field that checks Thai could have refused any of `typed`.
pub fn may_be_refused(typed: &str) -> bool {
    let typed: Vec<char> = typed.chars().collect();
    refusable(&typed).contains(&true)
}

/// For each character, whether a field that checks Thai could have refused
/// it. A mark or ำ always fits after a consonant (not ฤ ฦ, which take none),
/// and on top of a mark that itself fits when Thai is written so (ที่, น้ำ,
/// สิทธิ์). What came before the first character is not known.
fn refusable(typed: &[char]) -> Vec<bool> {
    let mut out: Vec<bool> = Vec::with_capacity(typed.len());
    for (i, &c) in typed.iter().enumerate() {
        let mark = matches!(
            class(c),
            Class::AboveBelow
                | Class::Tone
                | Class::Maitaikhu
                | Class::Thanthakhat
                | Class::Nikhahit
        ) || c == 'ำ';
        let fits = i.checked_sub(1).is_some_and(|p| {
            let b = typed[p];
            let base = class(b) == Class::Consonant && !matches!(b, 'ฤ' | 'ฦ');
            let stacks = match class(c) {
                Class::Tone => class(b) == Class::AboveBelow && b != '\u{0E3A}',
                Class::Thanthakhat => matches!(b, 'ิ' | 'ุ'),
                _ => c == 'ำ' && class(b) == Class::Tone,
            };
            base || stacks && !out[p]
        });
        out.push(mark && !fits);
    }
    out
}

/// How many characters of `typed`, which was typed right before the caret,
/// the field holds, given `before`, its text before the caret (only its end
/// is looked at). The field must show `typed` with only marks left out that
/// it could have refused ([`refusable`]); then the answer is `typed`'s
/// length less those marks. `None` if it shows something else, such as a
/// key that has not reached it yet: the caller then erases as typed.
pub fn held(typed: &str, before: &str) -> Option<usize> {
    let typed: Vec<char> = typed.chars().collect();
    let m = typed.len();
    let refusable = refusable(&typed);
    let field: Vec<char> = before.chars().rev().take(m).collect(); // reversed
    // fits[j][k]: typed[j..] can be exactly the field's last k characters.
    let mut fits = vec![vec![false; m + 1]; m + 1];
    fits[m][0] = true;
    for j in (0..m).rev() {
        for k in 0..=m - j {
            // The character the field shows k from the caret is field[k - 1].
            let kept = k > 0 && field.get(k - 1) == Some(&typed[j]) && fits[j + 1][k - 1];
            fits[j][k] = kept || (refusable[j] && fits[j + 1][k]);
        }
    }
    // The fewest refused marks: a field that holds all of it says so.
    (0..=m).rev().find(|&k| fits[0][k])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_that_holds_everything() {
        assert_eq!(held("ทำำะรืเ", "พรุ่งนี้มี ทำำะรืเ"), Some(7));
        assert_eq!(held("l;ylfu", "hello l;ylfu"), Some(6));
        assert_eq!(held("", "anything"), Some(0));
    }

    #[test]
    fn notepad_keeps_one_of_two_sara_am() {
        // "meeting" on the Thai layout, as Notepad shows it.
        assert_eq!(held("ทำำะรืเ", "พรุ่งนี้มี ทำะรืเ"), Some(6));
        // "see": the refused ำ is the last key.
        assert_eq!(held("หำำ", "I หำ"), Some(2));
        // "hello": a tone mark cannot start a word either.
        assert_eq!(held("้ำสสน", "say สสน"), Some(3));
    }

    #[test]
    fn never_explains_a_mark_after_a_consonant() {
        // ำ fits after ท, so a missing one has not reached the field yet.
        assert_eq!(held("ทำ", "x ท"), None);
        assert_eq!(held("ก่", "x ก"), None);
    }

    #[test]
    fn something_else_in_the_field() {
        assert_eq!(held("ทำำะรืเ", "x ทำะรืเก"), None);
        assert_eq!(held("hello", "hell"), None);
        assert_eq!(held("abc", ""), None);
    }

    #[test]
    fn a_mark_that_fits_is_still_on_its_way() {
        // Erasing one too few would leave a letter behind.
        assert_eq!(held("ที่", "x ที"), None);
        assert_eq!(held("น้ำ", "x น้"), None);
        assert_eq!(held("สิทธิ์", "x สิทธิ"), None);
    }

    #[test]
    fn ru_and_lu_take_no_marks() {
        // "And" and "Ahead" typed on the Thai layout.
        assert_eq!(held("ฤืก", "x ฤก"), Some(2));
        assert_eq!(held("ฤ้ำฟก", "x ฤฟก"), Some(3));
    }

    #[test]
    fn may_be_refused_only_marks_that_do_not_fit() {
        for typed in ["ำำ", "้", "ฤื", "กำิ่", "กะ้"] {
            assert!(may_be_refused(typed), "{typed}");
        }
        for typed in ["กำ", "กำะ", "ที่", "น้ำ", "สิทธิ์", "ab"] {
            assert!(!may_be_refused(typed), "{typed}");
        }
    }
}
