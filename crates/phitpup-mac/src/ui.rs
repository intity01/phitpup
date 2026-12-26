//! What the person sees: the bubble, the menu in the menu bar and the
//! window. All of it runs on the main thread; the thread that watches the
//! keys only leaves a note here with [`later`].

use std::cell::{Cell, OnceCell};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSSpellChecker, NSWorkspace};
use objc2_foundation::{NSBundle, NSLocale, NSString, ns_string};
use phitpup_core::config::Language;
use phitpup_core::fix::Suggestion;
use phitpup_core::model::Lang;

use crate::ax::{self, Before, Rect};
use crate::bubble::{Bubble, Shown};
use crate::host::Host;
use crate::keys::{self, ON_SCREEN, app};
use crate::{apps, menu, settings, sys, window};

/// The front app's identifier and name.
#[derive(Clone, Default)]
pub struct Front {
    pub id: String,
    pub name: String,
}

pub struct Ui {
    /// Also keeps the host, which macOS calls but does not keep.
    pub menu: menu::Menu,
    pub window: window::Window,
    bubble: Bubble,
    pub front: std::cell::RefCell<Front>,
    /// How often the place of this offer was asked for.
    tries: Cell<u32>,
    waiting: Cell<bool>,
    /// Whether the text before the caret was looked at since it moved.
    looked: Cell<Option<u64>>,
    /// Until when the note "Fixed" stays, while it is there.
    note: Cell<Option<Instant>>,
    allowed: Cell<bool>,
}

impl Ui {
    /// Where `word`, which was just typed, is.
    fn place(&self, word: &str) -> Option<ax::Place> {
        (self.window.place(word)).unwrap_or_else(|| ax::place(word))
    }
}

thread_local! {
    static UI: OnceCell<Ui> = const { OnceCell::new() };
}

/// Runs `f` with the interface; nothing if not on its thread or not yet up.
pub fn with<R>(f: impl FnOnce(&Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.get().map(f))
}

/// Has the main thread do `work` as soon as it can. Safe from any thread.
pub fn later(work: fn()) {
    sys::on_main(0, work);
}

/// Runs the program, with `page` of the window open if asked for.
pub fn run(page: Option<String>) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    app().state().config = settings::load();
    std::thread::spawn(|| {
        // The word lists for slips take a moment to set up; not on the
        // first word typed.
        use phitpup_core::{Layout, near::Near};
        Near::shared(Lang::English, &Layout::us_qwerty());
        Near::shared(Lang::Thai, &Layout::kedmanee());
    });
    let application = NSApplication::sharedApplication(mtm);
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let host = Host::new(mtm);
    host.serve(&application);
    let ui = Ui {
        menu: menu::Menu::new(mtm, &host),
        window: window::Window::new(mtm, &host),
        bubble: Bubble::new(mtm),
        front: Default::default(),
        tries: Cell::new(0),
        waiting: Cell::new(false),
        looked: Cell::new(None),
        note: Cell::new(None),
        allowed: Cell::new(false),
    };
    UI.with(|u| u.set(ui).map_err(|_| "started twice"))?;
    front_changed();
    let first = !settings::path().exists();
    if let Some(page) = page {
        if page == "menu" {
            sys::on_main(1500, || {
                with(|ui| ui.menu.open());
            });
        } else {
            with(|ui| ui.window.open(&page));
        }
    } else if !sys::allowed() || first {
        with(|ui| ui.window.open("start"));
    }
    let config = app().state().config.clone();
    settings::save(&config);
    permission();
    application.run();
    Ok(())
}

/// Starts once the person allows it, and stops if they no longer do.
fn permission() {
    let now = sys::allowed();
    let was = with(|ui| ui.allowed.replace(now)).unwrap_or(now);
    if now && !was {
        static STARTED: std::sync::Once = std::sync::Once::new();
        STARTED.call_once(|| {
            std::thread::spawn(|| {
                if let Err(why) = keys::watch() {
                    eprintln!("[phitpup] {why}");
                }
            });
            eprintln!("[phitpup] ready");
        });
        sys::show_keys(true);
    } else if was && !now {
        sys::show_keys(false);
        with(|ui| ui.window.open("start"));
    }
    if now != was {
        refresh();
    }
    keyboards();
    see_macos_corrects();
    sys::on_main(1000, permission);
}

