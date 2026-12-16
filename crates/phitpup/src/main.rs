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
mod blend;
#[cfg(windows)]
mod bubble;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod context;
#[cfg(windows)]
mod crash;
#[cfg(windows)]
mod dpi;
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
mod wide;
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
mod app;
