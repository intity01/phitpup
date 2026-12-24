//! Where PhitPup should stay out of the way.
//!
//! [`gate`] answers, for every key, whether PhitPup may act in the window in
//! front:
//! - **Off** (keys pass untouched and nothing is remembered): paused, password
//!   fields, password managers, remote desktop, full-screen windows, and
//!   `off_apps` from the settings.
//! - **Quiet** (Shift+Backspace works, no bubble): terminals and code
//!   editors, and `quiet_apps`; but not the ones in `bubble_apps`.
//!
//! Password fields drawn by the app itself (browsers, Electron) are found
//! with UI Automation on a thread of their own, woken by focus changes, so
//! the keyboard hook never waits on another program.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, EnumWindows, GUITHREADINFO,
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, IsZoomed, MSG, PM_NOREMOVE, PM_REMOVE, PeekMessageW,
    PostThreadMessageW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP,
};

use crate::{App, layout, uia};

/// Fully off: they handle secrets, or the keys go to another computer.
const OFF_APPS: &[&str] = &[
    // Password managers
    "keepass.exe",
    "keepassxc.exe",
    "1password.exe",
    "bitwarden.exe",
    "nordpass.exe",
    "enpass.exe",
    "dashlane.exe",
    "roboform.exe",
    "proton pass.exe",
    // Windows sign-in and credential prompts
    "credentialuibroker.exe",
    "logonui.exe",
    "consent.exe",
    // Remote desktop and virtual machines
    "mstsc.exe",
    "msrdc.exe",
    "vmconnect.exe",
    "anydesk.exe",
    "teamviewer.exe",
    "rustdesk.exe",
    "parsecd.exe",
    "vncviewer.exe",
    "vmware.exe",
    "virtualboxvm.exe",
];

/// Bubble off: typing here is mostly commands and code.
const QUIET_APPS: &[&str] = &[
    "windowsterminal.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "conhost.exe",
    "openconsole.exe",
    "wezterm-gui.exe",
    "alacritty.exe",
    "mintty.exe",
    "code.exe",
    "code - insiders.exe",
    "cursor.exe",
    "windsurf.exe",
    "antigravity.exe",
    "zed.exe",
    "devenv.exe",
    "sublime_text.exe",
    "idea64.exe",
    "pycharm64.exe",
    "webstorm64.exe",
    "rider64.exe",
    "clion64.exe",
    "goland64.exe",
    "rustrover64.exe",
    "phpstorm64.exe",
    "datagrip64.exe",
    "studio64.exe",
];