/// Follows the keyboards the person types on.
fn keyboards() {
    if let Some((english, thai)) = sys::new_keyboards() {
        eprintln!("[phitpup] keyboards: {}, {}", english.name(), thai.name());
        app().keyboards(&english, &thai);
        offer_changed();
    }
}

/// Whether macOS corrects words by itself. Its bubble is under the word, so
/// PhitPup's then goes over it.
pub fn macos_corrects() -> bool {
    keys::MACOS_CORRECTS.load(Ordering::Relaxed)
}

fn see_macos_corrects() {
    let now = NSSpellChecker::isAutomaticSpellingCorrectionEnabled()
        || NSSpellChecker::isAutomaticCapitalizationEnabled();
    if keys::MACOS_CORRECTS.swap(now, Ordering::Relaxed) != now {
        eprintln!("[phitpup] macOS corrects words by itself: {now}");
        refresh();
    }
}

/// Whether the texts are in Thai.
pub fn thai() -> bool {
    match app().state().config.language {
        Language::Thai => true,
        Language::English => false,
        Language::Auto => NSLocale::preferredLanguages()
            .firstObject()
            .is_some_and(|l| l.to_string().starts_with("th")),
    }
}

pub fn t(thai_text: &'static str, english: &'static str) -> &'static str {
    if thai() { thai_text } else { english }
}

/// The settings changed: the menu and the window show it.
pub fn refresh() {
    gate();
    with(|ui| {
        ui.menu.refresh();
        ui.window.refresh();
    });
}

/// Writes the settings, changed by a key.
pub fn save() {
    let config = app().state().config.clone();
    settings::save(&config);
    refresh();
}

/// Another app came to the front.
pub fn front_changed() {
    let front = NSWorkspace::sharedWorkspace().frontmostApplication();
    let process = front.as_ref().map_or(0, |a| a.processIdentifier());
    let text = |s: Option<Retained<NSString>>| s.map(|s| s.to_string()).unwrap_or_default();
    let front = front.map_or_else(Front::default, |a| Front {
        id: text(a.bundleIdentifier()),
        name: text(a.localizedName()),
    });
    with(|ui| *ui.front.borrow_mut() = front);
    app().state().came_to_front(process);
    offer_changed();
    gate();
}

fn is_game(id: &str) -> bool {
    let url = NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(id));
    let kind = url
        .and_then(|u| NSBundle::bundleWithURL(&u))
        .and_then(|b| b.objectForInfoDictionaryKey(ns_string!("LSApplicationCategoryType")))
        .and_then(|k| k.downcast::<NSString>().ok());
    kind.is_some_and(|k| k.to_string().ends_with("games"))
}

fn gate() {
    let id = with(|ui| ui.front.borrow().id.clone()).unwrap_or_default();
    let game = !id.is_empty() && is_game(&id);
    let mut s = app().state();
    let gate = apps::gate(&s.config, &id, game);
    if gate != s.gate {
        s.gate = gate;
        s.forget();
    }
}

/// How long the app gets before the first look at its text.
const FIRST_LOOK: u32 = 30;
const NEXT_LOOK: u32 = 40;
/// Until an app that did not answer at all is asked again.
const SLOW_LOOK: u32 = 150;
const LOOKS: u32 = 6;

/// The word offered is another one, or there is none.
pub fn offer_changed() {
    let offers = app().state().offer.is_some();
    with(|ui| {
        ui.tries.set(0);
        if !offers {
            if ON_SCREEN.swap(false, Ordering::Relaxed) || ui.note.get().is_none() {
                ui.bubble.hide();
            }
        } else if !ui.waiting.replace(true) {
            sys::on_main(FIRST_LOOK, look);
        }
    });
}

