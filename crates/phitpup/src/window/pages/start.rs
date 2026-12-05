use phitpup_core::config::Config;

use super::super::Hit;
use super::super::render::{Builder, LINE};
use super::super::theme::{F, LEFT, R, RIGHT, WIDTH};
use crate::i18n::t;

/// How PhitPup is used, in three steps, and a place to try it.
pub(super) fn start(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let p = b.pal;
    let mut y = b.title(y, t("Getting started"));
    y += b.para(LEFT + 8.0, y, WIDTH - 16.0, t("PhitPup is running. It has no window of its own: it waits by the clock at the bottom right of the screen (under ^ if you do not see its icon) and fixes text typed in the wrong keyboard layout."), F::Body, p.text);
    y += 22.0;

    let fix = c.hotkey.label();
    let steps = [
        (
            t("While you type"),
            t("A bubble shows the fix under the word. {key} takes it; Esc leaves the word as typed.").replace("{key}", &c.accept_key.label()),
            c.accept_key.caps(),
        ),
        (
            t("Just typed it"),
            t("{key} fixes the last word. Press again to reach one more word back, and once more to undo.").replace("{key}", &fix),
            c.hotkey.caps(),
        ),
        (
            t("An older word"),
            t("Click on the word, or select the text, then press {key}.").replace("{key}", &fix),
            c.hotkey.caps(),
        ),
    ];
    for (i, (title, caption, caps)) in steps.into_iter().enumerate() {
        // The step's number, in pen.
        b.text(
            R::new(LEFT + 8.0, y, 28.0, 30.0),
            &(i + 1).to_string(),
            F::PenBig,
            p.accent,
            LINE,
        );
        let x = LEFT + 44.0;
        let keys = b.keycaps(RIGHT - 16.0, y + 15.0, &caps, false);
        let w = keys - 16.0 - x;
        b.text(R::new(x, y + 4.0, w, 22.0), title, F::Strong, p.text, LINE);
        let mut h = 30.0 + b.para(x, y + 30.0, w, &caption, F::Caption, p.sub);
        if i == 0 {
            // What it looks like: the slip crossed out, the fix beside it.
            let typed = "l;ylfu";
            let tw = b.width(F::Word, typed);
            let ty = y + h + 8.0;
            b.text(R::new(x, ty, tw + 4.0, 26.0), typed, F::Word, p.sub, LINE);
            b.pen(
                vec![(x - 3.0, ty + 15.0), (x + tw + 4.0, ty + 12.0)],
                1.8,
                p.accent,
            );
            b.text(
                R::new(x + tw + 16.0, ty, 160.0, 26.0),
                "สวัสดี",
                F::Pen,
                p.accent,
                LINE,
            );
            h += 36.0;
        }
        y += h + 12.0;
        b.fill(R::new(LEFT, y - 1.0, WIDTH, 1.0), 0.0, p.border);
        y += 12.0;
    }

    // Windows 11 starts with Win+Space and Alt+Shift, and hides the key
    // most Thai typists know; it is a Windows setting, changed only here.
    let (cy, hovered) = b.row(
        y,
        68.0,
        68.0,
        t("Switch language with ~"),
        t("The key above Tab switches Thai and English."),
        Some(Hit::GraveSwitch),
    );
    b.toggle(cy, crate::switch_key::grave(), hovered);
    y += 72.0;

    y += 6.0;
    let label = t("Try it in Notepad");
    let r = R::new(LEFT + 8.0, y, b.width(F::Strong, label) + 44.0, 36.0);
    b.button(r, label, None, true, Hit::TryIt);
    b.text(
        R::new(r.x + r.w + 16.0, y, RIGHT - r.x - r.w - 16.0, 36.0),
        t("Type l;ylfu there and see."),
        F::Caption,
        p.sub,
        LINE,
    );
    y + 36.0
}