const QUIET_CLASSES: &[&str] = &["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"];
/// The desktop and taskbar cover the screen but are not full-screen apps.
const SHELL_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    On,
    Quiet(&'static str),
    Off(&'static str),
}

/// The verdict for the foreground window's program, worked out once per
/// window switch.
struct Window {
    hwnd: isize,
    verdict: Gate,
    shell: bool,
}

static WINDOW: Mutex<Window> = Mutex::new(Window {
    hwnd: 0,
    verdict: Gate::On,
    shell: false,
});
/// What the thread that follows the focus last said, as [`said`] packs it:
/// one value, so that a key never sees the answer for one window together
/// with the name of another. PhitPup is on only where this says that the
/// window in front has no password field under the caret.
static FOCUS: AtomicU64 = AtomicU64::new(ASKING);
/// [`FOCUS`] until the thread has spoken, and while it asks.
const ASKING: u64 = 1;
/// [`FOCUS`] when no answer came: the next key has it asked again.
const UNSURE: u64 = 1 << 41;
/// [`FOCUS`] when UI Automation is not there, so nobody will ever answer.
const NOBODY: u64 = 1 << 40;

/// The answer for the window `fg`. Window handles fit in 32 bits.
fn said(fg: isize, password: bool) -> u64 {
    u64::from(fg as u32) << 1 | u64::from(password)
}
/// UI Automation says the focused element is a box for typing in. Until it
/// has said anything, assume so, as before it was asked.
static FIELD: AtomicBool = AtomicBool::new(true);

/// Whether keys going to `fg` are typed into a box for typing in: Windows
/// draws a caret there, or UI Automation said so when the focus last moved.
/// Never waits on another program, so the keyboard hook may ask.
pub fn typing_field(fg: HWND) -> bool {
    FIELD.load(Ordering::Relaxed) || has_caret(fg)
}

fn has_caret(fg: HWND) -> bool {
    // SAFETY: plain queries into a zeroed struct.
    unsafe {
        let tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        GetGUIThreadInfo(tid, &mut info) != 0 && !info.hwndCaret.is_null()
    }
}

/// Forget the cached verdict (settings changed).
pub fn forget() {
    WINDOW.lock().unwrap().hwnd = 0;
}

/// May PhitPup act on keys going to `fg` right now?
pub fn gate(app: &App, fg: HWND) -> Gate {
    if app.paused.load(Ordering::Relaxed) {
        return Gate::Off("paused");
    }
    let (verdict, shell) = {
        let mut w = WINDOW.lock().unwrap();
        if w.hwnd != fg as isize {
            let class = class_of(fg);
            *w = Window {
                hwnd: fg as isize,
                verdict: if pid_of(fg) == std::process::id() {
                    Gate::Off("PhitPup's own window")
                } else {
                    judge(app, &exe_of(fg), &class)
                },
                shell: SHELL_CLASSES.contains(&class.as_str()),
            };
        }
        (w.verdict, w.shell)
    };
    if let Gate::Off(_) = verdict {
        return verdict;
    }
    if layout::focus_is_password() {
        return Gate::Off("password field");
    }
    match FOCUS.load(Ordering::Relaxed) {
        NOBODY => {}
        plain if plain == said(fg as isize, false) => {}
        focus if focus == ASKING || focus == said(fg as isize, true) => {
            return Gate::Off("password field");
        }
        _ => {
            look_again();
            return Gate::Off("the window has not said yet whether this is a password field");
        }
    }
    if !shell && app.config.lock().unwrap().off_in_fullscreen && fullscreen(fg) {
        return Gate::Off("full-screen window");
    }
    verdict
}

fn judge(app: &App, exe: &str, class: &str) -> Gate {
    let config = app.config.lock().unwrap();
    // Names in the settings may leave out ".exe".
    let named = |a: &str| a == exe || exe.strip_suffix(".exe") == Some(a);
    if OFF_APPS.iter().any(|a| named(a)) || config.off_apps.iter().any(|a| named(a)) {
        Gate::Off("this program is on the off list")
    } else if config.quiet_apps.iter().any(|a| named(a))
        || (QUIET_CLASSES.contains(&class) || QUIET_APPS.iter().any(|a| named(a)))
            && !config.bubble_apps.iter().any(|a| named(a))
    {
        Gate::Quiet("terminal or code editor")
    } else {
        Gate::On
    }
}

/// The built-in terminals and code editors that have a window open now,
/// by exe name, sorted: the Programs page offers the bubble in them.
pub fn quiet_programs_open() -> Vec<String> {
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> i32 {
        // SAFETY: lparam is the Vec below, alive for the call.
        let found = unsafe { &mut *(lparam as *mut Vec<String>) };
        // SAFETY: plain query.
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            let exe = exe_of(hwnd);
            if QUIET_APPS.contains(&exe.as_str()) && !found.contains(&exe) {
                found.push(exe);
            }
        }
        1
    }
    let mut found: Vec<String> = Vec::new();
    // SAFETY: the callback only runs during the call.
    unsafe { EnumWindows(Some(each), &mut found as *mut Vec<String> as LPARAM) };
    found.sort();
    found
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: plain query.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

/// The lowercased file name of the program that owns `hwnd`.
pub fn exe_of(hwnd: HWND) -> String {
    exe_of_process(pid_of(hwnd))
}

/// The lowercased file name of process `pid`'s program.
pub fn exe_of_process(pid: u32) -> String {
    // SAFETY: the process handle is checked and closed; the buffer is sized.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().unwrap_or_default().to_lowercase()
    }
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: plain query into a sized buffer.
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Whether `hwnd` covers its whole monitor as a full-screen window does. A
/// maximised window also covers a monitor that has no taskbar on it (a
/// second screen, or a taskbar that hides itself), and is not full screen.
fn fullscreen(hwnd: HWND) -> bool {
    // SAFETY: plain queries into zeroed structs.
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if IsZoomed(hwnd) != 0 || GetWindowRect(hwnd, &mut r) == 0 {
            return false;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

thread_local! {
    static AUTOMATION: Option<uia::Automation> = uia::Automation::new();
}

/// The thread of [`watch_focus`], and what [`look_again`] posts to it.
static WATCHER: AtomicU32 = AtomicU32::new(0);
const WM_LOOK: u32 = WM_APP + 1;
/// [`WM_LOOK`] is on its way.
static LOOKING_AGAIN: AtomicBool = AtomicBool::new(false);
/// The focus moved, or was asked about, since the last question began.
static MOVED: AtomicBool = AtomicBool::new(false);

/// Has the focus asked about, without waiting. Also from a key, when there
/// is no answer for the window in front: Windows does not always tell of the
/// last change when windows come to the front one after another, and PhitPup
/// would stay off.
fn look_again() {
    let thread = WATCHER.load(Ordering::Relaxed);
    if thread != 0 && !LOOKING_AGAIN.swap(true, Ordering::Relaxed) {
        // SAFETY: posting to a thread of our own that lives as long as we do.
        unsafe { PostThreadMessageW(thread, WM_LOOK, 0, 0) };
    }
}

/// Starts the thread that follows keyboard focus for password fields.
pub fn watch_focus() {
    std::thread::spawn(|| {
        if AUTOMATION.with(|a| a.is_none()) {
            FOCUS.store(NOBODY, Ordering::Relaxed);
            debug!("UI Automation is unavailable; only standard password boxes are detected");
            return;
        }
        // SAFETY: out-of-context hooks call back on this thread's message
        // loop, which runs for the life of the process.
        unsafe {
            for event in [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_FOCUS] {
                SetWinEventHook(
                    event,
                    event,
                    std::ptr::null_mut(),
                    Some(focus_changed),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
            }
            let mut msg: MSG = std::mem::zeroed();
            // Makes the queue that `look_again` posts to.
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            WATCHER.store(GetCurrentThreadId(), Ordering::Relaxed);
            // The window that is in front already.
            look();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                take(&msg);
                if MOVED.load(Ordering::Relaxed) {
                    look();
                }
            }
        }
    });
}

/// Whether a window of this class is a browser's, or of an app built on one.
fn is_browser(class: &str) -> bool {
    class.starts_with("Chrome_WidgetWin") || class == "MozillaWindowClass"
}

/// Windows calls this while the thread waits for a message, without handing
/// one over, so one is posted.
unsafe extern "system" fn focus_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    FOCUS.store(ASKING, Ordering::Relaxed);
    MOVED.store(true, Ordering::Relaxed);
    look_again();
}

fn take(msg: &MSG) {
    if msg.hwnd.is_null() && msg.message == WM_LOOK {
        LOOKING_AGAIN.store(false, Ordering::Relaxed);
        MOVED.store(true, Ordering::Relaxed);
    } else {
        // SAFETY: a message this thread was given.
        unsafe { DispatchMessageW(msg) };
    }
}

/// Whether the focus has moved since the question began, as far as Windows
/// has told.
fn moved() -> bool {
    // SAFETY: takes this thread's own messages; the hooks call back in it.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            take(&msg);
        }
    }
    MOVED.load(Ordering::Relaxed)
}

