use phitpup_core::config::Config;
use windows_sys::Win32::Graphics::Gdi::DT_CENTER;

use super::super::render::{Builder, LINE};
use super::super::theme::{F, G_ADD, LEFT, R, RIGHT, WIDTH};
use super::super::{Hit, Win};
use crate::APP;
use crate::i18n::t;

pub(super) fn words(b: &mut Builder, c: &Config, win: &Win, y: f32) -> f32 {
    let p = b.pal;
    let mut y = b.title(y, t("Words"));
    y += 4.0;

    let hotkey = c.hotkey.label();
    let (cy, hovered) = b.row(
        y,
        68.0,
        68.0,
        t("Learn from my corrections"),
        t("Remembers what you undo, keep, or hide 3 times."),
        Some(Hit::Learn),
    );
    b.toggle(cy, c.learn, hovered);
    y += 72.0;

    // Opt-in learning, folded under "Advanced": each says what it keeps
    // on this computer.
    let r = R::new(LEFT, y, WIDTH, 48.0);
    let hovered = b.hit(r, Hit::Advanced);
    b.card(r, hovered);
    let arrow = if win.advanced { "\u{25BE}" } else { "\u{25B8}" };
    b.text(
        R::new(LEFT + 8.0, y + 14.0, WIDTH - 16.0, 20.0),
        &format!("{arrow}  {}", t("Advanced")),
        F::Strong,
        p.text,
        LINE,
    );
    y += 52.0;
    if win.advanced {
        let (cy, hovered) = b.row(
            y,
            68.0,
            68.0,
            t("Fix on its own after 5 Tabs"),
            t("Taken 5 times \u{2192} fixed on Space."),
            Some(Hit::LearnAuto),
        );
        b.toggle(cy, c.learn_auto, hovered);
        y += 70.0;
        y += b.para(
            LEFT + 8.0,
            y,
            WIDTH - 16.0,
            t("Kept on this PC only. Off forgets them."),
            F::Caption,
            p.sub,
        );
        y += 8.0;
        let (cy, hovered) = b.row(
            y,
            68.0,
            68.0,
            t("Learn my own words"),
            t("Typed past 5 times \u{2192} not offered again."),
            Some(Hit::LearnOwn),
        );
        b.toggle(cy, c.learn_own, hovered);
        y += 70.0;
        y += b.para(
            LEFT + 8.0,
            y,
            WIDTH - 16.0,
            t("Only words it offered to fix, on this PC only."),
            F::Caption,
            p.sub,
        );
        y += 20.0;
    }
    y += 12.0;

    let field = R::new(LEFT, y, WIDTH - 108.0, 36.0);
    let hovered = b.hit(field, Hit::Input);
    b.input = Some(field);
    let focused = win.focus;
    // A line to write on, not a box.
    if hovered || focused {
        b.fill(field, 4.0, p.card_hover);
    }
    if focused {
        b.fill(
            R::new(field.x + 1.0, field.y + field.h - 2.0, field.w - 2.0, 2.0),
            1.0,
            p.accent,
        );
    } else {
        b.fill(
            R::new(field.x + 1.0, field.y + field.h - 1.0, field.w - 2.0, 1.0),
            0.5,
            p.sub,
        );
    }
    let tx = field.x + 12.0;
    if win.draft.is_empty() {
        let hint = t("A word to leave alone, e.g. gdp");
        b.text(
            R::new(tx, field.y, field.w - 24.0, field.h),
            hint,
            F::Word,
            p.faint,
            LINE,
        );
    } else {
        let draft = &win.draft;
        b.text(
            R::new(tx, field.y, field.w - 24.0, field.h),
            draft,
            F::Word,
            p.text,
            LINE,
        );
    }
    if focused && win.caret_on {
        let cx = tx + b.width(F::Word, &win.draft).min(field.w - 24.0);
        b.fill(R::new(cx, field.y + 9.0, 1.0, 18.0), 0.0, p.text);
    }
    b.button(
        R::new(RIGHT - 96.0, y + 2.0, 96.0, 32.0),
        t("Add"),
        Some(G_ADD),
        true,
        Hit::AddWord,
    );
    y += 44.0;
    if let Some(note) = &win.note {
        b.text(
            R::new(LEFT, y, WIDTH, 18.0),
            note,
            F::Caption,
            p.error,
            LINE,
        );
        y += 24.0;
    }
    y += 12.0;

    let n = c.ignore_words.len();
    y = b.section(y, &t("Leave alone ({n})").replace("{n}", &n.to_string()));
    y = if n == 0 {
        b.para(
            LEFT,
            y,
            WIDTH,
            t("Press Esc three times, or Shift+Esc once, while the bubble shows a word, or type it above."),
            F::Caption,
            p.faint,
        ) + y
    } else {
        chips(b, y, &c.ignore_words, Hit::RemoveWord, false)
    };
    y += 20.0;

    let n = c.learned_words.len();
    y = b.section(y, &t("Always fix ({n})").replace("{n}", &n.to_string()));
    y = if n == 0 {
        let hint = t("Words you convert with {key} and then keep typing after show up here.")
            .replace("{key}", &hotkey);
        b.para(LEFT, y, WIDTH, &hint, F::Caption, p.faint) + y
    } else {
        chips(b, y + 22.0, &c.learned_words, Hit::RemoveLearned, true)
    };
    if c.learn_auto || !c.auto_words.is_empty() {
        y += 20.0;
        let n = c.auto_words.len();
        y = b.section(
            y,
            &t("Fixed on their own ({n})").replace("{n}", &n.to_string()),
        );
        y = if n == 0 {
            b.para(
                LEFT,
                y,
                WIDTH,
                t("Words whose fix you take with the accept key 5 times show up here."),
                F::Caption,
                p.faint,
            ) + y
        } else {
            chips(b, y + 22.0, &c.auto_words, Hit::RemoveAuto, true)
        };
    }
    if c.learn_own || !c.own_words.is_empty() {
        y += 20.0;
        let n = c.own_words.len();
        y = b.section(y, &t("Your words ({n})").replace("{n}", &n.to_string()));
        y = if n == 0 {
            b.para(
                LEFT,
                y,
                WIDTH,
                t("Words PhitPup offered to fix that you typed on past 5 times show up here."),
                F::Caption,
                p.faint,
            ) + y
        } else {
            chips(b, y, &c.own_words, Hit::RemoveOwn, false)
        };
    }
    let any = [
        &c.ignore_words,
        &c.learned_words,
        &c.auto_words,
        &c.own_words,
    ]
    .iter()
    .any(|l| !l.is_empty());
    if any {
        y += 8.0;
        b.text(
            R::new(LEFT, y, WIDTH, 18.0),
            t("Click a word to remove it."),
            F::Caption,
            p.faint,
            LINE,
        );
        y += 18.0;
    }
    let learned = [
        &c.dismissed_words,
        &c.accepted_words,
        &c.auto_words,
        &c.passed_words,
        &c.own_words,
    ]
    .iter()
    .any(|l| !l.is_empty());
    if learned {
        y += 12.0;
        b.button(
            R::new(LEFT, y, 220.0, 32.0),
            t("Forget what it learned"),
            None,
            false,
            Hit::ClearLearned,
        );
        y += 40.0;
    }
    y
}

