//! Where the caret is: Win32 first, then UI Automation, and whether the box is for typing.

use super::*;

/// Bottom-left of the caret and its height, if the focus is in a box the
/// person can type in. Apps that draw their own caret (browsers, Electron)
/// are asked through UI Automation, which also says whether the box is
/// really for typing (a web page itself has a caret but is read-only).
/// Worker thread.
pub(super) fn typing_caret() -> Option<(POINT, i32)> {
    if crate::layout::focus_is_password() {
        return None;
    }
    if let Some(found) = win32_caret() {
        return Some(found);
    }
    let ask = || AUTOMATION.with(|a| a.as_ref().and_then(uia::Automation::focus));
    let mut focus = ask();
    // A browser opens a list under the box while someone types and says the
    // focus is in the list. The box is found by the word in it, which gets
    // there a moment after the key: until then only the list is seen.
    for _ in 0..8 {
        if !focus.as_ref().is_some_and(uia::Focus::in_a_list) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        current()?; // the word is no longer offered
        focus = ask();
    }
    let Some(focus) = focus else {
        debug!("bubble: not shown; nothing has the keyboard focus");
        return None;
    };
    if !focus.typeable() {
        debug!(
            "bubble: not shown; the focus is not a box for typing (control type {}, read-only {:?}, text {})",
            focus.control_type, focus.read_only, focus.has_text
        );
        return None;
    }
    let found = uia_caret();
    if found.is_none() {
        debug!("bubble: not shown; the app does not say where its caret is");
    }
    found
}

/// Bottom-left of the caret and its height, if the app says where it is.
/// Worker thread (it may ask through UI Automation).
pub(crate) fn caret_found() -> Option<(POINT, i32)> {
    win32_caret().or_else(uia_caret)
}

/// The caret Windows draws for the foreground window, if it has one.
fn win32_caret() -> Option<(POINT, i32)> {
    // SAFETY: plain queries.
    unsafe {
        let fg = GetForegroundWindow();
        let tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(tid, &mut info) != 0 && !info.hwndCaret.is_null() {
            let r = info.rcCaret;
            let mut p = POINT {
                x: r.left,
                y: r.bottom,
            };
            ClientToScreen(info.hwndCaret, &mut p);
            return Some((p, r.bottom - r.top));
        }
    }
    None
}

/// The caret of the focused text field, by UI Automation.
fn uia_caret() -> Option<(POINT, i32)> {
    AUTOMATION
        .with(|a| a.as_ref().and_then(uia::Automation::caret))
        .map(|r| {
            (
                POINT {
                    x: r.left,
                    y: r.bottom,
                },
                r.bottom - r.top,
            )
        })
}
