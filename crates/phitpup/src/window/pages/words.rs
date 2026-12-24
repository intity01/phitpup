use phitpup_core::config::{Config, Count};
use windows_sys::Win32::Graphics::Gdi::DT_CENTER;

use super::super::render::{Builder, LINE};
use super::super::theme::{F, G_ADD, G_LOCK, LEFT, R, RIGHT, WIDTH};
use super::super::{Hit, Win};
use super::detector;
use crate::i18n::t;

/// A word on the page.
struct Chip<'a> {
    word: &'a str,
    /// What it is turned into.
    fix: Option<String>,
    /// Small print after it.
    note: String,
    hit: Hit,
}

/// Every word PhitPup keeps, by what it does with it. This is the page the
/// promise under the page list points to: a new list of words in the
/// settings file belongs here too.
pub(super) fn words(b: &mut Builder, c: &Config, win: &Win, y: f32) -> f32 {
    let p = b.pal;
    let y = b.title(y, t("Words"));
    let r = R::new(LEFT, y, WIDTH, 60.0);
    b.fill(r, 8.0, p.key);
    b.stroke(r, 8.0, p.border);
    b.glyph(
        R::new(LEFT + 14.0, y + 12.0, 16.0, 20.0),
        G_LOCK,
        F::SmallGlyph,
        p.text,
    );
    let (x, w) = (LEFT + 40.0, WIDTH - 52.0);
    b.text(
        R::new(x, y + 11.0, w, 20.0),
        t("Every word PhitPup remembers is on this page"),
        F::Strong,
        p.text,
        LINE,
    );
    b.text(
        R::new(x, y + 32.0, w, 18.0),
        t("Kept on this PC, never sent. Click a word to delete it."),
        F::Caption,
        p.sub,
        LINE,
    );
    let y = b.switch(
        y + 68.0,
        t("Learn from my corrections"),
        t("Remembers what you undo, keep, or hide 3 times."),
        Hit::Learn,
        c.learn,
    );

    let left: Vec<Chip> = (c.ignore_words.iter().enumerate())
        .map(|(i, w)| (w, Hit::RemoveWord(i)))
        .chain((c.own_words.iter().enumerate()).map(|(i, w)| (w, Hit::RemoveOwn(i))))
        .map(|(word, hit)| Chip {
            word,
            fix: None,
            note: String::new(),
            hit,
        })
        .collect();
    let y = heading(b, y, t("Leave alone ({n})"), left.len());
    let hint = t("Press Shift+Esc while the bubble shows a word, or type it here.");
    let y = list(b, y, &left, hint) + 6.0;
    let mut y = add_field(b, win, y);

    let fixes: Vec<Chip> = (c.learned_words.iter().enumerate())
        .map(|(i, w)| (w, Hit::RemoveLearned(i), ""))
        .chain(
            (c.auto_words.iter().enumerate())
                .map(|(i, w)| (w, Hit::RemoveAuto(i), t("on its own"))),
        )
        .map(|(word, hit, note)| Chip {
            word,
            fix: fix_of(word),
            note: note.into(),
            hit,
        })
        .collect();
    y = heading(b, y, t("Fix to this ({n})"), fixes.len());
    let hint = t("Words you convert with {key} and then keep typing after show up here.")
        .replace("{key}", &c.hotkey.label());
    y = list(b, y, &fixes, &hint);

    let counted = c.counting();
    if !counted.is_empty() {
        let chips: Vec<Chip> = counted
            .iter()
            .enumerate()
            .map(|(i, (word, what, n))| Chip {
                word,
                fix: None,
                note: match what {
                    Count::Hidden => t("Esc {n} of {m}"),
                    Count::Taken => t("taken {n} of {m}"),
                    Count::Passed => t("typed past {n} of {m}"),
                }
                .replace("{n}", &n.to_string())
                .replace("{m}", &what.of().to_string()),
                hit: Hit::RemoveCount(i),
            })
            .collect();
        y = heading(b, y, t("Counting ({n})"), chips.len());
        y = list(b, y, &chips, "");
        y = small(b, y + 4.0, t("When its count is full, the word moves up."));
    }

    y = b.section(y, t("Remember more"));
    y = b.switch(
        y,
        t("Fix on its own after 5 Tabs"),
        t("Turning it off forgets these words."),
        Hit::LearnAuto,
        c.learn_auto,
    );
    y = b.switch(
        y,
        t("Learn my own words"),
        t("Turning it off forgets these words."),
        Hit::LearnOwn,
        c.learn_own,
    );
    if !c.has_words() {
        return y;
    }
    y += 16.0;
    let button = |x: f32| R::new(x, y, 150.0, 32.0);
    let x = LEFT + 8.0;
    if !win.asking {
        let label = t("Delete every word");
        b.button(button(x), label, None, false, Hit::AskForget);
        return y + 32.0;
    }
    b.button(button(x), t("Delete all"), None, true, Hit::Forget);
    b.button(button(x + 158.0), t("Keep them"), None, false, Hit::Keep);
    let r = R::new(x + 324.0, y, WIDTH - 332.0, 32.0);
    let ask = t("Cannot be undone. Sure?");
    b.text(r, ask, F::Strong, p.error, LINE);
    y + 32.0
}

