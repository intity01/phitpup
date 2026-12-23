//! `cargo xtask e2e`: PhitPup against a real app, with real key presses.
//!
//! `cargo xtask e2e` uses Notepad; `cargo xtask e2e edge` a page with a text
//! box in a new Microsoft Edge window; `cargo xtask e2e window "<title>"` a
//! window that is already open (LINE, WordCraft...), typing where its focus
//! is. Add `--quiet` for an app where PhitPup shows no bubble (code editors
//! such as VS Code): then only Shift+Backspace and English are checked.
//! `cargo xtask e2e nofield` types on an Edge page with no text box, as in a
//! game: no bubble may show, and Tab must reach the page. `--exe <path>`
//! tests that phitpup.exe instead of building one. `cargo xtask e2e resume`
//! checks that PhitPup hooks the keyboard again after Windows removed its
//! hook or the PC woke up (see `e2e/resume.rs`); it builds a test build.
//! `cargo xtask e2e keys` checks that Tab and Shift+Backspace stay PhitPup's
//! in a page with a list of suggestions and against a rival keyboard hook
//! (see `e2e/keys.rs`).
//!
//! Builds the app, asks a running PhitPup to quit (and starts it again at the
//! end), and starts the new build with its settings in `target-e2e/home`, so
//! yours are left alone. Then it types into Notepad with `SendInput`, which
//! goes through PhitPup's keyboard hook like a person typing, presses Tab,
//! Esc or Shift+Backspace, and reads the text back by copying it. A failed
//! check saves a screenshot to `target-e2e/`.
//!
//! The keyboard and mouse must be left alone while it runs (about a minute),
//! and the screen must not be locked. Your clipboard text is put back.

mod cases;
pub(crate) mod io;
mod keys;
mod resume;
mod run;
mod soak;
pub(crate) mod win;
pub use soak::run as soak;

use io::*;
use win::*;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DETACHED_PROCESS, OpenProcess, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, STARTUPINFOW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    LoadKeyboardLayoutW, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE, VK_F8, VK_F24, VK_LEFT, VK_RETURN, VK_SHIFT,
    VK_SPACE, VK_TAB, VkKeyScanExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SM_CXSCREEN, SM_CYSCREEN,
    SW_RESTORE, SetCursorPos, SetForegroundWindow, SetProcessDPIAware, ShowWindow, WM_CLOSE,
    WM_INPUTLANGCHANGEREQUEST,
};

/// `WM_APP + 12`, `WM_QUIT_REQUEST` in `crates/phitpup/src/tray.rs`.
const WM_QUIT_REQUEST: u32 = 0x800C;
const TRAY_CLASS: &str = "PhitPupTray";
const SETTINGS_CLASS: &str = "PhitPupSettings";
const CF_UNICODETEXT: u32 = 13;
/// The settings the test copy starts with.
const CONFIG: &str = "mode = \"suggest\"\nlearn = true\nlearn_auto = true\n";
const CONFIG_AUTO: &str = "mode = \"auto\"\nlearn = true\nswitch_midword = false\n";
const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
const PAGE_TITLE: &str = "PhitPup e2e";
/// A text box that has the focus when the page opens.
const PAGE: &str = "<!doctype html><meta charset=utf-8><title>PhitPup e2e</title>\
<textarea autofocus spellcheck=false style=\"width:90vw;height:60vh;font-size:20px\"></textarea>";
const NOFIELD_TITLE: &str = "PhitPup e2e nofield";
/// No text box: the page counts the Tabs that reach it in its title, and
/// keeps them from moving the focus.
const NOFIELD_PAGE: &str = "<!doctype html><meta charset=utf-8><title>PhitPup e2e nofield</title><body style=\"height:90vh\"><p>No text box here.</p><script>let n=0;addEventListener('keydown',e=>{if(e.key==='Tab'){e.preventDefault();n++;document.title='PhitPup e2e nofield tabs='+n}})</script>";
const BUBBLE_CLASS: &str = "PhitPupBubble";
/// สวัสดี typed on a US layout.
const SLIP: &str = "l;ylfu";
const HELLO: &str = "\u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35}";

/// Where the keys go.
enum Target {
    Notepad,
    Auto,
    Edge,
    /// An Edge page with no text box.
    NoField,
    /// The open window whose title contains this.
    Window(String),
    /// A page with a list of suggestions (`true`) or without; see `keys.rs`.
    Keys(bool),
    /// A password field with a list of saved passwords under it.
    Password,
    /// Notepad, with a test build that can remove its own keyboard hook.
    Resume,
}

