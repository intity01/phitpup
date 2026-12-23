//! Text ranges: fitting one around a word, moving its ends, and reading its text and rectangles.

use super::*;

/// Moves one end of the empty `range` until it holds exactly `want`, the
/// text on that side of it. Apps count characters differently (see
/// [`Automation::word_rects`]), so the end is stepped until the text fits.
pub(super) fn fit(range: &Com, endpoint: i32, want: &str) -> bool {
    let n = want.chars().count() as i32;
    if n == 0 {
        return true;
    }
    let out = if endpoint == ENDPOINT_START { -1 } else { 1 };
    move_endpoint(range, endpoint, out * n);
    for _ in 0..=n {
        let Some(text) = text(range) else {
            return false;
        };
        if text == want {
            return true;
        }
        let (too_much, too_little) = if endpoint == ENDPOINT_START {
            (text.ends_with(want), want.ends_with(text.as_str()))
        } else {
            (text.starts_with(want), want.starts_with(text.as_str()))
        };
        let step = if too_much {
            -out
        } else if too_little {
            out
        } else {
            return false;
        };
        if move_endpoint(range, endpoint, step) == 0 {
            return false;
        }
    }
    false
}

/// Moves the start of `range` by `count` characters; returns how far it
/// actually moved.
pub(super) fn move_start(range: &Com, count: i32) -> i32 {
    move_endpoint(range, ENDPOINT_START, count)
}

pub(super) fn move_endpoint(range: &Com, endpoint: i32, count: i32) -> i32 {
    let mut moved = 0i32;
    // SAFETY: slot 14 is MoveEndpointByUnit(this, endpoint, unit, count, *mut i32).
    unsafe {
        range.slot::<unsafe extern "system" fn(Raw, i32, i32, i32, *mut i32) -> HRESULT>(14)(
            range.0,
            endpoint,
            UNIT_CHARACTER,
            count,
            &mut moved,
        )
    };
    moved
}

/// The text in `range`, its first 128 UTF-16 units at most.
pub(super) fn text(range: &Com) -> Option<String> {
    text_up_to(range, 128)
}

/// The text in `range`, its first `max` UTF-16 units at most.
pub(super) fn text_up_to(range: &Com, max: i32) -> Option<String> {
    let mut s: BSTR = std::ptr::null();
    // SAFETY: slot 12 is GetText(this, maxLength, *mut BSTR); the string is
    // copied and then freed.
    unsafe {
        let hr = range.slot::<unsafe extern "system" fn(Raw, i32, *mut BSTR) -> HRESULT>(12)(
            range.0, max, &mut s,
        );
        if hr < 0 || s.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(s, SysStringLen(s) as usize);
        let text = String::from_utf16_lossy(units);
        SysFreeString(s);
        Some(text)
    }
}

/// [left, top, width, height] as a RECT.
pub(super) fn rect(r: &[f64; 4]) -> RECT {
    let [left, top, width, height] = r.map(|v| v.round() as i32);
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

/// A one-pixel-wide caret at the left or right edge of `r`.
pub(super) fn edge(r: &[f64; 4], right: bool) -> RECT {
    let [left, top, width, height] = r.map(|v| v.round() as i32);
    let x = if right { left + width } else { left };
    RECT {
        left: x,
        top,
        right: x + 1,
        bottom: top + height,
    }
}

/// The range's bounding rectangles as [left, top, width, height].
pub(super) fn rects(range: &Com) -> Vec<[f64; 4]> {
    let mut sa: *mut SAFEARRAY = std::ptr::null_mut();
    // SAFETY: slot 10 is GetBoundingRectangles(this, *mut *mut SAFEARRAY);
    // the array holds doubles and is destroyed after copying.
    unsafe {
        let hr = range.slot::<unsafe extern "system" fn(Raw, *mut *mut SAFEARRAY) -> HRESULT>(10)(
            range.0, &mut sa,
        );
        if hr < 0 || sa.is_null() {
            return Vec::new();
        }
        let (mut lo, mut hi) = (0i32, -1i32);
        SafeArrayGetLBound(sa, 1, &mut lo);
        SafeArrayGetUBound(sa, 1, &mut hi);
        let n = (hi - lo + 1).max(0) as usize;
        let mut data: *mut c_void = std::ptr::null_mut();
        let mut out = Vec::new();
        if n >= 4 && SafeArrayAccessData(sa, &mut data) >= 0 {
            let v = std::slice::from_raw_parts(data as *const f64, n);
            out = v
                .chunks_exact(4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .filter(|r| r[3] > 0.0)
                .collect();
            SafeArrayUnaccessData(sa);
        }
        SafeArrayDestroy(sa);
        out
    }
}