fn heading(b: &mut Builder, y: f32, s: &str, n: usize) -> f32 {
    b.section(y, &s.replace("{n}", &n.to_string()))
}

fn small(b: &mut Builder, y: f32, s: &str) -> f32 {
    let c = b.pal.sub;
    y + b.para(LEFT + 8.0, y, WIDTH - 16.0, s, F::Caption, c)
}

/// The words of a group, or a `hint` how words get there.
fn list(b: &mut Builder, y: f32, words: &[Chip], hint: &str) -> f32 {
    if words.is_empty() {
        small(b, y, hint)
    } else {
        chips(b, y, words)
    }
}

/// The line to write a word on, and its button.
fn add_field(b: &mut Builder, win: &Win, y: f32) -> f32 {
    let line = R::new(LEFT + 8.0, y, WIDTH - 120.0, 36.0);
    let hint = t("A word to leave alone, e.g. gdp");
    b.field(line, &win.draft, hint, win.focus, win.caret_on);
    b.button(
        R::new(RIGHT - 96.0, y + 2.0, 96.0, 32.0),
        t("Add"),
        Some(G_ADD),
        true,
        Hit::AddWord,
    );
    let Some(note) = &win.note else {
        return y + 40.0;
    };
    let c = b.pal.error;
    let r = R::new(LEFT + 8.0, y + 40.0, WIDTH - 16.0, 18.0);
    b.text(r, note, F::Caption, c, LINE);
    y + 62.0
}

/// What PhitPup turns `word` into.
fn fix_of(word: &str) -> Option<String> {
    let d = detector();
    Some(d.convert(word, d.direction(word)?))
}

/// Words on the page, each with a ruled line and an x to remove it,
/// wrapping across the page; returns the y below them. One with a fix is
/// struck through in pen, with the fix beside it.
fn chips(b: &mut Builder, mut y: f32, chips: &[Chip]) -> f32 {
    const STEP: f32 = 38.0;
    let p = b.pal;
    let left = LEFT + 8.0;
    let mut x = left;
    for chip in chips {
        let word_w = b.width(F::Word, chip.word);
        let part = |b: &Builder, f: F, s: &str| match s {
            "" => 0.0,
            s => b.width(f, s) + 8.0,
        };
        let fix = chip.fix.as_deref().unwrap_or("");
        let (fix_w, note_w) = (part(b, F::Pen, fix), part(b, F::Caption, &chip.note));
        let w = (word_w + fix_w + note_w + 28.0).min(RIGHT - left);
        if x + w > RIGHT && x > left {
            x = left;
            y += STEP;
        }
        let r = R::new(x, y, w, 32.0);
        let hovered = b.hit(r, chip.hit);
        if hovered {
            b.fill(r, 6.0, p.card_hover);
        }
        b.fill(R::new(x, y + 31.0, w, 1.0), 0.0, p.control_border);
        let mut tx = x + 4.0;
        // Room for a part, short of the x.
        let room = |tx: f32, part: f32| R::new(tx, y, part.min(x + w - 22.0 - tx), 32.0);
        if fix.is_empty() {
            b.text(room(tx, word_w + 2.0), chip.word, F::Word, p.text, LINE);
        } else {
            b.struck(tx, y + 16.0, chip.word);
            b.text(
                room(tx + word_w + 8.0, fix_w),
                fix,
                F::Pen,
                p.pen_text,
                LINE,
            );
        }
        tx += word_w + fix_w + 8.0;
        if !chip.note.is_empty() {
            b.text(room(tx, note_w), &chip.note, F::Caption, p.sub, LINE);
        }
        b.text(
            R::new(x + w - 20.0, y, 16.0, 32.0),
            "×",
            F::Pen,
            if hovered { p.text } else { p.sub },
            LINE | DT_CENTER,
        );
        x += w + 16.0;
    }
    y + STEP
}
