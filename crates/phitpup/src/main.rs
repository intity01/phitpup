//! ผิดปุ๊บ (PhitPup): fix text typed with the wrong keyboard layout.
//!
//! Runs in the notification area. Clicking its icon opens the settings
//! window; everything is kept in `config.toml`.
//!
//! Shift+Backspace converts the last word between Thai and English (press
//! again to reach further back, and once more to undo), or the selection if
//! nothing was typed since the caret last moved.
//!
//! In suggest mode, a bubble under the caret offers the fix while the word is
//! being typed; Tab accepts it and Esc dismisses it. PhitPup stays out of
//! password fields, password managers, remote desktop and full-screen
//! windows, and keeps the bubble out of terminals and code editors.
//!
//! Threads: the main thread owns the keyboard and mouse hooks and runs their
//! message loop; it must answer each key within milliseconds. The worker
//! thread does the slow part (SendInput, the clipboard) when the hook posts
//! [`WM_FIX`] to it. The suggestion bubble also lives on the worker thread.
//! The tray icon and the focus watcher (UI Automation) have a thread each.

// No console window; `cargo run` still shows debug output through the
// handles it passes down.
#![cfg_attr(windows, windows_subsystem = "windows")]

/// `PHITPUP_DEBUG=1` prints what the program decides to stderr. It never
/// prints what was typed, only counts and reasons.
#[cfg(windows)]
static DEBUG: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var_os("PHITPUP_DEBUG").is_some());

macro_rules! debug {
    ($($t:tt)*) => {
        if *crate::DEBUG {
            eprintln!("[phitpup] {}", format_args!($($t)*));
        }
    };
}

#[cfg(windows)]
mod bubble;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod context;
#[cfg(windows)]
mod crash;
#[cfg(windows)]
mod edit;
#[cfg(windows)]
mod fonts;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod i18n;
#[cfg(windows)]
mod inject;
#[cfg(windows)]
mod layout;
#[cfg(windows)]
mod power;
#[cfg(windows)]
mod report;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod stamp;
#[cfg(windows)]
mod store;
#[cfg(windows)]
mod switch_key;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod uia;
#[cfg(windows)]
mod underline;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() {
    if let Err(e) = app::run() {
        eprintln!("phitpup: {e}");
        app::alert(&e);
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("phitpup currently runs on Windows only");
    std::process::exit(1);
}

#[cfg(windows)]
pub use app::{APP, App, WM_ACCEPT, WM_BUBBLE, WM_FIX, WM_PROBE, WM_SAVE};

#[cfg(windows)]
mod app {
    use std::sync::atomic::AtomicBool;
    use std::sync::{Mutex, OnceLock, mpsc};
    use std::time::{Duration, Instant};

