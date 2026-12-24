//! What the fixer offers while typing: suggestions, spelling, Caps Lock, doubled words and capitals.

use super::*;

#[test]
fn suggests_while_typing_and_accepts() {
    let d = det();
    let mut f = Fixer::new();
    f.typed("hello l");
    assert_eq!(f.suggestion(&d, &[]), None, "too early to tell");
    f.typed(";ylfu");
    let s = f.suggestion(&d, &[]).unwrap();
    assert_eq!(s.word, "l;ylfu");
    assert_eq!(
        s.edit,
        Edit {
            erase: "l;ylfu".into(),
            insert: "สวัสดี".into(),
            switch_to: Lang::Thai
        }
    );
    assert_eq!(f.accept(&s), Some(s.edit.clone()));
    assert_eq!(f.text(), "hello สวัสดี");
}

#[test]
fn thai_typed_on_purpose_gets_no_english_bubble_on_the_way() {
    let d = det();
    for word in ["กับ", "หรือ", "เรื่อง", "ประเทศ", "อะไร", "ระบบ", "ทำให้", "ที่สุด"]
    {
        let mut f = Fixer::new();
        for c in word.chars() {
            f.typed(&c.to_string());
            assert_eq!(f.suggestion(&d, &[]), None, "{word} at {}", f.text());
        }
    }
    // English typed on the Thai layout is still caught as it is typed.
    let mut f = Fixer::new();
    f.typed("้ำสส");
    assert_eq!(f.suggestion(&d, &[]).unwrap().edit.insert, "hell");
}

#[test]
fn a_run_of_thai_then_latin_is_judged_from_the_switch() {
    let d = det();
    let mut f = Fixer::new();
    f.typed("คือl;ylfu");
    let s = f.suggestion(&d, &[]).unwrap();
    assert_eq!(
        (s.word.as_str(), s.edit.insert.as_str()),
        ("l;ylfu", "สวัสดี")
    );
    assert_eq!(s.edit.delete(), 6);
    for typed in ["ใช้app", "เปิดExcel", "ดูyoutube"] {
        let mut f = Fixer::new();
        f.typed(typed);
        assert_eq!(f.suggestion(&d, &[]), None, "{typed}");
    }
}

#[test]
fn contractions_and_chat_are_not_slips() {
    let d = det();
    for word in [
        "don't", "can't", "isn't", "we'll", "you're", "they've", "haha", "hehe", "bruh",
    ] {
        let mut f = Fixer::new();
        f.slips = true;
        for c in word.chars() {
            f.typed(&c.to_string());
            assert_eq!(f.suggestion(&d, &[]), None, "{word} at {}", f.text());
        }
    }
}

#[test]
fn thai_after_a_number_or_mention_is_judged_alone() {
    let d = Detector::new(&Layout::us_qwerty(), &Layout::pattachote());
    for typed in ["5โมง", "3ชม.", "@สมชาย"] {
        let mut f = Fixer::new();
        for c in typed.chars() {
            f.typed(&c.to_string());
            assert_eq!(f.suggestion(&d, &[]), None, "{typed} at {}", f.text());
        }
    }
}

#[test]
fn no_suggestion_for_right_words_or_after_space() {
    let d = det();
    let mut f = Fixer::new();
    f.typed("hello");
    assert_eq!(f.suggestion(&d, &[]), None);
    f.reset();
    f.typed("l;ylfu ");
    assert_eq!(f.suggestion(&d, &[]), None);
}

#[test]
fn stale_suggestion_is_refused() {
    let d = det();
    let mut f = Fixer::new();
    f.typed("l;ylfu");
    let s = f.suggestion(&d, &[]).unwrap();
    f.typed("x");
    assert_eq!(f.accept(&s), None);
    f.backspace();
    f.reset();
    f.typed("al;ylfu");
    assert_eq!(f.accept(&s), None, "word must start at a boundary");
}

#[test]
fn hotkey_right_after_accept_undoes_it() {
    let d = det();
    let mut f = Fixer::new();
    let mut screen = String::from("hello l;ylfu");
    f.typed(&screen);
    let s = f.suggestion(&d, &[]).unwrap();
    apply(&mut screen, &f.accept(&s).unwrap());
    assert_eq!(screen, "hello สวัสดี");

    let e = f.hotkey(&d).unwrap();
    apply(&mut screen, &e);
    assert_eq!(screen, "hello l;ylfu");
    assert_eq!(e.switch_to, Lang::English);
    assert_eq!(f.text(), screen);

    // Typing after Tab keeps the fix: the hotkey works as usual again.
    f.typed(" ");
    let e = f.hotkey(&d).unwrap();
    assert_eq!(e.insert, "สวัสดี ");
}

