//! Key presses, the clipboard, the log, screenshots and focus for a case.

use super::*;

// ------------------------------------------------------------ keys

pub(super) fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub(super) fn send(inputs: &[INPUT]) {
    // SAFETY: a slice of initialised INPUTs and its length.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
}

/// Presses `vk` with `mods` held.
pub(super) fn tap(vk: u16, mods: &[u16]) {
    let mut inputs: Vec<INPUT> = mods.iter().map(|&m| key(m, false)).collect();
    inputs.push(key(vk, false));
    inputs.push(key(vk, true));
    inputs.extend(mods.iter().rev().map(|&m| key(m, true)));
    send(&inputs);
    pause(30);
}

/// Types `text` key by key as on a US keyboard.
pub(super) fn type_text(text: &str) {
    // SAFETY: plain layout calls; 0x0409 is US English.
    let us = unsafe { LoadKeyboardLayoutW(wide("00000409").as_ptr(), 0) };
    for c in text.encode_utf16() {
        // SAFETY: plain query.
        let scan = unsafe { VkKeyScanExW(c, us) };
        if scan == -1 {
            eprintln!("e2e: {text:?} has a character the US layout cannot type");
            continue;
        }
        let vk = (scan & 0xFF) as u16;
        let mods: &[u16] = if scan & 0x100 != 0 { &[VK_SHIFT] } else { &[] };
        tap(vk, mods);
        pause(40);
    }
}

pub(super) fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

pub(super) fn wait_until(
    what: &str,
    limit: Duration,
    mut done: impl FnMut() -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + limit;
    while !done() {
        if Instant::now() > deadline {
            return Err(format!("timed out waiting for {what}"));
        }
        pause(100);
    }
    Ok(())
}

/// Clicks the middle of `hwnd`.
pub(super) fn click_middle(hwnd: HWND) {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: plain window and input calls.
    unsafe {
        GetWindowRect(hwnd, &mut r);
        SetCursorPos((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    }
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
    send(&[button(MOUSEEVENTF_LEFTDOWN), button(MOUSEEVENTF_LEFTUP)]);
}

pub(super) fn log_len(log: &Path) -> usize {
    std::fs::metadata(log).map_or(0, |m| m.len() as usize)
}

pub(super) fn log_since(log: &Path, from: usize) -> String {
    let bytes = std::fs::read(log).unwrap_or_default();
    String::from_utf8_lossy(bytes.get(from..).unwrap_or_default()).into_owned()
}

// ------------------------------------------------------------ clipboard

pub(super) fn clipboard_text() -> Option<String> {
    // SAFETY: the clipboard is opened and closed here; the data is read
    // while locked, up to its NUL.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let data = GetClipboardData(CF_UNICODETEXT);
        let text = if data.is_null() {
            None
        } else {
            let p = GlobalLock(data) as *const u16;
            if p.is_null() {
                None
            } else {
                let mut n = 0;
                while *p.add(n) != 0 {
                    n += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                GlobalUnlock(data);
                Some(s)
            }
        };
        CloseClipboard();
        text
    }
}

pub(super) fn set_clipboard_text(text: &str) {
    let w = wide(text);
    // SAFETY: the clipboard is opened and closed here; the memory is
    // filled while locked and then belongs to the clipboard.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return;
        }
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if !mem.is_null() {
            let p = GlobalLock(mem) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                GlobalUnlock(mem);
                SetClipboardData(CF_UNICODETEXT, mem);
            }
        }
        CloseClipboard();
    }
}

// ------------------------------------------------------------ screenshot

/// The whole primary screen as a 24-bit BMP.
pub(super) fn screenshot(path: &Path) {
    // SAFETY: GDI objects made and freed here; the buffer is sized for
    // 32-bit rows of the screen's width and height.
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let screen = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        BitBlt(mem, 0, 0, w, h, screen, 0, 0, SRCCOPY);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: h, // bottom-up, as BMP files are
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        GetDIBits(
            mem,
            bmp,
            0,
            h as u32,
            px.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);

        let size = 54 + px.len();
        let mut out = Vec::with_capacity(size);
        out.extend(b"BM");
        out.extend((size as u32).to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(54u32.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend(w.to_le_bytes());
        out.extend(h.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend([0u8; 24]);
        out.extend(px);
        let _ = std::fs::write(path, out);
    }
}

pub(super) fn focus_for_case(
    hwnd_is_front: bool,
    typed: &mut bool,
    stopped: &mut bool,
    bring_front: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if !hwnd_is_front && *typed {
        *stopped = true;
        return Err("another window came to the front; stopped so nothing is typed into it".into());
    }
    if let Err(e) = bring_front() {
        *stopped = true;
        return Err(e);
    }
    *typed = true;
    Ok(())
}
