use phitpup_core::config::{Config, Language, Mode};
use windows_sys::Win32::Graphics::Gdi::DT_CENTER;

use super::super::Hit;
use super::super::render::{Builder, LINE};
use super::super::theme::{F, LEFT, R, RIGHT, WIDTH};
use super::paused;
use crate::i18n::t;
use crate::settings;

pub(super) fn general(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let p = b.pal;
    let mut y = b.title(y, t("General"));

    let on = !paused();
    let caption = if on {
        ""
    } else {
        t("Paused. Every key passes through untouched.")
    };
    let (cy, hovered) = b.row(y, 68.0, 68.0, t("PhitPup is on"), caption, Some(Hit::On));
    b.toggle(cy, on, hovered);
    y += 72.0;

    // In both languages, for someone who cannot read the one shown.
    let (cy, _) = b.row(y, 68.0, 68.0, "ภาษา · Language", "", None);
    let choices = [
        (Language::Auto, t("Like Windows")),
        (Language::Thai, "ไทย"),
        (Language::English, "English"),
    ];
    let mut x = RIGHT - 8.0;
    for &(language, label) in choices.iter().rev() {
        let w = b.width(F::Body, label);
        x -= w;
        let r = R::new(x - 8.0, cy - 16.0, w + 16.0, 32.0);
        let hovered = b.hit(r, Hit::Language(language));
        if hovered {
            b.fill(r, 6.0, p.card_hover);
        }
        let chosen = c.language == language;
        let ink = if chosen { p.accent } else { p.text };
        b.text(
            R::new(x, cy - 10.0, w + 1.0, 20.0),
            label,
            F::Body,
            ink,
            LINE,
        );
        if chosen {
            b.circle(R::new(x, cy - 9.0, w, 18.0));
        }
        x -= 24.0;
    }
    y += 72.0;

    let options = [
        (
            Mode::Suggest,
            t("Suggest while typing").to_string(),
            t("{key} accepts, Esc hides.").replace("{key}", &c.accept_key.label()),
        ),
        (
            Mode::Auto,
            t("Fix automatically on Space or Enter").to_string(),
            t("Only sure words. {key} undoes.").replace("{key}", &c.hotkey.label()),
        ),
        (
            Mode::Manual,
            t("Only when I press {key}").replace("{key}", &c.hotkey.label()),
            t("Press again to go one word back.").to_string(),
        ),
    ];
    let h = 68.0 + 56.0 * options.len() as f32 + 6.0;
    b.row(y, h, 68.0, t("When to offer a fix"), "", None);
    for (i, (mode, title, caption)) in options.iter().enumerate() {
        let r = R::new(LEFT + 1.0, y + 66.0 + i as f32 * 56.0, WIDTH - 2.0, 54.0);
        let hovered = b.hit(r, Hit::Mode(*mode));
        if hovered {
            b.fill(r.inset(2.0), 6.0, p.card_hover);
        }
        let cy = r.y + r.h / 2.0;
        let chosen = c.mode == *mode;
        let x = LEFT + 40.0;
        let tw = WIDTH - 60.0 - 230.0;
        let ink = if chosen { p.accent } else { p.text };
        b.text(R::new(x, cy - 19.0, tw, 20.0), title, F::Strong, ink, LINE);
        if chosen {
            let w = b.width(F::Strong, title);
            b.circle(R::new(x, cy - 18.0, w, 18.0));
        }
        let x = LEFT + 40.0;
        b.text(
            R::new(x, cy + 3.0, tw, 18.0),
            caption,
            F::Caption,
            p.sub,
            LINE,
        );
        mode_picture(b, c, *mode, cy);
    }
    y += h + 4.0;

    if c.mode == Mode::Auto {
        let (cy, hovered) = b.row(
            y,
            68.0,
            68.0,
            t("Switch while I type"),
            t("Fixes a word, and the language, before you finish it."),
            Some(Hit::SwitchMidword),
        );
        b.toggle(cy, c.switch_midword, hovered);
        y += 72.0;
    }

    let startup = settings::startup();
    let toggles = [
        (
            t("Underline the word instead of a bubble"),
            "",
            Hit::Underline,
            c.underline,
        ),
        (
            t("Show the bubble above the line"),
            t("Keeps search suggestions in view."),
            Hit::BubbleAbove,
            c.bubble_above,
        ),
        (
            t("Show the language at the cursor"),
            t("A small TH or EN for a moment when it changes."),
            Hit::ShowLanguage,
            c.show_language,
        ),
        (
            t("Fix Thai typed in the wrong order"),
            t("Such as เเม่ → แม่, ทํา → ทำ, ก่ี → กี่. Tab accepts."),
            Hit::Spelling,
            c.spelling,
        ),
        (
            t("Fix Caps Lock slips and doubled words"),
            t("Such as hELLO \u{2192} Hello and the the \u{2192} the."),
            Hit::Typos,
            c.typos,
        ),
        (
            t("Suggest words typed with a slip"),
            t(
                "Such as \u{0E2A}\u{0E49}\u{0E27}\u{0E2A}\u{0E14}\u{0E35} \u{2192} \u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35} and teh \u{2192} the. Only suggested.",
            ),
            Hit::Slips,
            c.slips,
        ),
        (
            t("Start with Windows"),
            startup.note(),
            Hit::Startup,
            startup.on(),
        ),
        (
            t("Turn off in full-screen windows"),
            t("Games, videos and presentations."),
            Hit::Fullscreen,
            c.off_in_fullscreen,
        ),
    ];
    for (title, caption, hit, val) in toggles {
        let (cy, hovered) = b.row(y, 68.0, 68.0, title, caption, Some(hit));
        b.toggle(cy, val, hovered);
        y += 72.0;
    }

    let path = match crate::store::family_name() {
        Some(family) => format!(r"%LOCALAPPDATA%\Packages\{family}\LocalState\config.toml"),
        None => r"%APPDATA%\PhitPup\config.toml".into(),
    };
    let (cy, _) = b.row(y, 68.0, 68.0, t("Settings file"), &path, None);
    b.button(
        R::new(RIGHT - 20.0 - 96.0, cy - 16.0, 96.0, 32.0),
        t("Open"),
        None,
        false,
        Hit::OpenFile,
    );
    y + 68.0
}

