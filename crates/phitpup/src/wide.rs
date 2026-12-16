//! UTF-16 text for Win32 calls.

/// `s` as UTF-16 with the closing NUL that Win32 needs.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