/// What PhitPup turns `word` into, for the Always fix list.
fn fix_of(word: &str) -> Option<String> {
    let fallback;
    let d = match APP.get() {
        Some(app) => &app.detector,
        None => {
            // The window preview runs without the app.
            use phitpup_core::{Detector, Layout};
            fallback = Detector::new(&Layout::us_qwerty(), &Layout::kedmanee());
            &fallback
        }
    };
    Some(d.convert(word, d.direction(word)?))
}

/// Words on the page, each with a ruled line and an x to remove it,
/// wrapping across the page; returns the y below them. With `fixes`, each
/// word is struck through with its fix written above in pen.
fn chips(b: &mut Builder, mut y: f32, words: &[String], hit: fn(usize) -> Hit, fixes: bool) -> f32 {
    let p = b.pal;
    let step = if fixes { 58.0 } else { 40.0 };
    let mut x = LEFT + 8.0;
    for (i, word) in words.iter().enumerate() {
        let w = (b.width(F::Word, word) + 30.0).min(WIDTH);
        if x + w > RIGHT && x > LEFT + 8.0 {
            x = LEFT + 8.0;
            y += step;
        }
        let r = R::new(x, y, w, 32.0);
        let hovered = b.hit(r, hit(i));
        if hovered {
            b.fill(r, 6.0, p.card_hover);
        }
        b.fill(R::new(x, y + 30.0, w, 1.0), 0.0, p.control_border);
        let tw = w - 24.0;
        let text = R::new(x + 4.0, y, tw, 32.0);
        if fixes {
            b.text(text, word, F::Word, p.sub, LINE);
            let ww = b.width(F::Word, word).min(tw);
            b.pen(
                vec![(x + 2.0, y + 17.0), (x + 6.0 + ww, y + 15.5)],
                1.6,
                p.accent,
            );
            if let Some(fix) = fix_of(word) {
                let above = R::new(x + 6.0, y - 28.0, w + 40.0, 30.0);
                b.text(above, &fix, F::Pen, p.accent, LINE);
            }
        } else {
            b.text(text, word, F::Word, p.text, LINE);
        }
        let ink = if hovered { p.accent } else { p.faint };
        b.text(
            R::new(x + w - 18.0, y, 16.0, 32.0),
            "×",
            F::Pen,
            ink,
            LINE | DT_CENTER,
        );
        x += w + 18.0;
    }
    y + step
}