/// What each fix option looks like, drawn small on the right:
/// a bubble under the slip, the slip crossed out and fixed, or the hotkey.
fn mode_picture(b: &mut Builder, c: &Config, mode: Mode, cy: f32) {
    let p = b.pal;
    let slip = "l;ylfu";
    let fixed = "\u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35}";
    let right = RIGHT - 12.0;
    match mode {
        Mode::Suggest => {
            // The bubble as it really looks: the fix and the key that takes it.
            let key = c.accept_key.label();
            let fw = b.width(F::Word, fixed);
            let kw = b.width(F::Key, &key) + 12.0;
            let bubble = R::new(right - (fw + kw + 26.0), cy - 15.0, fw + kw + 26.0, 30.0);
            let sw = b.width(F::Word, slip);
            let sx = bubble.x - 12.0 - sw;
            b.text(
                R::new(sx, cy - 10.0, sw + 2.0, 20.0),
                slip,
                F::Word,
                p.sub,
                LINE,
            );
            b.fill(bubble, 6.0, p.key);
            b.stroke(bubble, 6.0, p.key_border);
            b.text(
                R::new(bubble.x + 8.0, cy - 10.0, fw + 2.0, 20.0),
                fixed,
                F::Word,
                p.accent,
                LINE,
            );
            let k = R::new(bubble.x + fw + 18.0, cy - 10.0, kw, 20.0);
            b.fill(k, 4.0, p.card_hover);
            b.text(k, &key, F::Key, p.sub, LINE | DT_CENTER);
        }
        Mode::Auto => {
            let fw = b.width(F::Word, fixed);
            let fx = right - fw;
            b.text(
                R::new(fx, cy - 10.0, fw + 2.0, 20.0),
                fixed,
                F::Word,
                p.text,
                LINE,
            );
            let sw = b.width(F::Word, slip);
            let sx = fx - 34.0 - sw;
            b.text(
                R::new(sx, cy - 10.0, sw + 2.0, 20.0),
                slip,
                F::Word,
                p.sub,
                LINE,
            );
            b.pen(
                vec![(sx - 2.0, cy + 1.0), (sx + sw + 2.0, cy - 1.0)],
                1.6,
                p.accent,
            );
            b.text(
                R::new(fx - 30.0, cy - 10.0, 24.0, 20.0),
                "\u{2192}",
                F::Word,
                p.sub,
                LINE | DT_CENTER,
            );
        }
        Mode::Manual => {
            b.keycaps(right, cy, &c.hotkey.caps(), true);
        }
    }
}
