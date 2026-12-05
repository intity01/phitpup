use phitpup_core::config::{Config, Language, Mode};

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
        t("Watching for text typed in the wrong layout.")
    } else {
        t("Paused. Every key passes through untouched.")
    };
    let (cy, hovered) = b.row(y, 68.0, 68.0, t("PhitPup is on"), caption, Some(Hit::On));
    b.toggle(cy, on, hovered);
    y += 72.0;

    // In both languages, for someone who cannot read the one shown.
    let (cy, _) = b.row(
        y,
        68.0,
        68.0,
        "ภาษา · Language",
        t("The settings window, tray menu and messages."),
        None,
    );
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
            t("A bubble shows the fix. {key} accepts it, Esc hides it.")
                .replace("{key}", &c.accept_key.label()),
        ),
        (
            Mode::Auto,
            t("Fix automatically when I press Space").to_string(),
            t("Only words it is very sure about. A note shows each fix; {key} right after undoes it.")
                .replace("{key}", &c.hotkey.label()),
        ),
        (
            Mode::Manual,
            t("Only when I press {key}").replace("{key}", &c.hotkey.label()),
            t("Fixes the last word; press again to reach further back.").to_string(),
        ),
    ];
    let h = 68.0 + 56.0 * options.len() as f32 + 6.0;
    b.row(
        y,
        h,
        68.0,
        t("When to offer a fix"),
        t("The hotkey always works."),
        None,
    );
    for (i, (mode, title, caption)) in options.iter().enumerate() {
        let r = R::new(LEFT + 1.0, y + 66.0 + i as f32 * 56.0, WIDTH - 2.0, 54.0);
        let hovered = b.hit(r, Hit::Mode(*mode));
        if hovered {
            b.fill(r.inset(2.0), 6.0, p.card_hover);
        }
        let cy = r.y + r.h / 2.0;
        let chosen = c.mode == *mode;
        let x = LEFT + 40.0;
        let tw = WIDTH - 60.0;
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

    let toggles = [
        (
            t("Underline the word instead of a bubble"),
            t("Apps that cannot show it get the bubble."),
            Hit::Underline,
            c.underline,
        ),
        (
            t("Show the bubble above the line"),
            t("Keeps search suggestions and other lists in view."),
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
            t("Run PhitPup when you sign in."),
            Hit::Startup,
            settings::starts_with_windows(),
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
