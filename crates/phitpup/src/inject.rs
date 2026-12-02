//! Synthetic input via SendInput. Every event carries [`TAG`] so our own hook
//! can tell it apart from the user's typing.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY,
    VK_BACK, VK_CONTROL, VK_INSERT, VK_LSHIFT, VK_RETURN, VK_RSHIFT,
};

/// `dwExtraInfo` on events we inject ("PPUP").
pub const TAG: usize = 0x5050_5550;

fn key(vk: VIRTUAL_KEY, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: TAG,
            },
        },
    }
}

/// A key sent by virtual key. It also carries the scan code a real keyboard
/// sends with it: some programs (games, for one) read only the scan code, and
/// would otherwise ignore the key.
fn vk_key(vk: VIRTUAL_KEY, flags: u32) -> INPUT {
    // SAFETY: a plain lookup in the keyboard layout.
    let scan = unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC) } as u16;
    // Insert sits on the extended (grey) block of keys.
    let extended = if vk == VK_INSERT {
        KEYEVENTF_EXTENDEDKEY
    } else {
        0
    };
    key(vk, scan, flags | extended)
}

fn tap(out: &mut Vec<INPUT>, vk: VIRTUAL_KEY) {
    out.push(vk_key(vk, 0));
    out.push(vk_key(vk, KEYEVENTF_KEYUP));
}

/// Types `text`. Line breaks go out as Enter, since a Unicode CR or LF is
/// read differently from app to app.
fn unicode(out: &mut Vec<INPUT>, text: &str) {
    for c in text.chars() {
        match c {
            '\r' => {}
            '\n' => tap(out, VK_RETURN),
            c => {
                let mut units = [0u16; 2];
                for &unit in c.encode_utf16(&mut units).iter() {
                    out.push(key(0, unit, KEYEVENTF_UNICODE));
                    out.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                }
            }
        }
    }
}

fn send(inputs: &[INPUT]) {
    // SAFETY: a slice of fully initialised INPUT structs.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
}

/// Erases `delete` characters before the caret and types `insert`, in one
/// SendInput call so the user's own keys cannot land in between.
pub fn replace(delete: usize, insert: &str) {
    send(&replace_inputs(delete, insert));
}

fn replace_inputs(delete: usize, insert: &str) -> Vec<INPUT> {
    let mut inputs = Vec::with_capacity(2 * (delete + insert.len()));
    for _ in 0..delete {
        tap(&mut inputs, VK_BACK);
    }
    unicode(&mut inputs, insert);
    inputs
}

/// A plain Backspace, for when the hotkey had nothing to fix.
pub fn backspace() {
    replace(1, "");
}

/// Releases Shift if the user is still holding it, so the next shortcut we
/// send is not read as Ctrl+Shift+….
pub fn release_shift() {
    // SAFETY: plain key-state query.
    send(&release_inputs(
        |vk| unsafe { GetAsyncKeyState(vk.into()) } < 0,
    ));
}

/// Key-up events for each Shift key that `held` says is down.
fn release_inputs(held: impl Fn(VIRTUAL_KEY) -> bool) -> Vec<INPUT> {
    [VK_LSHIFT, VK_RSHIFT]
        .into_iter()
        .filter(|&vk| held(vk))
        .map(|vk| vk_key(vk, KEYEVENTF_KEYUP))
        .collect()
}

/// Ctrl+Insert: copy. Unlike Ctrl+C it never interrupts a terminal.
pub fn copy() {
    send(&copy_inputs());
}

fn copy_inputs() -> Vec<INPUT> {
    let mut inputs = vec![vk_key(VK_CONTROL, 0)];
    tap(&mut inputs, VK_INSERT);
    inputs.push(vk_key(VK_CONTROL, KEYEVENTF_KEYUP));
    inputs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (virtual key, scan code, flags, extra info) of an input.
    fn parts(i: &INPUT) -> (u16, u16, u32, usize) {
        // SAFETY: every input here is a keyboard input.
        let k = unsafe { i.Anonymous.ki };
        (k.wVk, k.wScan, k.dwFlags, k.dwExtraInfo)
    }

    #[test]
    fn erasing_sends_backspace_with_its_scan_code() {
        let inputs = replace_inputs(2, "");
        assert_eq!(inputs.len(), 4);
        for pair in inputs.chunks(2) {
            assert_eq!(parts(&pair[0]), (VK_BACK, 0x0E, 0, TAG));
            assert_eq!(parts(&pair[1]), (VK_BACK, 0x0E, KEYEVENTF_KEYUP, TAG));
        }
    }

    #[test]
    fn typed_text_is_still_unicode_and_enter_has_its_scan_code() {
        let inputs = replace_inputs(0, "ก\n");
        let unit = 'ก' as u16;
        assert_eq!(parts(&inputs[0]), (0, unit, KEYEVENTF_UNICODE, TAG));
        assert_eq!(
            parts(&inputs[1]),
            (0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, TAG)
        );
        assert_eq!(parts(&inputs[2]), (VK_RETURN, 0x1C, 0, TAG));
    }

    #[test]
    fn copy_is_ctrl_insert_with_scan_codes_and_insert_is_extended() {
        let inputs = copy_inputs();
        let list: Vec<_> = inputs.iter().map(parts).collect();
        assert_eq!(
            list,
            [
                (VK_CONTROL, 0x1D, 0, TAG),
                (VK_INSERT, 0x52, KEYEVENTF_EXTENDEDKEY, TAG),
                (
                    VK_INSERT,
                    0x52,
                    KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                    TAG
                ),
                (VK_CONTROL, 0x1D, KEYEVENTF_KEYUP, TAG),
            ]
        );
    }

    #[test]
    fn shift_releases_carry_their_scan_codes_and_only_for_held_keys() {
        let both: Vec<_> = release_inputs(|_| true).iter().map(parts).collect();
        assert_eq!(
            both,
            [
                (VK_LSHIFT, 0x2A, KEYEVENTF_KEYUP, TAG),
                (VK_RSHIFT, 0x36, KEYEVENTF_KEYUP, TAG),
            ]
        );
        let right: Vec<_> = release_inputs(|vk| vk == VK_RSHIFT)
            .iter()
            .map(parts)
            .collect();
        assert_eq!(right, [(VK_RSHIFT, 0x36, KEYEVENTF_KEYUP, TAG)]);
        assert!(release_inputs(|_| false).is_empty());
    }
}
