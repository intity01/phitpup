use phitpup_core::config::{Config, Mode};

use super::super::Hit;
use super::super::render::{Builder, LINE};
use super::super::theme::{F, LEFT, R, WIDTH};
use super::paused;
use crate::i18n::t;

const CARD_H: f32 = 98.0;
const GAP: f32 = 10.0;

/// When PhitPup fixes, what it fixes, and how it shows that.
pub(super) fn fixing(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let y = b.title(y, t("Fixing"));
    let on = !paused();
    let caption = if on {
        ""
    } else {
        t("Paused. Every key passes through untouched.")
    };
    let y = b.switch(y, t("PhitPup is on"), caption, Hit::On, on);

    let y = b.section(y, t("When to fix"));
    let mut y = modes(b, c, y);
    if c.mode == Mode::Auto {
        y = b.switch(
            y,
            t("Switch while I type"),
            t("Fixes a word, and the language, before you finish it."),
            Hit::SwitchMidword,
            c.switch_midword,
        );
    }

    let y = b.section(y, t("What to fix"));
    let y = b.switch(
        y,
        t("Thai typed in the wrong order"),
        t("เเม่ → แม่, ทํา → ทำ, ก่ี → กี่"),
        Hit::Spelling,
        c.spelling,
    );
    let y = b.switch(
        y,
        t("Caps Lock left on, and doubled words"),
        t("hELLO → Hello, the the → the"),
        Hit::Typos,
        c.typos,
    );
    let y = b.switch(
        y,
        t("Words typed with a slip"),
        t("ส้วสดี → สวัสดี, teh → the. Only suggested."),
        Hit::Slips,
        c.slips,
    );

    let y = b.section(y, t("How it shows"));
    let y = b.switch(
        y,
        t("Underline the word instead of a bubble"),
        "",
        Hit::Underline,
        c.underline,
    );
    let y = b.switch(
        y,
        t("Show the bubble above the line"),
        t("Keeps search suggestions in view."),
        Hit::BubbleAbove,
        c.bubble_above,
    );
    b.switch(
        y,
        t("Show the language at the cursor"),
        t("A small TH or EN for a moment when it changes."),
        Hit::ShowLanguage,
        c.show_language,
    )
}

/// The three ways to fix, side by side, each with a picture of itself.
fn modes(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let p = b.pal;
    let (hotkey, accept) = (c.hotkey.label(), c.accept_key.label());
    let options = [
        (
            Mode::Suggest,
            t("Suggest first"),
            t("{key} takes · Esc leaves").replace("{key}", &accept),
        ),
        (
            Mode::Auto,
            t("Fix it for me"),
            t("On Space or Enter").to_string(),
        ),
        (
            Mode::Manual,
            t("Only when I ask"),
            t("Nothing pops up").to_string(),
        ),
    ];
    let w = (WIDTH - 2.0 * GAP) / 3.0;
    for (i, (mode, title, caption)) in options.iter().enumerate() {
        let r = R::new(LEFT + i as f32 * (w + GAP), y, w, CARD_H);
        let hovered = b.hit(r, Hit::Mode(*mode));
        b.fill(r, 8.0, if hovered { p.card_hover } else { p.key });
        if c.mode == *mode {
            b.chosen(r, 8.0);
        } else {
            b.stroke(r, 8.0, p.key_border);
        }
        let (x, tw) = (r.x + 12.0, w - 24.0);
        picture(b, c, *mode, x, y + 26.0, tw);
        b.text(
            R::new(x, y + 46.0, tw, 20.0),
            title,
            F::Strong,
            p.text,
            LINE,
        );
        b.text(
            R::new(x, y + 68.0, tw, 18.0),
            caption,
            F::Caption,
            p.sub,
            LINE,
        );
    }
    let more = match c.mode {
        Mode::Suggest => return y + CARD_H,
        Mode::Auto => t("Only sure words. {key} undoes."),
        Mode::Manual => t("{key} fixes. Press again to go one word back."),
    };
    b.text(
        R::new(LEFT + 8.0, y + CARD_H + 8.0, WIDTH - 16.0, 18.0),
        &more.replace("{key}", &hotkey),
        F::Caption,
        p.sub,
        LINE,
    );
    y + CARD_H + 30.0
}

/// What a way of fixing looks like: the fix offered beside the slip, the
/// slip crossed out and fixed, or the keys to press.
fn picture(b: &mut Builder, c: &Config, mode: Mode, x: f32, cy: f32, w: f32) {
    let p = b.pal;
    let (slip, fixed) = ("l;ylfu", "สวัสดี");
    let line = |x: f32, w: f32| R::new(x, cy - 14.0, w + 2.0, 28.0);
    match mode {
        Mode::Suggest => {
            let sw = b.width(F::Word, slip);
            b.text(line(x, sw), slip, F::Word, p.text, LINE);
            let fx = x + sw + 8.0;
            let fw = b.width(F::Pen, fixed);
            b.text(line(fx, fw), fixed, F::Pen, p.accent, LINE);
            let caps = c.accept_key.caps();
            let right = fx + fw + 8.0 + b.caps_width(&caps);
            if right <= x + w {
                b.keycaps(right, cy, &caps, false);
            }
        }
        Mode::Auto => {
            let ax = b.struck(x, cy, slip) + 8.0;
            let aw = b.width(F::Word, "→");
            b.text(line(ax, aw), "→", F::Word, p.sub, LINE);
            let fx = ax + aw + 8.0;
            let fw = b.width(F::Word, fixed);
            b.text(line(fx, fw), fixed, F::Word, p.text, LINE);
        }
        Mode::Manual => {
            let caps = c.hotkey.caps();
            let cw = b.caps_width(&caps);
            if cw <= w {
                b.keycaps(x + cw, cy, &caps, false);
            } else {
                b.text(line(x, w), &c.hotkey.label(), F::Key, p.text, LINE);
            }
        }
    }
}