fn look() {
    with(|ui| {
        ui.waiting.set(false);
        let (offer, epoch, typed, config, target) = {
            let s = app().state();
            let Some(offer) = s.offer.clone() else {
                return;
            };
            (
                offer,
                s.fixer.epoch(),
                s.fixer.text(),
                s.config.clone(),
                s.target(),
            )
        };
        let Some(place) = ui.place(&offer.word) else {
            // Nothing to type in, a password field, or an app too busy to
            // answer, as a browser just opened is: that one is asked again.
            ON_SCREEN.store(false, Ordering::Relaxed);
            ui.bubble.hide();
            if ui.tries.get() < LOOKS {
                if ui.tries.get() == 0 {
                    ax::wake(target);
                }
                ui.tries.set(ui.tries.get() + 1);
                ui.waiting.set(true);
                sys::on_main(SLOW_LOOK, look);
            }
            return;
        };
        if place.before == Before::Other && ui.tries.get() < LOOKS {
            ui.tries.set(ui.tries.get() + 1);
            ui.waiting.set(true);
            return sys::on_main(NEXT_LOOK, look);
        }
        // A word typed onto the end of one that was there is a piece of it.
        if let Before::Word(before) = place.before
            && typed == offer.word
            && ui.looked.replace(Some(epoch)) != Some(epoch)
        {
            let mut s = app().state();
            if s.fixer.epoch() == epoch && s.fixer.text_before(before) {
                s.refresh(&app().detector());
            }
        }
        if app().state().offer.as_ref() != Some(&offer) {
            // Typed on meanwhile: that key asks again.
            return;
        }
        let line = config.underline && place.word.is_some();
        // An app that does not say where its text is: under the box, but
        // inside a big one.
        let at = place.word.or(place.field.map(|f| Rect {
            h: f.h.min(80.0),
            w: 0.0,
            ..f
        }));
        let Some(at) = at else {
            ON_SCREEN.store(false, Ordering::Relaxed);
            return ui.bubble.hide();
        };
        ui.note.set(None);
        ui.bubble.show(
            offered(&offer, line),
            at,
            config.bubble_above || macos_corrects(),
        );
        ON_SCREEN.store(true, Ordering::Relaxed);
    });
}

fn tag(lang: Lang) -> &'static str {
    match lang {
        Lang::Thai => "TH",
        Lang::English => "EN",
    }
}

fn offered(s: &Suggestion, line: bool) -> Shown {
    Shown {
        tag: tag(s.edit.switch_to),
        word: s.edit.insert.trim().to_string(),
        keys: vec![("⇥", t("ใช้", "use")), ("esc", t("ไม่ใช้", "leave"))],
        line,
    }
}

static NEXT: std::sync::Mutex<Option<(Lang, bool)>> = std::sync::Mutex::new(None);

/// A fix is on its way: go on in `lang`, and say so if nobody asked for it.
/// Called where the keys are watched.
pub fn fixed(lang: Lang, on_its_own: bool) {
    *NEXT.lock().unwrap() = Some((lang, on_its_own));
    later(|| {
        let Some((lang, on_its_own)) = NEXT.lock().unwrap().take() else {
            return;
        };
        if !sys::switch_to(lang) {
            eprintln!("[phitpup] no {lang:?} keyboard is turned on");
        }
        if on_its_own {
            sys::on_main(120, note);
        }
    });
}

const NOTE: Duration = Duration::from_millis(1600);

/// "Fixed", for a moment, by the caret.
fn note() {
    let place = with(|ui| ui.place("")).flatten();
    let Some(at) = place.and_then(|p| p.word.or(p.field)) else {
        return;
    };
    if app().state().offer.is_some() {
        return;
    }
    with(|ui| {
        let lang = sys::lang().unwrap_or(Lang::Thai);
        let shown = Shown {
            tag: tag(lang),
            word: t("แก้แล้ว", "Fixed").into(),
            keys: vec![("⇧ ⌫", t("เอาคำเดิมคืน", "undo"))],
            line: false,
        };
        let at = Rect {
            h: at.h.min(80.0),
            ..at
        };
        let above = app().state().config.bubble_above || macos_corrects();
        ui.bubble.show(shown, at, above);
        ui.note.set(Some(Instant::now() + NOTE));
        sys::on_main(NOTE.as_millis() as u32 + 20, || {
            with(|ui| {
                if ui.note.get().is_some_and(|end| end <= Instant::now()) {
                    ui.note.set(None);
                    ui.bubble.hide();
                }
            });
        });
    });
}