#[test]
fn spelling_fix_is_offered_only_when_on_and_undoes_in_thai() {
    let d = det();
    let mut f = Fixer::new();
    let mut screen = String::from("ไป เเม่");
    f.typed(&screen);
    assert_eq!(f.suggestion(&d, &[]), None, "off by default");
    f.spelling = true;
    let s = f.suggestion(&d, &[]).unwrap();
    assert_eq!(s.kind, Kind::Spelling);
    assert_eq!(s.edit.insert, "แม่");
    apply(&mut screen, &f.accept(&s).unwrap());
    assert_eq!(screen, "ไป แม่");

    let e = f.hotkey(&d).unwrap();
    apply(&mut screen, &e);
    assert_eq!(screen, "ไป เเม่");
    assert_eq!(e.switch_to, Lang::Thai, "still typing Thai");
    assert_eq!(f.take_rejected().as_deref(), Some("เเม่"));
}

#[test]
fn auto_mode_respells_on_space() {
    let d = det();
    let mut f = Fixer::new();
    f.spelling = true;
    f.typed("ทํางาน");
    let e = f.auto(&d, " ", |_| false, &[]).unwrap();
    assert_eq!(e.insert, "ทำงาน ");
    assert_eq!(e.switch_to, Lang::Thai);
    assert_eq!(f.text(), "ทำงาน ");
}

#[test]
fn caps_lock_slip_is_fixed_and_doubled_word_offered() {
    let d = det();
    let mut f = Fixer::new();
    f.typos = true;
    let mut screen = String::from("say hELLO");
    f.typed(&screen);
    let s = f.suggestion(&d, &[]).unwrap();
    assert_eq!((s.kind, s.edit.insert.as_str()), (Kind::Caps, "Hello"));
    apply(&mut screen, &f.accept(&s).unwrap());
    assert_eq!(screen, "say Hello");

    let mut f = Fixer::new();
    f.typos = true;
    let mut screen = String::from("I saw the the");
    f.typed(&screen);
    let s = f.suggestion(&d, &[]).unwrap();
    assert_eq!(s.kind, Kind::Doubled);
    apply(&mut screen, &f.accept(&s).unwrap());
    assert_eq!(screen, "I saw the");
    let e = f.hotkey(&d).unwrap();
    apply(&mut screen, &e);
    assert_eq!(screen, "I saw the the", "undo");
    assert_eq!(e.switch_to, Lang::English);

    // Off unless asked for, and never automatic for doubled words.
    let mut f = Fixer::new();
    f.typed("the the");
    assert_eq!(f.suggestion(&d, &[]), None);
    f.typos = true;
    assert_eq!(f.auto(&d, " ", |_| false, &[]), None);
}

#[test]
fn thai_slip_is_offered_but_never_automatic() {
    let d = det();
    let mut f = Fixer::new();
    f.slips = true;
    let mut screen = String::from("วันนี้ ส้วสดี");
    f.typed(&screen);
    let s = f.suggestion(&d, &[]).unwrap();
    assert_eq!((s.kind, s.word.as_str()), (Kind::Slip, "ส้วสดี"));
    apply(&mut screen, &f.accept(&s).unwrap());
    assert_eq!(screen, "วันนี้ สวัสดี");

    let mut f = Fixer::new();
    f.slips = true;
    f.typed("ส้วสดี");
    assert_eq!(f.auto(&d, " ", |_| false, &[]), None);
    f.slips = false;
    assert_eq!(f.suggestion(&d, &[]), None);
}

#[test]
fn capitalised_slip_only_at_a_sentence_start() {
    let d = det();
    let offered = |text: &str| {
        let mut f = Fixer::new();
        f.slips = true;
        f.typed(text);
        f.suggestion(&d, &[]).map(|s| s.edit.insert)
    };
    assert_eq!(offered("Teh").as_deref(), Some("The"));
    assert_eq!(offered("Done. Teh").as_deref(), Some("The"));
    assert_eq!(offered("ok?  Becuase").as_deref(), Some("Because"));
    assert_eq!(offered("I met Teh"), None, "a name, maybe");
    assert_eq!(offered("Done. TEh"), None);
}
