//! Tests of near misses: the slips found, the layout's neighbours, and words that are never a slip.

use super::*;

fn thai() -> &'static Near {
    Near::shared(Lang::Thai, &Layout::kedmanee())
}

fn fix(run: &str) -> Option<String> {
    thai().fix(run).map(|(_, w)| w)
}

#[test]
fn fixes_slips() {
    assert_eq!(fix("ส้วสดี").as_deref(), Some("สวัสดี"));
    assert_eq!(fix("สวัสดร").as_deref(), Some("สวัสดี"));
    assert_eq!(fix("โปรแกรน").as_deref(), Some("โปรแกรม"));
}

#[test]
fn fixes_only_the_end_of_a_run() {
    let (n, w) = thai().fix("วันนี้ส้วสดี").unwrap();
    assert_eq!((n, w.as_str()), (6, "สวัสดี"));
}

#[test]
fn leaves_words_alone() {
    for run in [
        "สวัสดี",
        "สวัสดีครับ",
        "ประเทศไทย",
        "คอมพิว", // still typing
        "คอมพิวเตอ",
        "ค่ะะ",
        "ส้ว", // ส้วม is on its way
        "กข",
        "hello",
    ] {
        assert_eq!(fix(run), None, "{run}");
    }
}

#[test]
fn english_slips() {
    let english = Near::shared(Lang::English, &Layout::us_qwerty());
    let fix = |w: &str| english.fix(w).map(|(_, w)| w);
    assert_eq!(fix("teh").as_deref(), Some("the"));
    assert_eq!(fix("recieve").as_deref(), Some("receive"));
    assert_eq!(fix("becuase").as_deref(), Some("because"));
    assert_eq!(fix("wrok").as_deref(), Some("work"));
    for w in [
        "the",
        "receive",
        "Teh",
        "NASA",
        "sooo",
        "ok",
        "สวัสดี",
        "github",
        "json",
        "btw",
        "wifi",
        "youtube",
    ] {
        assert_eq!(fix(w), None, "{w}");
    }
}

#[test]
fn leaves_unknown_words_alone() {
    // Names and slang the lexicon lacks, but whose letters read fine.
    let english = Near::shared(Lang::English, &Layout::us_qwerty());
    for w in [
        "ubuntu",
        "kubernetes",
        "nginx",
        "shopee",
        "minecraft",
        "laravel",
    ] {
        assert_eq!(english.fix(w), None, "{w}");
    }
    for w in [
        "นอยด์",
        "แคปชั่น",
        "แฟนด้อม",
        "จุงเบย",
        "สตอรี่",
        "ติ๊กต็อก",
        "โอปป้า",
        "ไลค์",
    ] {
        assert_eq!(thai().fix(w), None, "{w}");
    }
}

#[test]
fn neighbours_follow_the_layout() {
    // ั and ้ are next to each other on Kedmanee but not on Pattachote,
    // so a Pattachote typist's ส้วสดี is a bigger slip.
    let ked = Near::shared(Lang::Thai, &Layout::kedmanee());
    let pat = Near::shared(Lang::Thai, &Layout::pattachote());
    let [a, b] = ['\u{0E31}', '\u{0E49}'].map(|c| index(Lang::Thai, c).unwrap() as usize);
    assert!(ked.sub[a][b] < pat.sub[a][b]);
}
