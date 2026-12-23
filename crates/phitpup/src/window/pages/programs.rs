use phitpup_core::config::Config;
use windows_sys::Win32::Graphics::Gdi::DT_CENTER;

use super::super::Hit;
use super::super::render::{Builder, LINE};
use super::super::theme::{F, G_ADD, G_CLOSE, G_CODE, G_LOCK, LEFT, R, RIGHT, ROW, WIDTH};
use super::{editors, programs};
use crate::i18n::t;

pub(super) fn programs_page(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let p = b.pal;
    let y = b.title(y, t("Programs"));
    let y = b.switch(
        y,
        t("Turn off in full-screen windows"),
        t("Games, videos and presentations."),
        Hit::Fullscreen,
        c.off_in_fullscreen,
    );
    let mut y = b.section(y, t("Your programs"));
    b.button(
        R::new(RIGHT - 160.0, y - 32.0, 160.0, 32.0),
        t("Add a program"),
        Some(G_ADD),
        true,
        Hit::AddProgram,
    );
    y += 4.0;

    let list = programs(c);
    if list.is_empty() {
        y += b.para(
            LEFT + 8.0,
            y,
            WIDTH - 16.0,
            t("Nothing added yet. Add a game or an app where PhitPup should do nothing."),
            F::Caption,
            p.sub,
        );
    }
    let hotkey = c.hotkey.label();
    for (i, (name, off)) in list.iter().enumerate() {
        let caption = if *off {
            t("Off: PhitPup does nothing here.").to_string()
        } else {
            t("No bubble: only {key} works here.").replace("{key}", &hotkey)
        };
        let (cy, _) = b.row(y, name, &caption, None);

        let x = R::new(RIGHT - 32.0, cy - 16.0, 32.0, 32.0);
        if b.hit(x, Hit::RemoveProgram(i)) {
            b.fill(x, 4.0, p.control_hover);
        }
        b.glyph(x, G_CLOSE, F::SmallGlyph, p.sub);

        let seg = R::new(x.x - 4.0 - 160.0, cy - 16.0, 160.0, 32.0);
        for (j, (label, kind)) in [(t("Off"), true), (t("No bubble"), false)]
            .into_iter()
            .enumerate()
        {
            let half = R::new(seg.x + j as f32 * 80.0, seg.y, 78.0, 32.0);
            let hovered = b.hit(half, Hit::Kind(i, kind));
            let chosen = *off == kind;
            if hovered && !chosen {
                b.fill(half.inset(3.0), 6.0, p.card_hover);
            }
            let ink = if chosen { p.text } else { p.sub };
            b.text(half, label, F::Strong, ink, LINE | DT_CENTER);
            if chosen {
                b.chosen(half, 5.0);
            }
        }
        y += ROW;
    }

    y = b.section(y, t("Built in"));
    let built_in = [
        (
            G_LOCK,
            t("Always off"),
            t("Passwords, password managers, Windows sign-in, Remote Desktop, virtual machines"),
        ),
        (
            G_CODE,
            t("No bubble"),
            t("Terminals and code editors: VS Code, Cursor, PowerShell and others"),
        ),
    ];
    for (glyph, title, names) in built_in {
        b.glyph(
            R::new(LEFT + 8.0, y + 1.0, 20.0, 20.0),
            glyph,
            F::SmallGlyph,
            p.text,
        );
        b.text(
            R::new(LEFT + 36.0, y, WIDTH - 44.0, 20.0),
            title,
            F::Strong,
            p.text,
            LINE,
        );
        y += 22.0;
        y += b.para(LEFT + 36.0, y, WIDTH - 44.0, names, F::Caption, p.sub);
        y += 10.0;
    }
    // The ones open now: some are used for chat too, where the bubble helps.
    let list = editors(c);
    if !list.is_empty() {
        y += 12.0;
    }
    for (i, name) in list.iter().enumerate() {
        let on = c.bubble_apps.contains(name);
        let caption = if on {
            t("Bubble on here too.")
        } else {
            t("No bubble. Turn it on if you also chat or write here.")
        };
        y = b.switch(y, name, caption, Hit::EditorBubble(i), on);
    }
    y
}
