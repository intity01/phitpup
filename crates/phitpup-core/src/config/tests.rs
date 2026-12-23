//! Tests of the settings file: the template, parsing, writing and the learned lists.

use super::learn::{KEEP_DISMISSED, LEARNED_LISTS};
use super::*;

#[test]
fn template_is_the_default() {
    assert_eq!(Config::parse(TEMPLATE), (Config::default(), vec![]));
}

#[test]
fn reads_every_setting() {
    let (c, problems) = Config::parse(
        "mode = \"suggest\" # bubble\noff_in_fullscreen=false\n\
             off_apps = [\"Game.exe\", \"x # y.exe\",]\nquiet_apps = []\n",
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(c.mode, Mode::Suggest);
    assert!(!c.off_in_fullscreen);
    assert_eq!(c.off_apps, ["game.exe", "x # y.exe"]);
    assert!(c.quiet_apps.is_empty());
}

#[test]
fn bad_lines_keep_defaults_and_are_reported() {
    let (c, problems) = Config::parse(
        "mode = suggest\noff_in_fullscreen = yes\ncolour = \"red\"\n[section]\noff_apps = [game.exe]\n",
    );
    assert_eq!(c, Config::default());
    assert_eq!(problems.len(), 5, "{problems:?}");
    assert!(problems[2].contains("unknown setting `colour`"));
}

#[test]
fn reads_keys_and_words() {
    let (c, problems) = Config::parse(
        "hotkey = \"ctrl+shift+space\"
accept_key = \"right\"
ignore_words = [\"GDP\", \"แหก\"]
",
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(c.hotkey, Hotkey::new(true, true, false, 0x20));
    assert_eq!(c.accept_key.vk, 0x27);
    assert_eq!(c.ignore_words, ["gdp", "แหก"]);

    let (c, problems) = Config::parse(
        "hotkey = \"shift+a\"
accept_key = \"shift+backspace\"",
    );
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert_eq!((c.hotkey, c.accept_key), (Hotkey::FIX, Hotkey::ACCEPT));
}

#[test]
fn taking_a_fix_five_times_makes_it_automatic() {
    let mut c = Config::default();
    assert!(!c.accepted("l;ylfu", true), "off unless turned on");
    assert!(c.accepted_words.is_empty());
    c.set_learn_auto(true);
    for _ in 1..AUTO_AFTER {
        assert!(c.accepted("L;ylfu", true));
    }
    assert!(c.auto_words.is_empty());
    assert!(!c.accepted("teh", false), "only layout fixes count");
    assert!(c.accepted("l;ylfu", true));
    assert_eq!(c.auto_words, ["l;ylfu"]);
    assert!(c.accepted_words.is_empty());
    assert!(c.unauto("l;ylfu") && !c.unauto("l;ylfu"));
    assert!(c.auto_words.is_empty());
    c.accepted("muj", true);
    c.set_learn_auto(false);
    assert!(c.accepted_words.is_empty() && c.auto_words.is_empty());
}

#[test]
fn typing_on_past_five_times_makes_it_yours() {
    let mut c = Config::default();
    assert!(!c.passed("jira"), "off unless turned on");
    c.set_learn_own(true);
    for _ in 1..OWN_AFTER {
        assert!(c.passed("Jira"));
    }
    assert!(!c.leaves_alone("jira"));
    assert!(c.accepted("jira", true), "taking the fix starts over");
    assert!(c.passed_words.is_empty());
    for _ in 0..OWN_AFTER {
        c.passed("jira");
    }
    assert!(c.leaves_alone("JIRA") && !c.passed("jira"));
    assert!(c.learn_word("jira"), "a kept hotkey fix wins");
    assert!(!c.leaves_alone("jira"));
    c.passed("gdp");
    c.set_learn_own(false);
    assert!(c.passed_words.is_empty() && c.own_words.is_empty());
}

#[test]
fn write_to_round_trips() {
    let c = Config {
        mode: Mode::Manual,
        language: Language::Thai,
        off_in_fullscreen: false,
        off_apps: vec!["game.exe".into()],
        quiet_apps: vec!["notes.exe".into(), "x # y.exe".into()],
        bubble_apps: vec!["antigravity.exe".into()],
        ignore_words: vec!["gdp".into()],
        learned_words: vec!["muj".into()],
        dismissed_words: vec!["เด้อ".into(), "เด้อ".into()],
        learn: false,
        learn_auto: true,
        accepted_words: vec!["l;ylfu".into()],
        auto_words: vec!["muj".into()],
        learn_own: true,
        passed_words: vec!["ฟะืก".into()],
        own_words: vec!["jira".into()],
        underline: true,
        spelling: false,
        typos: false,
        slips: false,
        bubble_above: true,
        show_language: false,
        switch_midword: false,
        double_shift: true,
        remind_updates: false,
        hotkey: Hotkey::parse("ctrl+backslash").unwrap(),
        accept_key: Hotkey::ACCEPT,
    };
    let text = c.write_to(TEMPLATE);
    assert_eq!(Config::parse(&text), (c, vec![]));
    assert_eq!(text.lines().count(), TEMPLATE.lines().count());
    assert!(!storable("a\"b") && !storable(" ") && storable("แหก"));
}

#[test]
fn long_text_is_never_learned() {
    let long = "ก".repeat(MAX_LEARNED + 1);
    let mut c = Config::default();
    c.set_learn_auto(true);
    c.set_learn_own(true);
    for _ in 0..AUTO_AFTER.max(OWN_AFTER).max(DISMISSALS) {
        c.dismiss(&long);
        c.accepted(&long, true);
        c.passed(&long);
    }
    assert!(!c.learn_word(&long) && !c.reject(&long));
    let mut expected = Config::default();
    expected.set_learn_auto(true);
    expected.set_learn_own(true);
    assert_eq!(c, expected);
}

#[test]
fn long_text_limit_counts_characters_and_allows_thirty() {
    let word = "ก".repeat(MAX_LEARNED);
    let mut c = Config::default();
    c.set_learn_auto(true);
    c.set_learn_own(true);
    assert!(c.learn_word(&word));
    assert_eq!(c.learned_words, std::slice::from_ref(&word));
    assert!(c.reject(&word));
    assert_eq!(c.ignore_words, std::slice::from_ref(&word));
    let other = "ข".repeat(MAX_LEARNED);
    assert!(c.dismiss(&other) && c.passed(&other));
    assert_eq!((c.dismissed_words.len(), c.passed_words.len()), (1, 1));
    assert!(c.dismiss(&other) && c.dismiss(&other), "the third Esc");
    assert_eq!(c.ignore_words, [word.clone(), other.clone()]);
    assert!(c.accepted(&other, true));
    assert_eq!(c.accepted_words, [other]);
}

#[test]
fn long_text_saved_earlier_is_dropped_on_load() {
    let long = "x".repeat(MAX_LEARNED + 1);
    let keep = "ก".repeat(MAX_LEARNED);
    let head = "# mine\r\nmode = what # a bad line stays\r\n";
    let mut text = format!("{head}ignore_words = [\"{long}\"] # chosen\r\n");
    for key in LEARNED_LISTS {
        text += &format!("{key} = [\"{long}\", \"{keep}\"]\r\n");
    }
    let out = forget_long(&text).unwrap();
    let (c, _) = Config::parse(&out);
    for words in [
        &c.learned_words,
        &c.dismissed_words,
        &c.accepted_words,
        &c.auto_words,
        &c.passed_words,
        &c.own_words,
    ] {
        assert_eq!(words, std::slice::from_ref(&keep));
    }
    assert_eq!(c.ignore_words, std::slice::from_ref(&long));
    assert!(out.starts_with(&format!("{head}ignore_words = [\"{long}\"] # chosen\r\n")));
    assert_eq!(forget_long(&out), None);
    assert_eq!(forget_long(TEMPLATE), None);
}

#[test]
fn long_text_the_user_chose_is_kept() {
    let long = "ก".repeat(MAX_LEARNED + 20);
    let mut c = Config::default();
    assert!(c.ignore(&long));
    assert_eq!(c.ignore_words, std::slice::from_ref(&long));
    let text = c.write_to(TEMPLATE);
    assert_eq!(forget_long(&text), None);
    assert_eq!(Config::parse(&text).0.ignore_words, [long]);
}

#[test]
fn esc_three_times_leaves_a_word_alone() {
    let mut c = Config::default();
    assert!(c.dismiss("Jira") && c.dismiss("jira"));
    assert_eq!(c.dismissed_words, ["jira", "jira"]);
    assert!(c.dismiss("JIRA"));
    assert_eq!(c.ignore_words, ["jira"]);
    assert!(c.dismissed_words.is_empty());
    assert!(!c.dismiss("jira"));

    // Taking the fix starts the count again.
    assert!(c.dismiss("teh") && c.dismiss("teh"));
    assert!(c.accepted("teh", false) && !c.accepted("teh", false));
    assert!(c.dismiss("teh"));
    assert!(c.ignore_words == ["jira"]);

    // Only the latest presses are kept.
    for i in 0..KEEP_DISMISSED + 10 {
        c.dismiss(&format!("w{i}"));
    }
    assert_eq!(c.dismissed_words.len(), KEEP_DISMISSED);
    assert_eq!(
        c.dismissed_words.last().unwrap(),
        &format!("w{}", KEEP_DISMISSED + 9)
    );
}

#[test]
fn reads_auto_mode() {
    let (c, problems) = Config::parse("mode = \"auto\"");
    assert_eq!(c.mode, Mode::Auto);
    assert!(problems.is_empty());
    let text = Config {
        mode: Mode::Auto,
        ..Config::default()
    }
    .write_to(TEMPLATE);
    assert_eq!(Config::parse(&text).0.mode, Mode::Auto);
}

#[test]
fn reads_the_language() {
    assert_eq!(Config::default().language, Language::Auto);
    let (c, problems) = Config::parse("language = \"th\"");
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(c.language, Language::Thai);
    let (c, problems) = Config::parse("language = \"thai\"");
    assert_eq!((c.language, problems.len()), (Language::Auto, 1));
}

#[test]
fn set_replaces_only_the_value() {
    let text = set(TEMPLATE, "mode", "\"manual\"");
    assert_eq!(Config::parse(&text).0.mode, Mode::Manual);
    assert_eq!(text.lines().count(), TEMPLATE.lines().count());
    assert!(text.contains("# \"manual\"  : fix only"), "comments kept");

    let text = set("off_apps = []\n", "mode", "\"suggest\"");
    assert_eq!(text, "off_apps = []\nmode = \"suggest\"\n");
}

#[test]
fn list_preserves_commas_hashes_and_brackets() {
    let c = Config {
        ignore_words: vec!["a,b".into(), "x # y".into(), "[tag]".into()],
        off_apps: vec!["one,two.exe".into()],
        ..Config::default()
    };
    let text = c.write_to(TEMPLATE);
    let (parsed, problems) = Config::parse(&text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(parsed.ignore_words, c.ignore_words);
    assert_eq!(parsed.off_apps, c.off_apps);

    let long = "ก,ข".repeat(12);
    let line = format!("learned_words = [\"{long}\", \"a,b # [c]\"]\n");
    let cleaned = forget_long(&line).unwrap();
    let (after, problems) = Config::parse(&cleaned);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(after.learned_words, ["a,b # [c]"]);
}

#[test]
fn list_handles_escapes_and_rejects_malformed_arrays() {
    assert_eq!(list("[]"), Some(vec![]));
    assert_eq!(list("[ ]"), Some(vec![]));
    assert_eq!(
        list(r#"["A\"B", "C\\D",]"#),
        Some(vec![r#"a"b"#.into(), r"c\d".into()])
    );
    assert_eq!(
        strip_comment(r##"ignore_words = ["a\"#b"] # tail"##),
        r##"ignore_words = ["a\"#b"] "##
    );

    for bad in [
        r#"["a", , "b"]"#,
        r#"[ , ]"#,
        r#"["a" "b"]"#,
        r#"["unclosed]"#,
        "[game.exe]",
    ] {
        assert_eq!(list(bad), None, "expected {bad} to be rejected");
    }
}

#[test]
fn every_remembered_word_can_be_seen_and_forgotten() {
    let mut c = Config {
        learn_auto: true,
        learn_own: true,
        ..Config::default()
    };
    assert!(!c.has_words());
    c.dismiss("covid");
    c.dismiss("COVID");
    c.accepted("l;ylfu", true);
    c.passed("jira");
    assert_eq!(
        c.counting(),
        [
            ("covid".into(), Count::Hidden, 2),
            ("l;ylfu".into(), Count::Taken, 1),
            ("jira".into(), Count::Passed, 1),
        ]
    );
    c.forget_count("covid", Count::Hidden);
    assert_eq!(c.counting().len(), 2);
    c.ignore("gdp");
    c.learn_word("muj");
    c.own_words.push("rust".into());
    c.auto_words.push("ok".into());
    // Every list of words the file can hold is empty afterwards.
    c.forget_words();
    assert!(!c.has_words());
    let expected = Config {
        learn_auto: true,
        learn_own: true,
        ..Config::default()
    };
    assert_eq!(c, expected);
}
