pub(super) mod about;
mod general;
mod programs;
mod shortcuts;
mod start;
mod words;

use std::cell::RefCell;

use phitpup_core::config::Config;
use windows_sys::Win32::Graphics::Gdi::HDC;

use super::render::{Builder, LINE};
use super::theme::{DARK, F, H, LIGHT, R, SIDEBAR};
use super::{Hit, PAGES, Page, Win};
use crate::i18n::t;
use crate::{APP, settings};

pub(in crate::window) fn config() -> Config {
    APP.get()
        .map(|a| a.config.lock().unwrap().clone())
        .unwrap_or_default()
}

/// Changes the running settings and saves them.
pub(in crate::window) fn edit(f: impl FnOnce(&mut Config)) {
    let mut c = config();
    f(&mut c);
    settings::apply(c);
}

pub(in crate::window) fn paused() -> bool {
    APP.get()
        .is_some_and(|a| a.paused.load(std::sync::atomic::Ordering::Relaxed))
}

/// The built-in terminals and editors to offer the bubble in: those open
/// now and those it is already on in, sorted. Looked up at most every two
/// seconds, so a paint and the click after it see the same list.
pub(in crate::window) fn editors(c: &Config) -> Vec<String> {
    thread_local! {
        static OPEN: RefCell<Option<(std::time::Instant, Vec<String>)>> = const { RefCell::new(None) };
    }
    let open = OPEN.with_borrow_mut(|o| {
        if o.as_ref().is_none_or(|(at, _)| at.elapsed().as_secs() >= 2) {
            *o = Some((
                std::time::Instant::now(),
                crate::context::quiet_programs_open(),
            ));
        }
        o.as_ref().unwrap().1.clone()
    });
    let mut list = open;
    for a in &c.bubble_apps {
        if !list.contains(a) {
            list.push(a.clone());
        }
    }
    list.sort();
    list
}

pub(in crate::window) fn programs(c: &Config) -> Vec<(String, bool)> {
    let off = c.off_apps.iter().map(|a| (a.clone(), true));
    off.chain(c.quiet_apps.iter().map(|a| (a.clone(), false)))
        .collect()
}

pub(in crate::window) fn build<'a>(win: &'a Win, c: &Config, dc: HDC) -> Builder<'a> {
    let pal = if win.dark { &DARK } else { &LIGHT };
    let mut b = Builder {
        pal,
        mouse: win.mouse,
        dc,
        fonts: &win.fonts,
        scale: win.scale(),
        shapes: Vec::new(),
        texts: Vec::new(),
        hits: Vec::new(),
        input: None,
        bottom: 0.0,
    };
    let y = 28.0 - win.scroll;
    b.bottom = match win.page {
        Page::Start => start::start(&mut b, c, y),
        Page::General => general::general(&mut b, c, y),
        Page::Programs => programs::programs_page(&mut b, c, y),
        Page::Words => words::words(&mut b, c, win, y),
        Page::Shortcuts => shortcuts::shortcuts(&mut b, c, win, y),
        Page::About => about::about(&mut b, c, y),
    } + 28.0;

    // Keyboard focus ring (Tab moves it).
    if let Some(kb) = win.kb
        && let Some((r, _)) = b.hits.iter().find(|(_, h)| *h == kb)
    {
        let r = *r;
        b.stroke(r.inset(-2.0), 6.0, pal.accent);
        b.stroke(r.inset(-1.0), 5.0, pal.accent);
    }

    // Drawn last so it sits over scrolled content; its hits come last, so
    // `hit_at` finds them first.
    b.fill(R::new(0.0, 0.0, SIDEBAR, H), 0.0, pal.bg);
    sidebar(&mut b, win.page);
    b
}

fn sidebar(b: &mut Builder, page: Page) {
    let p = b.pal;
    // The notebook's margin line.
    b.fill(R::new(SIDEBAR - 2.0, 0.0, 2.0, H), 0.0, p.margin);
    b.text(
        R::new(28.0, 22.0, SIDEBAR - 40.0, 36.0),
        "ผิดปุ๊บ",
        F::Brand,
        p.text,
        LINE,
    );
    let name = if paused() {
        t("PhitPup · paused")
    } else {
        "PhitPup"
    };
    b.text(
        R::new(28.0, 58.0, SIDEBAR - 40.0, 18.0),
        name,
        F::Caption,
        p.sub,
        LINE,
    );

    for (i, (pg, label)) in PAGES.into_iter().enumerate() {
        let r = R::new(16.0, 104.0 + i as f32 * 46.0, SIDEBAR - 40.0, 38.0);
        let hovered = b.hit(r, Hit::Nav(pg));
        if hovered && pg != page {
            b.fill(r, 6.0, p.nav);
        }
        let x = r.x + 16.0;
        let ink = if pg == page { p.accent } else { p.text };
        let label = t(label);
        b.text(R::new(x, r.y, r.w - 16.0, r.h), label, F::Strong, ink, LINE);
        if pg == page {
            let tw = b.width(F::Strong, label);
            b.circle(R::new(x, r.y + 9.0, tw, 20.0));
        }
    }

    b.text(
        R::new(28.0, H - 66.0, SIDEBAR - 40.0, 24.0),
        "ไม่ส่ง ไม่จำที่พิมพ์",
        F::Pen,
        p.accent,
        LINE,
    );
    let version = t("Version {v}").replace("{v}", env!("CARGO_PKG_VERSION"));
    b.text(
        R::new(28.0, H - 40.0, SIDEBAR - 40.0, 18.0),
        &version,
        F::Caption,
        p.sub,
        LINE,
    );
}