    use phitpup_core::config::{Config, Mode};
    use phitpup_core::hotkey::VK_BACK;
    use phitpup_core::model::{Lang, Model};
    use phitpup_core::{Detector, Direction, Edit, Fixer, Suggestion};
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND};
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetMessageW, HWND_MESSAGE,
        MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MSG, MessageBoxW, PM_NOREMOVE, PeekMessageW,
        TranslateMessage, WM_APP,
    };

    use crate::{bubble, clipboard, context, edit, hook, inject, layout, power, settings, tray};

    /// Posted by the hook to the worker: the user pressed Shift+Backspace.
    pub const WM_FIX: u32 = WM_APP + 1;
    /// Posted by the hook to the worker: the suggestion changed.
    pub const WM_BUBBLE: u32 = WM_APP + 2;
    /// Posted by the hook to the worker: the accept key took the suggestion,
    /// or auto mode fixed a word on Space; the edit is waiting in
    /// [`App::accepted`].
    pub const WM_ACCEPT: u32 = WM_APP + 3;
    /// Posted by the hook to the worker: write [`App::config`] to the
    /// settings file (Shift+Esc added a word).
    pub const WM_SAVE: u32 = WM_APP + 4;
    /// Posted by the hook to the worker: typing started somewhere new; see
    /// whether it continues a word that is already there ([`probe`]).
    pub const WM_PROBE: u32 = WM_APP + 5;

    pub struct App {
        pub fixer: Mutex<Fixer>,
        pub detector: Detector,
        pub english: isize,
        pub thai: isize,
        pub worker: u32,
        /// Paused from the tray: keys pass untouched.
        pub paused: AtomicBool,
        pub config: Mutex<Config>,
        /// What the bubble shows, if anything.
        pub suggestion: Mutex<Option<Suggestion>>,
        pub accepted: Mutex<Option<Edit>>,
    }

    pub static APP: OnceLock<App> = OnceLock::new();

    impl App {
        pub fn mode(&self) -> Mode {
            self.config.lock().unwrap().mode
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn alert(text: &str) {
        message(text, MB_ICONERROR);
    }

    fn message(text: &str, icon: u32) {
        // SAFETY: NUL-terminated strings; blocks until dismissed.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide(text).as_ptr(),
                wide("PhitPup").as_ptr(),
                MB_OK | icon,
            )
        };
    }

    pub fn run() -> Result<(), String> {
        if *crate::DEBUG {
            // Started from a terminal without `cargo run`: borrow its console.
            // SAFETY: plain call; fails harmlessly if there is none.
            unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        }
        // One copy per sign-in; two would both catch every key. The handle
        // stays open for the life of the process.
        // SAFETY: plain named-mutex creation.
        unsafe {
            CreateMutexW(
                std::ptr::null(),
                0,
                wide(r"Local\PhitPup.SingleInstance").as_ptr(),
            );
            if GetLastError() == ERROR_ALREADY_EXISTS {
                // Started again: show the running copy's settings window.
                if !tray::open_settings_of_running_copy() {
                    message(
                        crate::i18n::t(
                            "PhitPup is already running. Look for its icon in the notification area (bottom right).",
                        ),
                        MB_ICONINFORMATION,
                    );
                }
                return Ok(());
            }
        }
        // SAFETY: plain process setting; the bubble then sizes itself per monitor.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // The first run, or the one Setup starts when it finishes (when an
        // update restarts PhitPup quietly, it does not pass this): open the
        // window on how PhitPup is used, so it does not just vanish into
        // the notification area.
        let welcome = !settings::path().exists() || std::env::args().any(|a| a == "--welcome");
        let (config, problems) = settings::load();
        let (english, thai) = layout::find_pair()?;
        let detector = Detector::new(&english.layout, &thai.layout);
        // The word lists for slips take a moment to set up; do it now rather
        // than on the first word typed.
        let (en, th) = (english.layout.clone(), thai.layout.clone());
        std::thread::spawn(move || {
            phitpup_core::near::Near::shared(Lang::English, &en);
            phitpup_core::near::Near::shared(Lang::Thai, &th);
        });
        if !Model::embedded().is_trained() {
            eprintln!("warning: built without a trained model; only the hotkey works");
        }

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || worker(tx));
        let worker = rx.recv().map_err(|_| "worker thread failed to start")?;

        println!("ผิดปุ๊บ PhitPup {}", env!("CARGO_PKG_VERSION"));
        println!("  {}  ⇄  {}", english.layout.name(), thai.layout.name());
        println!("  Shift+Backspace: fix the last word (again: one word further, then undo)");
        println!(
            "  Mode: {} (change it from the tray icon)",
            config.mode.as_str()
        );
        println!("  Settings: {}", settings::path().display());
        println!("  Quit from the tray icon.");
        debug!("debug output on (counts and reasons only, never the text you type)");

        let app = App {
            fixer: Mutex::new(Fixer::new()),
            detector,
            english: english.hkl,
            thai: thai.hkl,
            worker,
            paused: AtomicBool::new(false),
            config: Mutex::new(config),
            suggestion: Mutex::new(None),
            accepted: Mutex::new(None),
        };
        APP.set(app).map_err(|_| "already running")?;
        crate::switch_key::refresh();
        hook::install()?;
        context::watch_focus();
        // SAFETY: plain query.
        tray::start(unsafe { GetCurrentThreadId() }, welcome, problems);
        power::start();
        message_loop();
        debug!("quit from the tray");
        Ok(())
    }

    fn message_loop() {
        // SAFETY: standard message loop on this thread's queue.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn worker(tx: mpsc::Sender<u32>) {
        // SAFETY: PeekMessage creates this thread's queue before we hand out
        // its id; the message-only window owns the clipboard while we restore it.
        let owner: HWND = unsafe {
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let class: Vec<u16> = "STATIC".encode_utf16().chain([0]).collect();
            CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        bubble::create();
        crate::underline::create();
        crate::stamp::create();
        // SAFETY: plain query.
        let _ = tx.send(unsafe { GetCurrentThreadId() });

        // SAFETY: standard message loop on this thread's queue.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                match msg.message {
                    _ if !msg.hwnd.is_null() => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    WM_FIX => fix(owner, msg.wParam == 1),
                    WM_BUBBLE => bubble::schedule(),
                    WM_ACCEPT => accept(msg.wParam == 1),
                    WM_SAVE => settings::save(&APP.get().unwrap().config.lock().unwrap().clone()),
                    WM_PROBE => probe(),
                    _ => {}
                }
            }
        }
    }

    /// `tapped`: asked for by tapping Shift twice, not by the hotkey.
    fn fix(owner: HWND, tapped: bool) {
        let app = APP.get().unwrap();
        if layout::foreground_is_elevated() {
            debug!(
                "hotkey: the window in front runs as administrator; Windows blocks typing into it"
            );
        }
        let edit = app.fixer.lock().unwrap().hotkey(&app.detector);
        hook::learn(app); // an undo right after a fix
        match edit {
            Some(e) => {
                debug!(
                    "hotkey: erase {} chars, type {} chars, switch to {:?}",
                    e.delete,
                    e.insert.chars().count(),
                    e.switch_to
                );
                inject::replace(e.delete, &e.insert);
                switch_to(e.switch_to);
                settings::count_fix();
            }
            None => {
                debug!("hotkey: nothing typed since the caret moved; trying the selection");
                // Nothing to fix: Shift+Backspace behaves like Backspace.
                let backspace = app.config.lock().unwrap().hotkey.vk == VK_BACK && !tapped;
                if !convert_selection(owner) && !fix_at_caret() && backspace {
                    debug!("hotkey: no selection either; sent a plain Backspace");
                    inject::backspace();
                }
            }
        }
    }

    /// Typing started where the caret was put by a click or an arrow key.
    /// Asks the app what comes right before it (a plain edit box by window
    /// message, others through UI Automation): a letter of the same script
    /// means a piece is being typed into a word that was already there,
    /// which is not judged as a word. Apps that cannot say are treated as
    /// before.
    fn probe() {
        let app = APP.get().unwrap();
        let plain = edit::Caret::focused().is_some();
        if !plain && bubble::automation(|a| a.reads_text()) != Some(true) {
            return;
        }
        // The key that woke us reaches the app after the hook returns, so
        // the app may need a moment before its text ends with what we saw.
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(25));
            let (epoch, typed) = {
                let f = app.fixer.lock().unwrap();
                (f.epoch(), f.text())
            };
            if typed.is_empty() || typed.chars().count() > 30 {
                return;
            }
            let before = if plain {
                edit::Caret::focused().and_then(|c| c.char_before(&typed))
            } else {
                bubble::automation(|a| a.char_before(&typed)).flatten()
            };
            let Some(before) = before else {
                continue;
            };
            let mut f = app.fixer.lock().unwrap();
            if f.epoch() != epoch || !f.text().starts_with(&typed) {
                return;
            }
            let piece = f.text_before(before);
            drop(f);
            if piece {
                debug!("typing continues a word that was already there: not judged");
                hook::recheck(app);
            }
            return;
        }
    }

    /// The hotkey with nothing typed and nothing selected: if the caret
    /// was put in or right after a word typed in the wrong layout, fixes
    /// that word. Only a word the detector is sure about, so Shift+Backspace
    /// stays a plain Backspace everywhere else. Needs an app that says what
    /// text is around its caret: a plain edit box, or UI Automation.
    fn fix_at_caret() -> bool {
        let app = APP.get().unwrap();
        // SAFETY: plain query.
        let fg = unsafe { GetForegroundWindow() };
        if context::gate(app, fg) != context::Gate::On {
            return false;
        }
        let plain = edit::Caret::focused().and_then(|c| c.word());
        let found = match &plain {
            Some(_) => None,
            None => bubble::automation(|a| a.word_at_caret()).flatten(),
        };
        let Some(text) = (plain.as_ref().map(|w| &w.text)).or(found.as_ref().map(|w| &w.text))
        else {
            return false;
        };
        if app.config.lock().unwrap().leaves_alone(text) {
            return false;
        }
        let Some(v) = app.detector.judge(text).filter(|v| v.flip) else {
            debug!("hotkey: the word at the caret looks right as it is");
            return false;
        };
        let selected = match (&plain, &found) {
            (Some(w), _) => w.select(),
            (None, Some(w)) => w.select(),
            (None, None) => false,
        };
        if !selected {
            return false;
        }
        debug!(
            "hotkey: fixing the word at the caret ({} chars)",
            v.converted.chars().count()
        );
        inject::replace(0, &v.converted);
        switch_to(match v.direction {
            Direction::ToThai => Lang::Thai,
            Direction::ToEnglish => Lang::English,
        });
        settings::count_fix();
        true
    }

    /// Types the fix taken; `on_its_own` when nobody pressed a key for it.
    fn accept(on_its_own: bool) {
        bubble::hide();
        let app = APP.get().unwrap();
        if let Some(e) = app.accepted.lock().unwrap().take() {
            debug!(
                "accepted: erase {} chars, type {} chars, switch to {:?}",
                e.delete,
                e.insert.chars().count(),
                e.switch_to
            );
            inject::replace(e.delete, &e.insert);
            switch_to(e.switch_to);
            settings::count_fix();
            if on_its_own {
                crate::stamp::fixed(e.switch_to);
            }
        }
    }

    fn switch_to(lang: Lang) {
        let app = APP.get().unwrap();
        let hkl = match lang {
            Lang::Thai => app.thai,
            Lang::English => app.english,
        };
        if layout::lang_of(layout::foreground()) != Some(lang) {
            crate::stamp::own_switch();
            layout::activate(hkl);
        }
    }

    /// Copies the selection, converts it and types the result over it.
    /// Returns false if nothing was selected.
    fn convert_selection(owner: HWND) -> bool {
        let app = APP.get().unwrap();
        let saved = clipboard::snapshot(owner);
        let before = clipboard::sequence();
        inject::release_shift();
        inject::copy();
        if !wait(Duration::from_millis(250), || {
            clipboard::sequence() != before
        }) {
            return false;
        }
        let text = clipboard::text(owner);
        clipboard::restore(owner, &saved);

        let spelling = app.config.lock().unwrap().spelling;
        let Some((direction, converted)) = text
            .as_deref()
            .and_then(|t| app.detector.selection_fix(t, spelling))
        else {
            debug!("selection: copied, but nothing in it to convert");
            return true;
        };
        debug!(
            "selection: typing {} chars over it",
            converted.chars().count()
        );
        inject::replace(0, &converted);
        settings::count_fix();
        // Only respelled: the text kept its language, so does the keyboard.
        if let Some(direction) = direction {
            switch_to(match direction {
                Direction::ToThai => Lang::Thai,
                Direction::ToEnglish => Lang::English,
            });
        }
        true
    }

    /// Polls `done` while still answering messages sent to this thread
    /// (clipboard notifications must not block other apps).
    fn wait(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if done() {
                return true;
            }
            // SAFETY: PM_NOREMOVE only runs pending sent messages.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        done()
    }
}
