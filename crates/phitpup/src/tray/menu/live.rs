//! A by-hand check of the menu in the real tray, beside a running PhitPup
//! and without its keyboard hook: a second icon whose right-click opens the
//! menu through [`super::pop`], as the real icon does. Run it with
//!
//! `cargo test --release -p phitpup -- --ignored --exact --nocapture tray::menu::live::tray_menu`
//!
//! Each choice is printed and the ticks and the chosen mode follow it.
//! Quit, or ten minutes, ends it.

use std::cell::Cell;

use phitpup_core::config::Mode;
use phitpup_core::icon::Tone;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, GetMessageW,
    MSG, PostQuitMessage, RegisterClassExW, SetTimer, TranslateMessage, WM_APP, WM_CONTEXTMENU,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_POPUP,
};

use crate::i18n::t;
use crate::tray::{CMD_AUTO, CMD_MANUAL, CMD_PAUSE, CMD_QUIT, CMD_STARTUP, CMD_SUGGEST};
use crate::wide::wide;

const WM_TRAY: u32 = WM_APP + 10;

thread_local!(static STATE: Cell<(Mode, bool, bool)> = const { Cell::new((Mode::Auto, false, true)) });

fn open(hwnd: HWND) {
    let (mut mode, mut paused, mut startup) = STATE.get();
    let label = t("Start with Windows");
    let menu = super::model(mode, "Tab", "Shift+Backspace", paused, (label, startup));
    let cmd = super::pop(hwnd, menu);
    eprintln!("menu: chose {cmd:?}");
    match cmd {
        Some(CMD_PAUSE) => paused = !paused,
        Some(CMD_SUGGEST) => mode = Mode::Suggest,
        Some(CMD_AUTO) => mode = Mode::Auto,
        Some(CMD_MANUAL) => mode = Mode::Manual,
        Some(CMD_STARTUP) => startup = !startup,
        // SAFETY: ends this thread's message loop.
        Some(CMD_QUIT) => unsafe { PostQuitMessage(0) },
        _ => {}
    }
    STATE.set((mode, paused, startup));
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY if matches!(lp as u32 & 0xFFFF, WM_RBUTTONUP | WM_CONTEXTMENU) => {
            open(hwnd);
            0
        }
        WM_TIMER => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: the default for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[test]
#[ignore = "puts an icon in the real tray and waits for clicks"]
fn tray_menu() {
    let class = wide("PhitPupMenuLive");
    // SAFETY: our own hidden window and icon, removed before returning.
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null(),
        );
        assert!(!hwnd.is_null());
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = super::draw_icon(Tone::Paused);
        for (d, s) in nid.szTip.iter_mut().zip(wide("PhitPup menu check")) {
            *d = s;
        }
        assert!(Shell_NotifyIconW(NIM_ADD, &nid) != 0);
        eprintln!("menu: right-click the grey PhitPup icon in the tray");
        SetTimer(hwnd, 1, 600_000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Shell_NotifyIconW(NIM_DELETE, &nid);
        DestroyIcon(nid.hIcon);
        DestroyWindow(hwnd);
    }
}