pub fn run(root: &Path, args: &[String]) {
    let quiet = args.iter().any(|a| a == "--quiet");
    let mut given_exe = None;
    let mut browser = PathBuf::from(EDGE);
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quiet" => {}
            "--exe" => given_exe = it.next().map(PathBuf::from),
            "--browser" => browser = it.next().map_or(browser, PathBuf::from),
            other => rest.push(other),
        }
    }
    let args = rest;
    let target = match args.as_slice() {
        [] | ["notepad"] => Target::Notepad,
        ["auto"] => Target::Auto,
        ["edge"] => Target::Edge,
        ["nofield"] => Target::NoField,
        ["resume"] => Target::Resume,
        ["keys"] => Target::Keys(true),
        ["keys", "plain"] => Target::Keys(false),
        ["password"] => Target::Password,
        ["rival"] => keys::rival(),
        ["window", title] => Target::Window(title.to_string()),
        _ => fail_early(
            "usage: cargo xtask e2e [notepad | auto | edge | nofield | resume | keys [plain] | password | window \"<title>\"] [--quiet] [--exe <phitpup.exe>] [--browser <browser.exe>]",
        ),
    };
    // SAFETY: plain process setting, so screenshots are full size.
    unsafe { SetProcessDPIAware() };
    if !unlocked() {
        fail_early("the screen is locked; unlock it and run again");
    }
    let exe = match given_exe {
        Some(exe) if exe.is_file() => exe,
        Some(exe) => fail_early(&format!("no such file: {}", exe.display())),
        None => build(root, matches!(target, Target::Resume)),
    };
    let dir = root.join("target-e2e");
    let home = dir.join("home");
    let _ = std::fs::remove_dir_all(&home);
    let file = dir.join("e2e.txt");
    let cfg = match target {
        Target::Auto => CONFIG_AUTO,
        _ => CONFIG,
    };
    let ready = std::fs::create_dir_all(&home)
        .and_then(|()| std::fs::write(home.join("config.toml"), cfg))
        .and_then(|()| std::fs::write(&file, ""));
    if let Err(e) = ready {
        fail_early(&format!("could not set up target-e2e: {e}"));
    }

    println!("Leave the keyboard and mouse alone until this finishes.");
    let mut run = Run {
        restart: stop_running_copy(),
        clipboard: clipboard_text(),
        phitpup: None,
        target,
        browser,
        quiet,
        window: None,
        launched: None,
        typed: false,
        stopped: false,
        log: dir.join("phitpup.log"),
        exe,
        dir,
        home,
    };
    // Release builds abort on a panic, so nothing here may panic: finish()
    // has to run to put your PhitPup back.
    let code = match run.start(&file) {
        Ok(()) => run.cases(),
        Err(why) => {
            println!("  could not start: {why}");
            1
        }
    };
    run.finish();
    std::process::exit(code);
}

fn fail_early(why: &str) -> ! {
    eprintln!("e2e: {why}");
    std::process::exit(2);
}

/// Builds the app and returns its exe. A test build is optimised like a
/// release but keeps debug assertions, which turn on the test-only switches
/// (`PHITPUP_E2E_*`); it goes to its own folder.
fn build(root: &Path, test_build: bool) -> PathBuf {
    let mut cargo = Command::new(env!("CARGO"));
    cargo.args([
        "build",
        "--release",
        "-p",
        "phitpup",
        "--message-format=json",
    ]);
    if test_build {
        cargo.args([
            "--config",
            "profile.release.debug-assertions=true",
            "--target-dir",
            "target-e2e/build",
        ]);
    }
    let out = cargo
        .current_dir(root)
        .stderr(Stdio::inherit())
        .output()
        .expect("run cargo build");
    if !out.status.success() {
        fail_early("the build failed");
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .filter(|l| l.contains("\"name\":\"phitpup\"") && l.contains("\"executable\":\""))
        .filter_map(|l| {
            let start = l.find("\"executable\":\"")? + 14;
            let end = start + l[start..].find('"')?;
            Some(PathBuf::from(l[start..end].replace("\\\\", "\\")))
        })
        .next_back()
        .unwrap_or_else(|| fail_early("cargo did not say where phitpup.exe is"))
}

/// One check: Ok, or what went wrong.
type Case = fn(&mut Run) -> Result<(), String>;

struct Run {
    /// The PhitPup that was running before, to start again at the end.
    restart: Option<PathBuf>,
    clipboard: Option<String>,
    phitpup: Option<Child>,
    target: Target,
    /// For the page of `keys`.
    browser: PathBuf,
    /// No bubble in this app; only the hotkey works.
    quiet: bool,
    /// The window the keys go to.
    window: Option<HWND>,
    /// Kept only so it is not a zombie; the app is closed by its tab.
    launched: Option<Child>,
    /// A case has typed; from then on the window must stay in front.
    typed: bool,
    /// Another window came to the front: the rest are skipped.
    stopped: bool,
    log: PathBuf,
    exe: PathBuf,
    dir: PathBuf,
    home: PathBuf,
}

#[cfg(test)]
mod tests {
    use super::focus_for_case;

    #[test]
    fn first_case_front_failure_stops_without_marking_typed() {
        let mut typed = false;
        let mut stopped = false;
        let res = focus_for_case(false, &mut typed, &mut stopped, || {
            Err("could not bring the window to the front".into())
        });
        assert!(res.is_err());
        assert!(!typed);
        assert!(stopped);
    }

    #[test]
    fn focus_loss_after_typing_stops_without_calling_bring_front() {
        let mut typed = true;
        let mut stopped = false;
        let mut called = false;
        let res = focus_for_case(false, &mut typed, &mut stopped, || {
            called = true;
            Ok(())
        });
        assert!(res.is_err());
        assert!(!called);
        assert!(stopped);
    }

    #[test]
    fn focus_success_marks_typed_and_keeps_running() {
        let mut typed = false;
        let mut stopped = false;
        let res = focus_for_case(true, &mut typed, &mut stopped, || Ok(()));
        assert!(res.is_ok());
        assert!(typed);
        assert!(!stopped);
    }
}
