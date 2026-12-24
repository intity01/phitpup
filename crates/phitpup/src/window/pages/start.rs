use phitpup_core::config::{Config, Mode};

use super::super::render::{Builder, LINE};
use super::super::theme::{F, LEFT, R, RIGHT, ROW, WIDTH};
use super::super::{Hit, Win};
use crate::bubble::badge;
use crate::i18n::t;

/// How PhitPup is used: a line to try it on, and its three moments.
pub(super) fn start(b: &mut Builder, c: &Config, win: &Win, y: f32) -> f32 {
    let p = b.pal;
    let mut y = b.title(y, t("How to use"));
    y += b.para(
        LEFT + 8.0,
        y,
        WIDTH - 16.0,
        t("PhitPup waits by the clock, bottom right (under ^ if hidden)."),
        F::Body,
        p.text,
    );

    let y = b.section(y, t("Try it here"));
    b.text(
        R::new(LEFT + 8.0, y, WIDTH - 16.0, 18.0),
        t("Type l;ylfu, which is สวัสดี in the wrong language."),
        F::Caption,
        p.sub,
        LINE,
    );
    let y = y + 26.0;
    let line = R::new(LEFT + 8.0, y, WIDTH - 136.0, 36.0);
    b.field(line, &win.trial.text(), "", win.focus, win.caret_on);
    b.button(
        R::new(RIGHT - 8.0 - 104.0, y + 2.0, 104.0, 32.0),
        t("Type it for me"),
        None,
        true,
        Hit::TryIt,
    );
    let y = y + 44.0;
    match win.trial.offer() {
        Some(_) if c.mode == Mode::Manual => {
            note(b, y, &t("Press {key}").replace("{key}", &c.hotkey.label()));
        }
        Some(s) => {
            // The bubble as it looks under the word.
            let accept = c.accept_key.caps();
            let esc = ["Esc".to_string()];
            let (take, leave) = (t("takes it"), t("leaves it"));
            let tag = b.width(F::Key, badge(s)) + 14.0;
            let fix = b.width(F::PenBig, &s.edit.insert);
            let words = b.width(F::Caption, take) + b.width(F::Caption, leave);
            let keys = b.caps_width(&accept) + b.caps_width(&esc);
            let w = tag + fix + words + keys + 76.0;
            let r = R::new(LEFT + 8.0, y, w.min(WIDTH - 16.0), 44.0);
            b.fill(r, 7.0, p.key);
            b.stroke(r, 7.0, p.key_border);
            let cy = y + 22.0;
            let mut x = r.x + 12.0;
            let pill = R::new(x, cy - 10.0, tag, 20.0);
            b.fill(pill, 10.0, p.accent);
            b.text(
                R::new(x + 7.0, pill.y, tag - 6.0, 20.0),
                badge(s),
                F::Key,
                p.key,
                LINE,
            );
            x += tag + 10.0;
            let fixed = R::new(x, y, fix + 4.0, 44.0);
            b.text(fixed, &s.edit.insert, F::PenBig, p.accent, LINE);
            x += fix + 14.0;
            for (caps, word) in [(&accept[..], take), (&esc[..], leave)] {
                let cw = b.caps_width(caps);
                b.keycaps(x + cw, cy, caps, false);
                let tw = b.width(F::Caption, word);
                let r = R::new(x + cw + 6.0, y, tw + 2.0, 44.0);
                b.text(r, word, F::Caption, p.sub, LINE);
                x += cw + tw + 20.0;
            }
        }
        None => note(b, y, win.trial.said()),
    }
    let y = y + 44.0;

    let mut y = b.section(y, t("Three moments to fix"));
    let steps = [
        (
            t("While you type"),
            t("{key} takes the fix, Esc leaves it.").replace("{key}", &c.accept_key.label()),
            c.accept_key.caps(),
        ),
        (
            t("Just typed it"),
            t("Press again: one more word back, then undo.").to_string(),
            c.hotkey.caps(),
        ),
        (
            t("An older word"),
            t("Click the word or select text, then press.").to_string(),
            c.hotkey.caps(),
        ),
    ];
    for (title, caption, caps) in steps {
        let (cy, _) = b.row(y, title, &caption, None);
        b.keycaps(RIGHT - 8.0, cy, &caps, false);
        y += ROW;
    }
    y
}

fn note(b: &mut Builder, y: f32, s: &str) {
    let c = b.pal.sub;
    let r = R::new(LEFT + 8.0, y, WIDTH - 16.0, 28.0);
    b.text(r, s, F::Caption, c, LINE);
}
