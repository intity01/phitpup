//! The bubble window's messages: timers, the pointer over the keep button, and clicks.

use super::*;

/// The pointer is over the keep button of the bubble now showing.
fn on_keep(hwnd: HWND) -> bool {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: plain queries into a local.
    unsafe {
        GetCursorPos(&mut p);
        ScreenToClient(hwnd, &mut p);
    }
    BUBBLE.with_borrow(|b| {
        b.as_ref().is_some_and(|b| {
            b.visible
                && b.image.as_ref().is_some_and(|i| {
                    let k = i.keep;
                    p.x >= k.left && p.x < k.right && p.y >= k.top && p.y < k.bottom
                })
        })
    })
}

pub(super) unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam == SETTLE => {
            // SAFETY: our own window.
            unsafe { KillTimer(hwnd, SETTLE) };
            settle();
            0
        }
        WM_TIMER if wparam == FRAME => {
            let done = BUBBLE.with_borrow_mut(|b| b.as_mut().is_none_or(frame));
            if done {
                // SAFETY: our own window.
                unsafe { KillTimer(hwnd, FRAME) };
            }
            0
        }
        // Clicks never take focus from the app being typed in.
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => {
            let cursor = if on_keep(hwnd) { IDC_HAND } else { IDC_ARROW };
            // SAFETY: a system cursor.
            unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), cursor)) };
            1
        }
        WM_LBUTTONUP if on_keep(hwnd) => {
            hook::keep_as_typed();
            0
        }
        // SAFETY: default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
