pub(super) mod app;
mod fixing;
mod programs;
mod shortcuts;
mod start;
mod words;

use std::cell::RefCell;
use std::sync::OnceLock;

use phitpup_core::config::Config;
use phitpup_core::{Detector, Layout};
use windows_sys::Win32::Graphics::Gdi::HDC;

use super::render::{Builder, LINE, Shape};
use super::theme::{DARK, F, H, LIGHT, R, SIDEBAR, W};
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

/// What tells a slip from a word. The window's tests run without the app.
pub(in crate::window) fn detector() -> &'static Detector {
    static ALONE: OnceLock<Detector> = OnceLock::new();
    match APP.get() {
        Some(app) => &app.detector,
        None => ALONE.get_or_init(|| Detector::new(&Layout::us_qwerty(), &Layout::kedmanee())),
    }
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
                // Tests draw the same page whatever is open on the machine.
                if cfg!(test) {
                    Vec::new()
                } else {
                    crate::context::quiet_programs_open()
                },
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
    let top = 28.0 - win.scroll;
    let bottom = match win.page {
        Page::Start => start::start(&mut b, c, win, top),
        Page::Fixing => fixing::fixing(&mut b, c, top),
        Page::Programs => programs::programs_page(&mut b, c, top),
        Page::Words => words::words(&mut b, c, win, top),
        Page::Shortcuts => shortcuts::shortcuts(&mut b, c, win, top),
        Page::App => app::app(&mut b, c, top),
    };
    b.bottom = bottom + 32.0;
    // How far down the page this is, when it does not all fit.
    let all = b.bottom + win.scroll;
    if all > H {
        let h = (H - 8.0) * H / all;
        let y = 4.0 + (H - 8.0 - h) * (win.scroll / (all - H)).min(1.0);
        b.fill(R::new(W - 8.0, y, 4.0, h), 2.0, pal.control_border);
    }
    sidebar(&mut b, c, win.page);
    // The keyboard focus ring around the focused item.
    if let Some(&(r, _)) = win.kb.and_then(|k| b.hits.iter().find(|&&(_, h)| h == k)) {
        b.shapes.push(Shape::Stroke {
            r: R::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0),
            rad: 6.0,
            width: 2.0,
            c: pal.text,
        });
    }
    b
}

fn sidebar(b: &mut Builder, c: &Config, page: Page) {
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
        let ink = if pg == page { p.pen_text } else { p.text };
        let label = t(label);
        b.text(R::new(x, r.y, r.w - 16.0, r.h), label, F::Strong, ink, LINE);
        if pg == page {
            let tw = b.width(F::Strong, label);
            b.circle(R::new(x, r.y + 9.0, tw, 20.0));
        }
    }

    // What it keeps to itself, and where to see what it keeps.
    let line = |up: f32| R::new(28.0, H - up, SIDEBAR - 40.0, 20.0);
    let keeps = c.learn || c.learn_auto || c.learn_own || c.has_words();
    b.text(
        line(82.0),
        t("Never sends what you type"),
        F::Strong,
        p.text,
        LINE,
    );
    let kept = if keeps {
        t("Keeps some words on this PC")
    } else {
        t("No words are kept right now")
    };
    b.text(line(62.0), kept, F::Caption, p.sub, LINE);
    let y = H - 40.0;
    let x = b.link(28.0, y, t("See the words"), Hit::Nav(Page::Words));
    let help = t("How to use");
    b.link(x + 24.0, y, help, Hit::Nav(Page::Start));
    if page == Page::Start {
        let w = b.width(F::Caption, help);
        b.circle(R::new(x + 24.0, y + 5.0, w, 14.0));
    }
}
