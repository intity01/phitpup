use phitpup_core::config::Config;
use phitpup_core::icon::Tone;
use windows_sys::Win32::Graphics::Gdi::DT_RIGHT;

use super::super::Hit;
use super::super::render::{Builder, LINE, Shape};
use super::super::theme::{AUTHOR, F, G_LOCK, LEFT, R, RIGHT, TEAM, WIDTH};
use crate::i18n::t;
use crate::{settings, update};

pub(super) fn about(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let p = b.pal;
    let mut y = y + 8.0;
    b.shapes.push(Shape::Logo {
        r: R::new(LEFT, y, 64.0, 64.0),
        tone: Tone::Active,
    });
    let x = LEFT + 84.0;
    b.text(
        R::new(x, y + 2.0, WIDTH - 84.0, 36.0),
        "PhitPup",
        F::Title,
        p.text,
        LINE,
    );
    b.text(
        R::new(x, y + 38.0, WIDTH - 84.0, 28.0),
        "ผิดปุ๊บ แก้ปั๊บ",
        F::PenBig,
        p.accent,
        LINE,
    );
    y += 88.0;
    y += b.para(
        LEFT,
        y,
        WIDTH,
        t("Fixes text typed in the wrong keyboard layout, Thai and English."),
        F::Body,
        p.text,
    );
    y += 16.0;

    let version = env!("CARGO_PKG_VERSION");
    let fixed = group_digits(settings::words_fixed());
    let rows = [
        (t("Made by"), AUTHOR),
        (t("Team"), TEAM),
        (t("Version"), version),
        (t("License"), t("Free, open source (GPL-3.0)")),
        (t("Words fixed for you"), fixed.as_str()),
    ];
    for (title, value) in rows {
        let (cy, _) = b.row(y, 52.0, 52.0, title, "", None);
        let r = R::new(RIGHT - 20.0 - 260.0, cy - 10.0, 260.0, 20.0);
        b.text(r, value, F::Strong, p.text, LINE | DT_RIGHT);
        y += 56.0;
    }
    let (caption, label, accent) = updates(update::state());
    let (cy, _) = b.row(y, 68.0, 68.0, t("Updates"), &caption, None);
    let r = R::new(RIGHT - 20.0 - 170.0, cy - 16.0, 170.0, 32.0);
    b.button(r, &label, None, accent, Hit::Updates);
    y += 72.0;
    if !crate::store::packaged() {
        let (cy, hovered) = b.row(
            y,
            68.0,
            68.0,
            t("Remind me to check"),
            t("Once this version is two months old."),
            Some(Hit::Remind),
        );
        b.toggle(cy, c.remind_updates, hovered);
        y += 72.0;
    } else {
        let (cy, _) = b.row(
            y,
            68.0,
            68.0,
            t("Rate PhitPup"),
            t("A review in the Microsoft Store helps others find it."),
            None,
        );
        let r = R::new(RIGHT - 20.0 - 170.0, cy - 16.0, 170.0, 32.0);
        b.button(r, t("Rate it"), None, false, Hit::Rate);
        y += 72.0;
    }

    let copied = crate::report::COPIED.load(std::sync::atomic::Ordering::Relaxed);
    let caption = if copied {
        t("Copied. Paste it (Ctrl+V) into the report on GitHub.")
    } else {
        t("Copies your version and settings, never what you type, and opens GitHub.")
    };
    let (cy, _) = b.row(y, 68.0, 68.0, t("Report a problem"), caption, None);
    let r = R::new(RIGHT - 20.0 - 170.0, cy - 16.0, 170.0, 32.0);
    b.button(r, t("Copy and report"), None, false, Hit::Report);
    y += 72.0;

    y += 16.0;
    b.glyph(R::new(LEFT, y, 16.0, 20.0), G_LOCK, F::SmallGlyph, p.sub);
    y += b.para(
        LEFT + 24.0,
        y,
        WIDTH - 24.0,
        if crate::store::packaged() {
            t("PhitPup works offline: it has no networking code, and the Microsoft Store does the updating. What you type is kept in memory only until you click or switch windows, and is never sent anywhere. Saved are only your settings file, including the words you add, and small notes beside it: how many words were fixed (never which), the last version that ran, when it last crashed and whether it asked for a review.")
        } else {
            t("PhitPup works offline: the part that sees your keys has no networking code. Only when you click Check for updates does the separate phitpup-update.exe ask the website for the newest version number and, if you agree, download the installer. What you type is kept in memory only until you click or switch windows, and is never sent anywhere. The only things saved are your settings file, including the words you add, and small notes beside it: how many words were fixed (never which), the last version that ran, when it last crashed and the date of the last update reminder.")
        },
        F::Caption,
        p.sub,
    );
    y
}

/// 12345 as "12,345".
pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The Updates row's caption, button label and whether the button is the
/// main action.
fn updates(state: update::State) -> (String, String, bool) {
    use update::State;
    let mb = |bytes: u64| format!("{:.1} MB", bytes as f64 / 1_048_576.0);
    let store = crate::store::packaged();
    match state {
        State::Idle if store => (
            t("The Microsoft Store keeps PhitPup up to date.").into(),
            t("Check for updates").into(),
            false,
        ),
        State::Idle if update::helper().is_none() => (
            t("Opens the download page in your browser.").into(),
            t("Check for updates").into(),
            false,
        ),
        State::Idle => (
            t("Checks for a new version and installs it for you.").into(),
            t("Check for updates").into(),
            false,
        ),
        State::Checking => (
            t("Checking\u{2026}").into(),
            t("Checking\u{2026}").into(),
            false,
        ),
        State::Current => (
            t("You have the newest version.").into(),
            t("Check again").into(),
            false,
        ),
        // The Store does not say how big an update is until it downloads.
        State::Available(v, 0) => (
            t("Version {v} is out.").replace("{v}", &v),
            t("Install {v}").replace("{v}", &v),
            true,
        ),
        State::Available(v, size) => (
            t("Version {v} is out ({size}).")
                .replace("{v}", &v)
                .replace("{size}", &mb(size)),
            t("Install {v}").replace("{v}", &v),
            true,
        ),
        State::Downloading(done, total) => {
            let pct = (done * 100).checked_div(total).unwrap_or(0);
            (
                t("Downloading\u{2026} {pct}%").replace("{pct}", &pct.to_string()),
                t("Downloading\u{2026}").into(),
                false,
            )
        }
        State::Installing if store => (
            t("Installing. If PhitPup closes, open it again from Start.").into(),
            t("Installing\u{2026}").into(),
            false,
        ),
        State::Installing => (
            t("Installing. PhitPup will start again by itself.").into(),
            t("Installing\u{2026}").into(),
            false,
        ),
        State::Failed(why) => (crate::i18n::t_dyn(&why), t("Try again").into(), false),
    }
}
