//! Screen helpers for a take: the log, the flash, the pointer and PhitPup's windows.

use crate::e2e::io::{pause, send};
use crate::e2e::win::{find, wide};

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, EnumChildWindows, GetClassNameW,
    GetCursorPos, GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST,
    IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SetCursorPos, SetWindowPos, ShowWindow, TranslateMessage, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// STATIC style: the window is filled with the frame colour, black.
const SS_BLACKRECT: u32 = 0x0004;

/// PhitPup's windows the log follows, so the edit knows when each showed.
pub(super) const WATCHED: [&str; 5] = [
    "PhitPupBubble",
    "PhitPupUnderline",
    "PhitPupStamp",
    "PhitPupMenu",
    "PhitPupSettings",
];

/// The take's log: one JSON object per line, `t` in seconds from the start.
#[derive(Clone)]
pub(super) struct Log {
    pub(super) start: Instant,
    pub(super) file: Arc<Mutex<std::fs::File>>,
}

impl Log {
    pub(super) fn event(&self, ev: &str, fields: &[(&str, String)]) {
        let t = self.start.elapsed().as_secs_f64();
        let mut line = format!("{{\"t\":{t:.4},\"ev\":{}", json(ev));
        for (k, v) in fields {
            line.push_str(&format!(",{}:{v}", json(k)));
        }
        line.push_str("}\n");
        if let Ok(mut f) = self.file.lock() {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

pub(super) fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(super) fn visible(class: &str) -> bool {
    let hwnd = find(class);
    // SAFETY: plain query.
    !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) } != 0
}

/// How many times PhitPup's stamp has shown. In auto mode it can fix a
/// word partway through and hide again before the next step looks.
pub(super) static STAMPS: AtomicUsize = AtomicUsize::new(0);

/// Logs each of PhitPup's windows showing and hiding, with where it is.
pub(super) fn watch(log: Log, on: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut shown = [false; WATCHED.len()];
        while on.load(Ordering::Relaxed) {
            for (i, class) in WATCHED.iter().enumerate() {
                let now = visible(class);
                if now != shown[i] {
                    shown[i] = now;
                    if now && *class == "PhitPupStamp" {
                        STAMPS.fetch_add(1, Ordering::Relaxed);
                    }
                    let mut r = RECT {
                        left: 0,
                        top: 0,
                        right: 0,
                        bottom: 0,
                    };
                    // SAFETY: plain query on a window that may have gone (then r stays 0).
                    unsafe { GetWindowRect(find(class), &mut r) };
                    log.event(
                        if now { "shown" } else { "hidden" },
                        &[
                            ("window", json(class)),
                            (
                                "rect",
                                format!("[{},{},{},{}]", r.left, r.top, r.right, r.bottom),
                            ),
                        ],
                    );
                }
            }
            pause(5);
        }
    })
}

/// A black flash over the whole screen for 300 ms, never taking the focus:
/// it marks the log's clock in the video. Black, as the stage itself is pale.
pub(super) fn clap(log: &Log, what: &str) {
    // SAFETY: a STATIC window of our own, shown without activation, its
    // messages pumped here, and destroyed.
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wide("STATIC").as_ptr(),
            wide("").as_ptr(),
            WS_POPUP | SS_BLACKRECT,
            0,
            0,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            log.event(what, &[("ok", "false".into())]);
            return;
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, w, h, SWP_NOACTIVATE);
        log.event(what, &[("on", "true".into())]);
        let until = Instant::now() + Duration::from_millis(300);
        let mut msg: MSG = std::mem::zeroed();
        while Instant::now() < until {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            pause(5);
        }
        DestroyWindow(hwnd);
        log.event(what, &[("on", "false".into())]);
    }
}

/// Moves the pointer to (x, y) over about half a second, as a hand would.
pub(super) fn glide(log: &Log, x: i32, y: i32) {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: plain cursor calls.
    unsafe { GetCursorPos(&mut p) };
    let steps = 30;
    for i in 1..=steps {
        let f = f64::from(i) / f64::from(steps);
        let e = f * f * (3.0 - 2.0 * f); // ease in and out
        let nx = p.x + ((x - p.x) as f64 * e) as i32;
        let ny = p.y + ((y - p.y) as f64 * e) as i32;
        // SAFETY: plain cursor call.
        unsafe { SetCursorPos(nx, ny) };
        pause(16);
    }
    log.event("pointer", &[("x", x.to_string()), ("y", y.to_string())]);
}

/// A click of the left button, or the right one (the tray icon's menu).
pub(super) fn click(log: &Log, right: bool) {
    let button = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let (down, up) = if right {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    log.event("click", &[("right", right.to_string())]);
    send(&[button(down)]);
    pause(90);
    send(&[button(up)]);
}

/// The rects of `menu`'s rows, top to bottom.
pub(super) fn child_rows(menu: HWND) -> Vec<RECT> {
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> i32 {
        // SAFETY: lparam is the Vec passed below, alive for the call.
        let rows = unsafe { &mut *(lparam as *mut Vec<RECT>) };
        let mut buf = [0u16; 64];
        // SAFETY: the buffer's length is passed.
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if String::from_utf16_lossy(&buf[..n.max(0) as usize]) == "PhitPupMenuRow" {
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            // SAFETY: plain query.
            unsafe { GetWindowRect(hwnd, &mut r) };
            rows.push(r);
        }
        1
    }
    let mut rows: Vec<RECT> = Vec::new();
    if !menu.is_null() {
        // SAFETY: the callback only touches `rows` while this call runs.
        unsafe { EnumChildWindows(menu, Some(each), &mut rows as *mut _ as LPARAM) };
    }
    rows.sort_by_key(|r| r.top);
    rows
}

/// A small fixed-seed generator, so a scene types at the same pace each take.
pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(seed: &str) -> Self {
        Self(seed.bytes().fold(0x9E37_79B9_7F4A_7C15, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3)
        }))
    }

    pub(super) fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// Ends the program that owns `window` (the scene's Notepad or Edge), so no
/// window is left for the next take and nothing asks to save.
pub(super) fn end_owner(log: &Log, window: HWND) {
    if window.is_null() {
        return;
    }
    let mut pid = 0;
    // SAFETY: plain calls on a window handle and a process handle closed afterwards.
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if process.is_null() {
            return;
        }
        let ok = TerminateProcess(process, 0) != 0;
        CloseHandle(process);
        log.event("window_closed", &[("ok", ok.to_string())]);
    }
}
