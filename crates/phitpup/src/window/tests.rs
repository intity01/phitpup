use phitpup_core::config::{self, Config, Language};
use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, SelectObject};

use super::pages::{build, detector};
use super::render::{canvas, draw};
use super::theme::{Fonts, H, LEFT, R, RIGHT, W};
use super::trial::Trial;
use super::{Hit, PAGES, Page, Which, Win, group_digits};
use crate::update;

#[test]
fn groups_digits() {
    assert_eq!(group_digits(0), "0");
    assert_eq!(group_digits(999), "999");
    assert_eq!(group_digits(1000), "1,000");
    assert_eq!(group_digits(1234567), "1,234,567");
}

/// A window that is never shown, with each page's interesting state.
pub(super) fn test_win(page: Page, dpi: u32, dark: bool, scroll: f32) -> Win {
    let words = page == Page::Words;
    Win {
        hwnd: std::ptr::null_mut(),
        dpi,
        dark,
        fonts: Fonts::new(dpi),
        page,
        mouse: Some((400.0, 120.0)),
        tracking: false,
        scroll,
        max_scroll: 0.0,
        hits: Vec::new(),
        input: None,
        draft: if words { "wtf".into() } else { String::new() },
        focus: words || page == Page::Start,
        caret_on: true,
        capture: (page == Page::Shortcuts).then_some(Which::Accept),
        note: None,
        kb: (page == Page::App).then_some(Hit::Startup),
        trial: {
            let mut trial = Trial::default();
            trial.example(detector(), &Config::default());
            trial
        },
        eat: false,
        // PHITPUP_PREVIEW_ASKING=1 asks before forgetting on Words.
        asking: std::env::var("PHITPUP_PREVIEW_ASKING").is_ok(),
    }
}

/// Each language on the App page can be clicked on its own, and choosing one
/// draws the window in it, with the choice in a box.
#[test]
fn language_choices() {
    // SAFETY: a memory DC made here and freed at the end.
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    let mut c = Config::default();
    let mut win = test_win(Page::App, 96, false, 0.0);
    let choices: Vec<(R, Language)> = build(&win, &c, dc)
        .hits
        .into_iter()
        .filter_map(|(r, h)| match h {
            Hit::Language(l) => Some((r, l)),
            _ => None,
        })
        .collect();
    assert_eq!(choices.len(), 3);
    for (i, &(a, _)) in choices.iter().enumerate() {
        assert!(a.x >= LEFT && a.x + a.w <= RIGHT, "{a:?}");
        for &(b, _) in &choices[i + 1..] {
            assert!(a.x + a.w <= b.x || b.x + b.w <= a.x, "{a:?} overlaps {b:?}");
        }
    }

    for (language, title) in [(Language::Thai, "ตัวแอป"), (Language::English, "App")] {
        // What a click does, short of saving the settings file.
        c.language = language;
        crate::i18n::set(language);
        win.fonts = Fonts::new(win.dpi);
        let b = build(&win, &c, dc);
        let texts: Vec<String> = b
            .texts
            .iter()
            .map(|t| {
                String::from_utf16_lossy(&t.s)
                    .trim_end_matches('\0')
                    .to_string()
            })
            .collect();
        assert!(texts.iter().any(|t| t == title), "{language:?}: {texts:?}");
        let boxed = |r: R| {
            b.shapes.iter().any(|s| {
                matches!(s, super::render::Shape::Stroke { r: at, width, .. }
                    if *at == r && *width == 2.0)
            })
        };
        for (r, h) in &b.hits {
            if let Hit::Language(l) = h {
                assert_eq!(boxed(*r), *l == language, "{l:?} with {language:?}");
            }
        }
    }
    crate::i18n::set(Language::Auto);
    // SAFETY: the DC made above.
    unsafe { DeleteDC(dc) };
}

/// Nobody reads every word in the settings file, so the Words page must
/// show them all: each one that is stored can be clicked away there.
#[test]
fn every_stored_word_is_on_the_words_page() {
    // SAFETY: a memory DC made here and freed at the end.
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    let one = |w: &str| vec![w.to_string()];
    let c = Config {
        ignore_words: one("aaa"),
        own_words: one("bbb"),
        learned_words: one("ccc"),
        auto_words: one("ddd"),
        dismissed_words: one("eee"),
        accepted_words: one("fff"),
        passed_words: one("ggg"),
        ..Config::default()
    };
    let win = test_win(Page::Words, 96, false, 0.0);
    let b = build(&win, &c, dc);
    let texts: Vec<String> = b
        .texts
        .iter()
        .map(|t| String::from_utf16_lossy(&t.s))
        .collect();
    for word in ["aaa", "bbb", "ccc", "ddd", "eee", "fff", "ggg"] {
        assert!(
            texts.iter().any(|t| t == word),
            "{word} is kept but not shown"
        );
    }
    let removable = b.hits.iter().filter(|(_, h)| {
        matches!(
            h,
            Hit::RemoveWord(_)
                | Hit::RemoveOwn(_)
                | Hit::RemoveLearned(_)
                | Hit::RemoveAuto(_)
                | Hit::RemoveCount(_)
        )
    });
    assert_eq!(removable.count(), 7);
    // SAFETY: the DC made above.
    unsafe { DeleteDC(dc) };
}

