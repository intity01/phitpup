use phitpup_core::config::Mode;

use super::*;

/// The tray menu as the DPI pictures draw it: suggesting, Tab to accept,
/// Shift+Backspace as the hotkey, starting with Windows.
pub(crate) fn sample(paused: bool) -> Menu {
    crate::tray::menu::model(
        Mode::Suggest,
        "Tab",
        "Shift+Backspace",
        paused,
        (crate::i18n::t("Start with Windows"), true),
    )
}

/// The entry of the row with tray command `id`.
pub(crate) fn entry_of(m: &Menu, id: usize) -> usize {
    (0..m.entries.len())
        .find(|&i| m.item(i).is_some_and(|it| it.id == id))
        .unwrap()
}

#[test]
fn keys_skip_lines_and_wrap() {
    let m = sample(false);
    let first = m.next(None, 1).unwrap();
    assert_eq!(m.item(first).unwrap().id, crate::tray::CMD_SETTINGS);
    let last = m.next(None, -1).unwrap();
    assert_eq!(m.item(last).unwrap().id, crate::tray::CMD_QUIT);
    assert_eq!(m.next(Some(last), 1), Some(first));
    assert_eq!(m.next(Some(first), -1), Some(last));
    // From Pause, down skips the line to the first mode.
    let pause = m.next(Some(first), 1).unwrap();
    assert_eq!(m.item(pause).unwrap().id, crate::tray::CMD_PAUSE);
    let mode = m.next(Some(pause), 1).unwrap();
    assert!(matches!(m.item(mode).unwrap().kind, Kind::Radio(true)));
}

#[test]
fn every_row_is_drawn_inside_the_menu_at_every_scale() {
    let m = sample(false);
    let items = (0..m.entries.len())
        .filter(|&i| m.item(i).is_some())
        .count();
    for dpi in [96, 120, 144, 168, 192, 240] {
        let pic = render(&m, dpi, &Look::DARK, None);
        assert_eq!(pic.rows.len(), items);
        assert_eq!(pic.px.len(), (pic.w * pic.h) as usize);
        let mut last = 0;
        for (r, _) in &pic.rows {
            assert!(r.left >= 0 && r.right <= pic.w && r.top >= last && r.bottom <= pic.h);
            last = r.bottom;
        }
        // Scaled from the 100 % size, within rounding.
        let base = render(&m, 96, &Look::DARK, None);
        let s = dpi as f32 / 96.0;
        assert!((pic.h as f32 - base.h as f32 * s).abs() <= 2.0 + s, "{dpi}");
    }
}

#[test]
fn chosen_mode_and_status_follow_the_settings() {
    use crate::i18n::t;
    let m = sample(false);
    let suggest = t("Suggest while typing\t{accept}")
        .split('\t')
        .next()
        .unwrap();
    assert_eq!(paint::status(&m), format!("{} \u{00B7} {suggest}", t("On")));
    assert_eq!(paint::status(&sample(true)), t("Paused"));
    let modes: Vec<_> = m
        .entries
        .iter()
        .filter_map(|e| match e {
            Entry::Item(it) if matches!(it.kind, Kind::Radio(_)) => Some(it),
            _ => None,
        })
        .collect();
    assert_eq!(modes.len(), 3);
    assert_eq!(modes[0].key.as_deref(), Some("Tab"));
    assert_eq!(modes[2].key.as_deref(), Some("Shift+Backspace"));
    // The keys are drawn as keys, not left in the label after a tab.
    assert!(modes.iter().all(|it| !it.label.contains('\t')));
}

#[test]
fn high_contrast_uses_only_the_theme_colours() {
    let black = Look::contrast(0x000000, 0xFFFFFF, 0xFFEB1A, 0x000000, 0x3FF23F);
    assert!(black.dark && black.contrast);
    assert_eq!(black.accent, black.text);
    let pic = render(&sample(false), 96, &black, None);
    // Not a pixel of pen red, outside the app's own icon (icons keep their
    // colours in high contrast, as the tray icon does).
    let red = |p: u32| (p >> 16) & 0xFF > 0xC0 && (p >> 8) & 0xFF < 0x80 && p & 0xFF < 0x60;
    let icon = |x: i32, y: i32| (12..40).contains(&x) && (11..39).contains(&y);
    let w = pic.w;
    let stray = pic.px.iter().enumerate().any(|(i, &p)| {
        let (x, y) = (i as i32 % w, i as i32 / w);
        red(p) && !icon(x, y)
    });
    assert!(!stray);
}
