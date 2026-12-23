use phitpup_core::config::{Config, Language};
use phitpup_core::icon::Tone;

use super::super::Hit;
use super::super::render::{Builder, LINE, Shape};
use super::super::theme::{AUTHOR, F, G_LOCK, LEFT, R, RIGHT, ROW, TEAM, WIDTH};
use crate::i18n::t;
use crate::{settings, update};

/// How wide the buttons on the right are.
const BUTTON: f32 = 160.0;

/// The program itself: its language, starting, updates, help and about.
pub(super) fn app(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let p = b.pal;
    let y = b.title(y, t("App"));
    let y = language(b, c, y);
    let startup = settings::startup();
    let y = b.switch(
        y,
        t("Start with Windows"),
        startup.note(),
        Hit::Startup,
        startup.on(),
    );

    let button = |b: &mut Builder, cy: f32, label: &str, accent: bool, hit: Hit| {
        let r = R::new(RIGHT - 8.0 - BUTTON, cy - 16.0, BUTTON, 32.0);
        b.button(r, label, None, accent, hit);
    };

    let y = b.section(y, t("Updates"));
    let (caption, label, accent) = updates(update::state());
    let version = t("Version {v}").replace("{v}", env!("CARGO_PKG_VERSION"));
    let (cy, _) = b.row(y, &version, &caption, None);
    button(b, cy, &label, accent, Hit::Updates);
    let mut y = y + ROW;
    if !crate::store::packaged() {
        y = b.switch(
            y,
            t("Remind me to check"),
            t("Once this version is two months old."),
            Hit::Remind,
            c.remind_updates,
        );
    }

    let mut y = b.section(y, t("Help"));
    let copied = crate::report::COPIED.load(std::sync::atomic::Ordering::Relaxed);
    let caption = if copied {
        t("Copied. Paste it (Ctrl+V) into the report on GitHub.")
    } else {
        t("Opens GitHub. Never copies what you type.")
    };
    let (cy, _) = b.row(y, t("Report a problem"), caption, None);
    button(b, cy, t("Copy and report"), false, Hit::Report);
    y += ROW;
    if crate::store::packaged() {
        let caption = t("A review in the Microsoft Store helps others find it.");
        let (cy, _) = b.row(y, t("Rate PhitPup"), caption, None);
        button(b, cy, t("Rate it"), false, Hit::Rate);
        y += ROW;
    }
    let path = match crate::store::family_name() {
        Some(family) => format!(r"%LOCALAPPDATA%\Packages\{family}\LocalState\config.toml"),
        None => r"%APPDATA%\PhitPup\config.toml".into(),
    };
    let (cy, _) = b.row(y, t("Settings file"), &path, None);
    button(b, cy, t("Open"), false, Hit::OpenFile);
    y += ROW;

    let mut y = b.section(y, t("About"));
    b.shapes.push(Shape::Logo {
        r: R::new(LEFT + 8.0, y + 4.0, 52.0, 52.0),
        tone: Tone::Active,
    });
    let fixed = t("{n} words fixed for you").replace("{n}", &group_digits(settings::words_fixed()));
    let x = LEFT + 76.0;
    let lines = [
        ("ผิดปุ๊บ แก้ปั๊บ", F::Pen, p.text, 32.0),
        (fixed.as_str(), F::Strong, p.text, 22.0),
        (&format!("{AUTHOR} · {TEAM}"), F::Caption, p.sub, 20.0),
        (t("Free, open source (GPL-3.0)"), F::Caption, p.sub, 20.0),
    ];
    for (s, f, ink, h) in lines {
        b.text(R::new(x, y, RIGHT - x, h), s, f, ink, LINE);
        y += h;
    }
    y += 14.0;
    b.glyph(
        R::new(LEFT + 8.0, y, 16.0, 20.0),
        G_LOCK,
        F::SmallGlyph,
        p.sub,
    );
    y + b.para(
        LEFT + 32.0,
        y,
        WIDTH - 40.0,
        if crate::store::packaged() {
            t("PhitPup works offline: it has no networking code, and the Microsoft Store does the updating. What you type is kept in memory only until you click or switch windows, and is never sent anywhere. Saved are only your settings file, including the words on the Words page, and small notes beside it: how many words were fixed (never which), the last version that ran, when it last crashed and whether it asked for a review.")
        } else {
            t("PhitPup works offline: the part that sees your keys has no networking code. Only when you click Check for updates does the separate phitpup-update.exe ask the website for the newest version number and, if you agree, download the installer. What you type is kept in memory only until you click or switch windows, and is never sent anywhere. The only things saved are your settings file, including the words on the Words page, and small notes beside it: how many words were fixed (never which), the last version that ran, when it last crashed and the date of the last update reminder.")
        },
        F::Caption,
        p.sub,
    )
}

/// The language of the window: each choice on its own, the one that is on
/// in a box.
fn language(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let p = b.pal;
    // In both languages, for someone who cannot read the one shown.
    let (cy, _) = b.row(y, "ภาษา · Language", "", None);
    let choices = [
        (Language::Auto, t("Like Windows")),
        (Language::Thai, "ไทย"),
        (Language::English, "English"),
    ];
    let mut right = RIGHT - 8.0;
    for &(language, label) in choices.iter().rev() {
        let w = b.width(F::Body, label);
        let r = R::new(right - w - 24.0, cy - 16.0, w + 24.0, 32.0);
        if b.hit(r, Hit::Language(language)) {
            b.fill(r, 5.0, p.card_hover);
        }
        if c.language == language {
            b.chosen(r, 5.0);
        }
        let text = R::new(r.x + 12.0, r.y, w + 1.0, r.h);
        b.text(text, label, F::Body, p.text, LINE);
        right = r.x - 4.0;
    }
    y + ROW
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