#[test]
fn sidebar_focus_ring_draws_with_two_px_stroke() {
    // SAFETY: a memory DC made here and freed at the end.
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    let c = Config::default();
    let mut win = test_win(Page::Start, 96, false, 0.0);
    win.kb = Some(Hit::Nav(Page::Fixing));
    let b = build(&win, &c, dc);
    let nav_rect = b
        .hits
        .iter()
        .find(|&&(_, h)| h == Hit::Nav(Page::Fixing))
        .unwrap()
        .0;
    let has_ring = b.shapes.iter().any(|s| {
        matches!(
            s,
            super::render::Shape::Stroke { r, width, .. }
                if (*width - 2.0).abs() < 1e-6
                    && (r.x - (nav_rect.x - 2.0)).abs() < 1e-6
                    && (r.y - (nav_rect.y - 2.0)).abs() < 1e-6
        )
    });
    assert!(has_ring, "sidebar item should have a 2px focus ring");
    // SAFETY: the DC made above.
    unsafe { DeleteDC(dc) };
}

/// Writes every page, light and dark, at 100% and 150%, as BMP files into
/// `PHITPUP_PREVIEW_DIR`, to look at without a live desktop:
/// `cargo test -p phitpup window_preview -- --ignored`
#[test]
#[ignore]
fn window_preview() {
    let dir = std::path::PathBuf::from(std::env::var("PHITPUP_PREVIEW_DIR").unwrap());
    let c = Config {
        off_apps: vec!["eldenring.exe".into()],
        quiet_apps: vec!["obsidian.exe".into()],
        bubble_apps: vec!["antigravity.exe".into()],
        ignore_words: ["gdp", "mvp", "lcd", "แหก", "rust", "phitpup"]
            .map(String::from)
            .to_vec(),
        learned_words: vec!["muj".into(), "ok".into()],
        learn_auto: true,
        auto_words: vec!["l;ylfu".into()],
        learn_own: true,
        own_words: vec!["jira".into(), "โจ้".into()],
        dismissed_words: ["covid", "covid", "pantip"].map(String::from).to_vec(),
        accepted_words: vec!["g-hk".into()],
        passed_words: vec!["lazada".into()],
        // PHITPUP_PREVIEW_AUTO=1 shows the Fixing page in auto mode.
        mode: if std::env::var("PHITPUP_PREVIEW_AUTO").is_ok() {
            config::Mode::Auto
        } else {
            Config::default().mode
        },
        ..Config::default()
    };
    // PHITPUP_PREVIEW_UPDATE=available|downloading|failed shows that
    // state on the App page.
    match std::env::var("PHITPUP_PREVIEW_UPDATE").as_deref() {
        Ok("available") => update::set(update::State::Available("0.4.0".into(), 2_507_332)),
        Ok("downloading") => update::set(update::State::Downloading(1_100_000, 2_507_332)),
        Ok("failed") => update::set(update::State::Failed(
            "Could not connect. Check your internet connection.".into(),
        )),
        _ => {}
    }
    // PHITPUP_PREVIEW_SCROLL=<pixels> scrolls each page down.
    let scroll = std::env::var("PHITPUP_PREVIEW_SCROLL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    for dark in [false, true] {
        for dpi in [96, 144] {
            for (page, name) in PAGES.into_iter().chain([(Page::Start, "Start")]) {
                let mut win = test_win(page, dpi, dark, scroll);
                let s = dpi as f32 / 96.0;
                let (w, h) = ((W * s).round() as i32, (H * s).round() as i32);
                let theme = if dark { "dark" } else { "light" };
                let file = dir.join(format!("window-{name}-{theme}-{dpi}.bmp"));
                // SAFETY: a memory DC and DIB made and freed here.
                unsafe {
                    let (mem, bmp, old, px) = canvas(std::ptr::null_mut(), w, h);
                    draw(&mut win, &c, mem, px, w, h);
                    write_bmp(&file, px, w, h);
                    SelectObject(mem, old);
                    DeleteObject(bmp);
                    DeleteDC(mem);
                }
            }
        }
    }
}

/// Every page is really drawn as on the first run, with nothing typed, no
/// words and no programs: Windows crashes when told to draw an empty text.
#[test]
fn every_page_draws_with_nothing_in_it() {
    let c = Config::default();
    for page in PAGES.into_iter().map(|p| p.0).chain([Page::Start]) {
        let mut win = test_win(page, 96, false, 0.0);
        win.trial = Trial::default();
        win.draft.clear();
        // SAFETY: a memory DC and DIB made and freed here.
        unsafe {
            let (mem, bmp, old, px) = canvas(std::ptr::null_mut(), W as i32, H as i32);
            draw(&mut win, &c, mem, px, W as i32, H as i32);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
    }
}

/// 24-bit bottom-up BMP.
pub(super) fn write_bmp(path: &std::path::Path, px: &[u32], w: i32, h: i32) {
    let row = (w * 3 + 3) / 4 * 4;
    let size = 54 + row as usize * h as usize;
    let mut out = Vec::with_capacity(size);
    out.extend(b"BM");
    out.extend((size as u32).to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(w.to_le_bytes());
    out.extend(h.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend([0u8; 24]);
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let p = px[(y * w + x) as usize];
            out.extend([p as u8, (p >> 8) as u8, (p >> 16) as u8]);
        }
        out.resize(start + row as usize, 0);
    }
    std::fs::write(path, out).unwrap();
}
