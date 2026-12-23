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

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, EnumWindows, GUITHREADINFO,
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, IsZoomed, MSG, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS,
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
    browser: bool,
}

static WINDOW: Mutex<Window> = Mutex::new(Window {
    hwnd: 0,
    verdict: Gate::On,
    shell: false,
    browser: false,
});
/// UI Automation says the focused element is a password field.
static PASSWORD: AtomicBool = AtomicBool::new(false);
/// The window in front when that was last found out, and whether anyone finds
/// out at all. The keys can reach a window before the news that it came to
/// the front does.
static ANSWERED: AtomicIsize = AtomicIsize::new(0);
static FOLLOWING: AtomicBool = AtomicBool::new(false);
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
    let (verdict, shell, browser) = {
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
                browser: is_browser(&class),
            };
        }
        (w.verdict, w.shell, w.browser)
    };
    if let Gate::Off(_) = verdict {
        return verdict;
    }
    if PASSWORD.load(Ordering::Relaxed) || layout::focus_is_password() {
        return Gate::Off("password field");
    }
    if browser
        && FOLLOWING.load(Ordering::Relaxed)
        && ANSWERED.load(Ordering::Relaxed) != fg as isize
    {
        return Gate::Off("the browser has not said yet whether this is a password field");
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

/// Starts the thread that follows keyboard focus for password fields.
pub fn watch_focus() {
    std::thread::spawn(|| {
        if AUTOMATION.with(|a| a.is_none()) {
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
            FOLLOWING.store(true, Ordering::Relaxed);
            // The window that is in front already.
            look();
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        }
    });
}

/// Whether a window of this class is a browser's, or of an app built on one.
fn is_browser(class: &str) -> bool {
    class.starts_with("Chrome_WidgetWin") || class == "MozillaWindowClass"
}

/// Whether `browser`, in front, was not waited for before. Some never say
/// more, so each is waited for once.
fn first_time_in(browser: HWND) -> bool {
    static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    let pid = pid_of(browser);
    let mut seen = SEEN.lock().unwrap();
    let first = !seen.contains(&pid);
    if first {
        seen.push(pid);
    }
    first
}

unsafe extern "system" fn focus_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    look();
}

/// Asks where the focus is now. Only on the thread of [`watch_focus`].
fn look() {
    // Until we know, assume the new focus is a password field.
    let was = PASSWORD.swap(true, Ordering::Relaxed);
    // SAFETY: plain query.
    let fg = unsafe { GetForegroundWindow() };
    let browser = is_browser(&class_of(fg));
    let now = AUTOMATION.with(|a| {
        let Some(a) = a.as_ref() else { return false };
        let mut now = a.focus_moved_to_password();
        if browser && now != Some(true) && !uia::on_a_box() && first_time_in(fg) {
            // The first question makes a browser get its answers ready;
            // until then it does not say that a field has the focus. Up to
            // 3 seconds, once for each browser that is started.
            for _ in 0..60 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                now = a.focus_moved_to_password();
                if now == Some(true) || uia::on_a_box() {
                    break;
                }
            }
        }
        // A list in a browser whose box is not known: it may be one of
        // saved passwords.
        now.unwrap_or(browser)
    });
    PASSWORD.store(now, Ordering::Relaxed);
    ANSWERED.store(fg as isize, Ordering::Relaxed);
    let field = AUTOMATION.with(|a| {
        a.as_ref()
            .and_then(uia::Automation::focus)
            .is_some_and(|f| f.typeable())
    });
    if FIELD.swap(field, Ordering::Relaxed) != field {
        debug!(
            "focus {} a box for typing",
            if field { "moved into" } else { "left" }
        );
    }
    if was != now {
        debug!(
            "focus {} a password field",
            if now { "moved into" } else { "left" }
        );
    }
}
