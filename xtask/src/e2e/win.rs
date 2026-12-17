//! Windows and processes: finding, starting, stopping and bringing them to the front.

use super::*;

// ------------------------------------------------------------ windows

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Starts `exe` with no handles of ours. `Command` passes on every
/// inheritable one, and a PhitPup that keeps running would hold the output
/// pipe of whoever ran us open, so `cargo xtask e2e | ...` never ends.
pub(crate) fn detached(exe: &Path, args: &str) -> bool {
    let mut line = wide(&format!("\"{}\" {args}", exe.display()));
    // SAFETY: a zeroed STARTUPINFOW with its size, a writable command line,
    // and the returned handles closed.
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0, // inherit nothing
            DETACHED_PROCESS,
            std::ptr::null(),
            std::ptr::null(),
            &si,
            &mut pi,
        );
        if ok != 0 {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
        ok != 0
    }
}

/// Whether PhitPup's bubble window is on screen.
pub(crate) fn bubble_visible() -> bool {
    let hwnd = find(BUBBLE_CLASS);
    // SAFETY: plain query.
    !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) } != 0
}

pub(crate) fn find(class: &str) -> HWND {
    // SAFETY: NUL-terminated class name.
    unsafe { FindWindowW(wide(class).as_ptr(), std::ptr::null()) }
}

pub(crate) fn window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: the buffer's length is passed.
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The visible top-level window titled exactly `part` (LINE's is just
/// "LINE"), or else the first whose title contains it.
pub(crate) fn window_titled(part: &str) -> HWND {
    struct Search<'a>(&'a str, bool, HWND);
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> i32 {
        // SAFETY: lparam is the Search below, alive for the call.
        let s = unsafe { &mut *(lparam as *mut Search) };
        let title = window_text(hwnd);
        let fits = if s.1 {
            title == s.0
        } else {
            title.contains(s.0)
        };
        // SAFETY: plain query.
        if unsafe { IsWindowVisible(hwnd) } != 0 && fits {
            s.2 = hwnd;
            return 0;
        }
        1
    }
    for exact in [true, false] {
        let mut s = Search(part, exact, std::ptr::null_mut());
        // SAFETY: the callback only runs during the call.
        unsafe { EnumWindows(Some(each), &mut s as *mut Search as LPARAM) };
        if !s.2.is_null() {
            return s.2;
        }
    }
    std::ptr::null_mut()
}

fn exe_of(hwnd: HWND) -> Option<PathBuf> {
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0;
    // SAFETY: plain queries on a handle closed afterwards.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

pub(crate) fn quit(tray: HWND) {
    if !tray.is_null() {
        // SAFETY: posting to PhitPup's tray window.
        unsafe { PostMessageW(tray, WM_QUIT_REQUEST, 0, 0) };
    }
}

/// Asks a running PhitPup to quit; its exe, to start again later.
pub(crate) fn stop_running_copy() -> Option<PathBuf> {
    let first = stop_tray();
    // A copy still starting (the one an earlier run put back, or Windows'
    // start-up task) has no tray window yet: wait for every copy to go, so
    // two PhitPups never see the same keys.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut later = None;
    while copies_running() > 0 {
        if Instant::now() > deadline {
            fail_early("another PhitPup keeps running; quit it from its tray icon and run again");
        }
        if !find(TRAY_CLASS).is_null() {
            later = later.or(stop_tray());
        }
        pause(250);
    }
    first.or(later)
}

/// How many phitpup.exe processes are running, ours included.
pub(crate) fn copies_running() -> usize {
    Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq phitpup.exe", "/NH"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| l.to_lowercase().starts_with("phitpup.exe"))
                .count()
        })
        .unwrap_or(0)
}

/// Asks the PhitPup whose tray window is open to quit; its exe.
fn stop_tray() -> Option<PathBuf> {
    let tray = find(TRAY_CLASS);
    let exe = exe_of(tray)?;
    println!("Stopping your PhitPup for the test ({}).", exe.display());
    quit(tray);
    if let Err(why) = wait_until("your PhitPup to quit", Duration::from_secs(5), || {
        find(TRAY_CLASS).is_null()
    }) {
        fail_early(&why);
    }
    pause(500);
    Some(exe)
}

pub(crate) fn unlocked() -> bool {
    // SAFETY: a desktop handle closed right away. DESKTOP_SWITCHDESKTOP.
    unsafe {
        let desk = OpenInputDesktop(0, 0, 0x0100);
        if desk.is_null() {
            return false;
        }
        CloseDesktop(desk);
        true
    }
}

/// Brings `hwnd` to the front. Windows lets a process do that only right
/// after a key press, so F24 is tapped first: unlike Alt, it does nothing
/// in the app (Alt would open Notepad's menu shortcuts and eat the next keys).
/// A minimized window is restored first: it can be the foreground window
/// while not shown, and then its text box does not get the keys.
pub(crate) fn front(hwnd: HWND) -> Result<(), String> {
    // SAFETY: plain window calls.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
            pause(500);
        }
        if GetForegroundWindow() == hwnd {
            return Ok(());
        }
        tap(VK_F24, &[]);
        SetForegroundWindow(hwnd);
        pause(300);
        if GetForegroundWindow() != hwnd {
            return Err("could not bring the window to the front".into());
        }
    }
    Ok(())
}

/// Switches `hwnd` to the US layout and waits until it has.
pub(crate) fn english(hwnd: HWND) -> Result<(), String> {
    // SAFETY: plain layout calls; 0x0409 is US English.
    unsafe {
        let us = LoadKeyboardLayoutW(wide("00000409").as_ptr(), 0);
        for _ in 0..20 {
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
            if GetKeyboardLayout(thread) as usize & 0xFFFF == 0x0409 {
                return Ok(());
            }
            PostMessageW(hwnd, WM_INPUTLANGCHANGEREQUEST, 0, us as LPARAM);
            pause(150);
        }
    }
    Err("the window did not switch to the US layout".into())
}
