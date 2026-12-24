//! Tests of the fixer: the hotkey, auto mode, learning, and where words start.

use super::*;
use crate::Layout;

mod offers;

fn det() -> Detector {
    Detector::new(&Layout::us_qwerty(), &Layout::kedmanee())
}

/// Applies an edit to `screen` the way the front end would.
fn apply(screen: &mut String, e: &Edit) {
    for _ in 0..e.delete() {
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
            erase: "l;ylfu ".into(),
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
    assert_eq!(e.delete(), 6);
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
            erase: "l;ylfu".into(),
            insert: "สวัสดี\n".into(),
            switch_to: Lang::Thai,
        }
    );
    assert_eq!(f.text(), "สวัสดี\n");

    let undo = f.hotkey(&d).unwrap();
    assert_eq!(
        undo,
        Edit {
            erase: "สวัสดี\n".into(),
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

#[test]
fn a_letter_and_a_backspace_still_count_as_keys() {
    let mut f = Fixer::new();
    f.typed("a");
    let (epoch, keys) = (f.epoch(), f.keys());
    f.typed("a");
    f.backspace();
    assert_eq!((f.text().as_str(), f.epoch()), ("a", epoch));
    assert_ne!(f.keys(), keys, "an answer about the text is out of date");
}

#[test]
fn an_erased_letter_does_not_make_a_piece() {
    let d = det();
    // "ll" and a Backspace: the app may still hold both.
    let mut f = Fixer::new();
    f.typed("ll");
    f.backspace();
    assert!(f.shorter());
    assert!(!f.text_before(Some('l')));
    f.typed(";ylfu");
    assert!(!f.shorter());
    assert_eq!(f.suggestion(&d, &[]).unwrap().edit.insert, "สวัสดี");

    // Typed past what was erased, a piece of a word is still known as one.
    let mut f = Fixer::new();
    f.typed("ืื");
    f.backspace();
    f.typed("่อ");
    assert!(!f.shorter());
    assert!(f.suggestion(&d, &[]).is_some(), "judged alone, it is wrong");
    assert!(f.text_before(Some('พ')));
    assert_eq!(f.suggestion(&d, &[]), None);
}
