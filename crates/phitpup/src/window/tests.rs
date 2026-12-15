use phitpup_core::config::{self, Config, Language};
use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, SelectObject};

use super::pages::build;
use super::render::{canvas, draw};
use super::theme::{Fonts, H, LEFT, R, RIGHT, W};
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
        focus: words,
        caret_on: true,
        capture: (page == Page::Shortcuts).then_some(Which::Accept),
        note: None,
        kb: (page == Page::General).then_some(Hit::Startup),
        // PHITPUP_PREVIEW_ADVANCED=1 opens the fold on the Words page.
        advanced: std::env::var("PHITPUP_PREVIEW_ADVANCED").is_ok(),
    }
}

/// Each language on the General page can be clicked on its own, and
/// choosing one draws the window in it, with the choice circled.
#[test]
fn language_choices() {
    // SAFETY: a memory DC made here and freed at the end.
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    let mut c = Config::default();
    let mut win = test_win(Page::General, 96, false, 0.0);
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

    for (language, title) in [(Language::Thai, "ทั่วไป"), (Language::English, "General")]
    {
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
        let pens = b
            .shapes
            .iter()
            .filter(|s| matches!(s, super::render::Shape::Pen { .. }))
            .count();
        assert!(pens >= 2, "the page and the choice are circled");
    }
    crate::i18n::set(Language::Auto);
    // SAFETY: the DC made above.
    unsafe { DeleteDC(dc) };
}

#[test]
fn sidebar_focus_ring_draws_with_two_px_stroke() {
    // SAFETY: a memory DC made here and freed at the end.
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    let c = Config::default();
    let mut win = test_win(Page::Start, 96, false, 0.0);
    win.kb = Some(Hit::Nav(Page::General));
    let b = build(&win, &c, dc);
    let nav_rect = b
        .hits
        .iter()
        .find(|&&(_, h)| h == Hit::Nav(Page::General))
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
        // PHITPUP_PREVIEW_AUTO=1 shows the General page in auto mode.
        mode: if std::env::var("PHITPUP_PREVIEW_AUTO").is_ok() {
            config::Mode::Auto
        } else {
            Config::default().mode
        },
        ..Config::default()
    };
    // PHITPUP_PREVIEW_UPDATE=available|downloading|failed shows that
    // state on the About page.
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
            for (page, name) in PAGES {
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
