//! The running app: one copy per user, the hook, the tray, the worker thread and its message loop.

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
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetMessageW, HWND_MESSAGE,
    MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MSG, MessageBoxW, PM_NOREMOVE, PeekMessageW,
    TranslateMessage, WM_APP,
};

use crate::wide::wide;
use crate::{bubble, clipboard, context, edit, hook, inject, layout, power, settings, tray};

mod fix;

pub(crate) use fix::switch_to;
use fix::*;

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
    // The manifest has done it already; this logs it, or does it for a
    // build without one, before any window (even the "already running"
    // note). Each surface then sizes itself per monitor.
    crate::dpi::make_aware();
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
                WM_SAVE => {
                    // Copied first: the hook takes this lock on every key
                    // and must not wait for the disk.
                    let config = APP.get().unwrap().config.lock().unwrap().clone();
                    settings::save(&config);
                }
                WM_PROBE => probe(),
                _ => {}
            }
        }
    }
}
