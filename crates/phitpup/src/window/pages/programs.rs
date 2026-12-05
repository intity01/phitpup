use phitpup_core::config::Config;
use windows_sys::Win32::Graphics::Gdi::DT_CENTER;

use super::super::Hit;
use super::super::render::{Builder, LINE};
use super::super::theme::{F, G_ADD, G_CLOSE, LEFT, R, RIGHT, WIDTH};
use super::{editors, programs};
use crate::i18n::t;

pub(super) fn programs_page(b: &mut Builder, c: &Config, y: f32) -> f32 {
    let p = b.pal;
    let mut y = b.title(y, t("Programs"));
    y += b.para(
        LEFT,
        y,
        WIDTH,
        t("Choose programs where PhitPup stays out of the way."),
        F::Body,
        p.sub,
    );
    y += 16.0;
    b.text(
        R::new(LEFT, y, 300.0, 32.0),
        t("Your programs"),
        F::Strong,
        p.text,
        LINE,
    );
    b.button(
        R::new(RIGHT - 160.0, y, 160.0, 32.0),
        t("Add a program"),
        Some(G_ADD),
        true,
        Hit::AddProgram,
    );
    y += 44.0;

    let list = programs(c);
    if list.is_empty() {
        b.card(R::new(LEFT, y, WIDTH, 68.0), false);
        b.text(
            R::new(LEFT + 20.0, y, WIDTH - 40.0, 68.0),
            t("Nothing added yet. Add a game or an app where PhitPup should do nothing."),
            F::Body,
            p.sub,
            LINE | DT_CENTER,
        );
        y += 72.0;
    }
    let hotkey = c.hotkey.label();
    for (i, (name, off)) in list.iter().enumerate() {
        let caption = if *off {
            t("Off: PhitPup does nothing here.").to_string()
        } else {
            t("No bubble: only {key} works here.").replace("{key}", &hotkey)
        };
        let (cy, _) = b.row(y, 64.0, 64.0, name, &caption, None);

        let x = R::new(RIGHT - 16.0 - 32.0, cy - 16.0, 32.0, 32.0);
        if b.hit(x, Hit::RemoveProgram(i)) {
            b.fill(x, 4.0, p.control_hover);
        }
        b.glyph(x, G_CLOSE, F::SmallGlyph, p.sub);

        let seg = R::new(x.x - 16.0 - 200.0, cy - 16.0, 200.0, 32.0);
        for (j, (label, kind)) in [(t("Off"), true), (t("No bubble"), false)]
            .into_iter()
            .enumerate()
        {
            let half = R::new(seg.x + j as f32 * 100.0, seg.y, 100.0, 32.0);
            let hovered = b.hit(half, Hit::Kind(i, kind));
            let chosen = *off == kind;
            if hovered && !chosen {
                b.fill(half.inset(3.0), 6.0, p.card_hover);
            }
            let ink = if chosen { p.accent } else { p.sub };
            b.text(half, label, F::Strong, ink, LINE | DT_CENTER);
            if chosen {
                let w = b.width(F::Strong, label);
                b.circle(R::new(half.x + (half.w - w) / 2.0, half.y + 7.0, w, 18.0));
            }
        }
        y += 68.0;
    }

    y += 20.0;
    y = b.section(y, t("Built in"));
    y += b.para(
        LEFT,
        y,
        WIDTH,
        t("Always off: password fields, password managers (KeePass, 1Password, Bitwarden and others), Windows sign-in prompts, remote desktop and virtual machines."),
        F::Caption,
        p.sub,
    );
    y += 6.0;
    y += b.para(
        LEFT,
        y,
        WIDTH,
        t("No bubble: terminals and code editors (Windows Terminal, PowerShell, VS Code, Cursor, Visual Studio, JetBrains IDEs and others)."),
        F::Caption,
        p.sub,
    );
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
        let (cy, hovered) = b.row(y, 64.0, 64.0, name, caption, Some(Hit::EditorBubble(i)));
        b.toggle(cy, on, hovered);
        y += 68.0;
    }
    y
}
