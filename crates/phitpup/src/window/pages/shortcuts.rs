use phitpup_core::config::Config;
use phitpup_core::hotkey::Hotkey;
use windows_sys::Win32::Graphics::Gdi::DT_CENTER;

use super::super::render::{Builder, LINE};
use super::super::theme::{F, G_EDIT, LEFT, R, RIGHT, WIDTH};
use super::super::{Hit, Which, Win};
use crate::i18n::t;

pub(super) fn shortcuts(b: &mut Builder, c: &Config, win: &Win, y: f32) -> f32 {
    let p = b.pal;
    let mut y = b.title(y, t("Shortcuts"));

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
    for (which, title, caption, key) in changeable {
        let listening = win.capture == Some(which);
        let caption = if listening {
            t("Press the new shortcut, or Esc to cancel.")
        } else {
            caption
        };
        let hit = Some(Hit::Change(which));
        let (cy, hovered) = b.row(y, 68.0, 68.0, title, caption, hit);
        let ink = if hovered || listening { p.text } else { p.sub };
        b.glyph(
            R::new(RIGHT - 36.0, cy - 10.0, 16.0, 20.0),
            G_EDIT,
            F::SmallGlyph,
            ink,
        );
        let right = RIGHT - 52.0;
        if listening {
            let r = R::new(right - 160.0, cy - 14.0, 160.0, 28.0);
            b.stroke(r, 4.0, p.accent);
            b.stroke(r.inset(1.0), 3.0, p.accent);
            b.text(
                r,
                t("Press a shortcut\u{2026}"),
                F::Strong,
                p.accent,
                LINE | DT_CENTER,
            );
        } else {
            b.keycaps(right, cy, &key.caps(), false);
        }
        y += 72.0;
    }

    let (cy, hovered) = b.row(
        y,
        68.0,
        68.0,
        t("Also fix when I tap Shift twice"),
        t("Two quick taps, nothing in between."),
        Some(Hit::DoubleShift),
    );
    b.toggle(cy, c.double_shift, hovered);
    y += 72.0;

    let fixed = [
        (
            t("Hide the suggestion"),
            t("Until you start the next word."),
            vec!["Esc"],
        ),
        (
            t("Never suggest this word"),
            t("Adds it to Words."),
            vec!["Shift", "Esc"],
        ),
    ];
    for (title, caption, caps) in fixed {
        let (cy, _) = b.row(y, 68.0, 68.0, title, caption, None);
        let caps: Vec<String> = caps.into_iter().map(String::from).collect();
        b.keycaps(RIGHT - 20.0, cy, &caps, true);
        y += 72.0;
    }

    if let Some(note) = &win.note {
        y += 4.0;
        b.text(
            R::new(LEFT, y, WIDTH, 18.0),
            note,
            F::Caption,
            p.error,
            LINE,
        );
        y += 24.0;
    }
    if (c.hotkey, c.accept_key) != (Hotkey::FIX, Hotkey::ACCEPT) {
        y += 12.0;
        let r = R::new(LEFT, y, 160.0, 32.0);
        b.button(r, t("Reset to defaults"), None, false, Hit::ResetKeys);
        y += 32.0;
    }
    y
}
