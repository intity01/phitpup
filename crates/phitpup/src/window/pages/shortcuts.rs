use phitpup_core::config::Config;
use phitpup_core::hotkey::Hotkey;
use windows_sys::Win32::Graphics::Gdi::DT_CENTER;

use super::super::render::{Builder, LINE};
use super::super::theme::{F, G_EDIT, LEFT, R, RIGHT, ROW, WIDTH};
use super::super::{Hit, Which, Win};
use crate::i18n::t;

pub(super) fn shortcuts(b: &mut Builder, c: &Config, win: &Win, y: f32) -> f32 {
    let p = b.pal;
    let y = b.title(y, t("Shortcuts"));
    let changeable = [
        (
            Which::Fix,
            t("Fix the last word"),
            t("Press again to go one more word back."),
            c.hotkey,
        ),
        (
            Which::Accept,
            t("Accept the suggestion"),
            t("While the bubble is showing."),
            c.accept_key,
        ),
    ];
    let mut y = y;
    for (which, title, caption, key) in changeable {
        let listening = win.capture == Some(which);
        let caption = if listening {
            t("Press the new shortcut, or Esc to cancel.")
        } else {
            caption
        };
        let (cy, hovered) = b.row(y, title, caption, Some(Hit::Change(which)));
        let ink = if hovered || listening { p.text } else { p.sub };
        b.glyph(
            R::new(RIGHT - 24.0, cy - 10.0, 16.0, 20.0),
            G_EDIT,
            F::SmallGlyph,
            ink,
        );
        let right = RIGHT - 40.0;
        if listening {
            let r = R::new(right - 160.0, cy - 14.0, 160.0, 28.0);
            b.chosen(r, 4.0);
            b.text(
                r,
                t("Press a shortcut\u{2026}"),
                F::Strong,
                p.text,
                LINE | DT_CENTER,
            );
        } else {
            b.keycaps(right, cy, &key.caps(), false);
        }
        y += ROW;
    }
    if let Some(note) = &win.note {
        let r = R::new(LEFT + 8.0, y + 6.0, WIDTH - 16.0, 18.0);
        b.text(r, note, F::Caption, p.error, LINE);
        y += 26.0;
    }
    if (c.hotkey, c.accept_key) != (Hotkey::FIX, Hotkey::ACCEPT) {
        let r = R::new(LEFT + 8.0, y + 10.0, 160.0, 32.0);
        b.button(r, t("Reset to defaults"), None, false, Hit::ResetKeys);
        y += 44.0;
    }

    let mut y = b.section(y, t("While the bubble shows"));
    let fixed = [
        (
            t("Not this time"),
            if c.learn {
                t("After 3 times that word is not offered again.")
            } else {
                t("Until you start the next word.")
            },
            vec!["Esc".to_string()],
        ),
        (
            t("Never suggest this word"),
            t("Adds it to Words."),
            vec!["Shift".to_string(), "Esc".to_string()],
        ),
    ];
    for (title, caption, caps) in fixed {
        let (cy, _) = b.row(y, title, caption, None);
        b.keycaps(RIGHT - 8.0, cy, &caps, true);
        y += ROW;
    }

    let y = b.section(y, t("More ways"));
    let y = b.switch(
        y,
        t("Also fix when I tap Shift twice"),
        t("Two quick taps, nothing in between."),
        Hit::DoubleShift,
        c.double_shift,
    );
    // Windows 11 starts with Win+Space and Alt+Shift, and hides the key
    // most Thai typists know; it is a Windows setting, changed only here.
    b.switch(
        y,
        t("Switch language with ~"),
        t("The key above Tab switches Thai and English."),
        Hit::GraveSwitch,
        crate::switch_key::grave(),
    )
}