/// A browser that was asked something: its process, when it was first asked,
/// and whether it has named a box since.
struct Browser {
    pid: u32,
    since: Instant,
    ready: bool,
}

impl Browser {
    fn is_ready(&self) -> bool {
        self.ready || self.since.elapsed() >= GET_READY
    }
}

/// How long a browser gets to say that a field has the focus. The first
/// question makes it get its answers ready; until then it says nothing of the
/// kind. Some never do, so each is waited for once.
const GET_READY: Duration = Duration::from_secs(3);
/// How long any window gets when it does not answer.
const ANSWER: Duration = Duration::from_millis(250);

/// How long after a window came to the front Windows may still say what had
/// the focus in the one before it.
const SETTLED: Duration = Duration::from_secs(1);

/// Asks where the focus is in `fg`, in front since `since`, waiting a little
/// if it cannot say yet. `None` if another window came to the front meanwhile.
fn ask(
    a: &uia::Automation,
    fg: HWND,
    since: Instant,
    browser: Option<&Browser>,
) -> Option<uia::Seen> {
    let start = Instant::now();
    let unready = browser.filter(|b| !b.is_ready());
    let until = unready.map_or(start + ANSWER, |b| {
        (b.since + GET_READY).max(start + ANSWER)
    });
    loop {
        let just = unready.is_some() || since.elapsed() < SETTLED;
        let seen = a.look(fg as isize, just);
        // SAFETY: plain query.
        if unsafe { GetForegroundWindow() } != fg {
            return None;
        }
        let done = if unready.is_some() {
            seen.names_a_box()
        } else {
            matches!(seen.place, uia::Place::Password | uia::Place::Plain)
        };
        if done || Instant::now() >= until {
            return Some(seen);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether `place` is a password field. `None` if that is not known.
fn verdict(place: uia::Place, browser: bool) -> Option<bool> {
    match place {
        uia::Place::Password => Some(true),
        uia::Place::Plain => Some(false),
        // Of other windows, only a browser's lists hold saved passwords, and
        // many, such as games, never say what has the focus.
        uia::Place::List | uia::Place::Nothing => (!browser).then_some(false),
        uia::Place::Unclear => None,
    }
}

/// Finds out where the focus is now. The answer is used only if nothing
/// moved while it was given, and then all of it at once; until then PhitPup
/// is off. Only on the thread of [`watch_focus`].
fn look() {
    thread_local! {
        static BROWSERS: RefCell<Vec<Browser>> = const { RefCell::new(Vec::new()) };
        // The window in front, and since when.
        static FRONT: Cell<(isize, Option<Instant>)> = const { Cell::new((0, None)) };
        static WAS: Cell<bool> = const { Cell::new(false) };
    }
    FOCUS.store(ASKING, Ordering::Relaxed);
    let answer = (0..20).find_map(|_| {
        MOVED.store(false, Ordering::Relaxed);
        uia::moving();
        // SAFETY: plain query.
        let fg = unsafe { GetForegroundWindow() };
        let since = match FRONT.get() {
            (window, Some(since)) if window == fg as isize => since,
            _ => Instant::now(),
        };
        FRONT.set((fg as isize, Some(since)));
        let pid = is_browser(&class_of(fg)).then(|| pid_of(fg));
        BROWSERS.with_borrow_mut(|all| {
            let i = pid.map(|pid| {
                all.iter().position(|b| b.pid == pid).unwrap_or_else(|| {
                    all.push(Browser {
                        pid,
                        since: Instant::now(),
                        ready: false,
                    });
                    all.len() - 1
                })
            });
            let seen = AUTOMATION
                .with(|a| {
                    a.as_ref()
                        .and_then(|a| ask(a, fg, since, i.map(|i| &all[i])))
                })
                .filter(|_| !moved())?;
            if let Some(i) = i {
                all[i].ready |= seen.names_a_box();
            }
            Some((fg, pid.is_some(), seen))
        })
    });
    let Some((fg, browser, seen)) = answer else {
        FOCUS.store(UNSURE, Ordering::Relaxed);
        return;
    };
    let now = verdict(seen.place, browser);
    let field = seen.typeable;
    if now.is_some() {
        uia::keep(seen, fg as isize);
    }
    if FIELD.swap(field, Ordering::Relaxed) != field {
        debug!(
            "focus {} a box for typing",
            if field { "moved into" } else { "left" }
        );
    }
    FOCUS.store(
        now.map_or(UNSURE, |now| said(fg as isize, now)),
        Ordering::Relaxed,
    );
    if now.is_some_and(|now| WAS.replace(now) != now) {
        debug!(
            "focus {} a password field",
            if now == Some(true) {
                "moved into"
            } else {
                "left"
            }
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_known_is_never_called_plain() {
        use uia::Place::*;
        for browser in [false, true] {
            assert_eq!(verdict(Password, browser), Some(true));
            assert_eq!(verdict(Plain, browser), Some(false));
            assert_eq!(verdict(Unclear, browser), None);
        }
        // A list of saved passwords is a browser's; a game that says nothing
        // is not a password field.
        assert_eq!((verdict(List, true), verdict(Nothing, true)), (None, None));
        assert_eq!(verdict(List, false), Some(false));
        assert_eq!(verdict(Nothing, false), Some(false));
    }

    #[test]
    fn an_answer_is_for_one_window_only() {
        let all = [said(2, false), said(2, true), said(4, false), said(4, true)];
        for (i, a) in all.iter().enumerate() {
            assert!(![ASKING, UNSURE, NOBODY].contains(a));
            assert!(all[i + 1..].iter().all(|b| b != a));
        }
        // The widest handle stays clear of the marks above it.
        assert!(said(-1, true) < NOBODY);
    }
}
