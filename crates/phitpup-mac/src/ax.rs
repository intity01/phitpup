//! What the app in front says about its text, through Accessibility: where
//! the word being typed is, what comes before it, and what is selected.
//!
//! Each question waits for that app, at most [`PATIENCE`] seconds.

use std::ffi::{CStr, c_char, c_long, c_ulong, c_void};
use std::ptr::null;

use crate::sys::Ref;

const PATIENCE: f32 = 0.2;
const UTF8: u32 = 0x0800_0100;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateSystemWide() -> Ref;
    fn AXUIElementCreateApplication(process: i32) -> Ref;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: Ref, name: Ref, value: *mut Ref) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(
        element: Ref,
        name: Ref,
        about: Ref,
        value: *mut Ref,
    ) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> Ref;
    fn AXValueGetValue(value: Ref, kind: u32, out: *mut c_void) -> u8;
    fn AXValueGetTypeID() -> c_ulong;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(r: Ref);
    fn CFGetTypeID(r: Ref) -> c_ulong;
    fn CFStringGetTypeID() -> c_ulong;
    fn CFStringGetLength(s: Ref) -> c_long;
    fn CFStringGetCharacters(s: Ref, range: Range, buffer: *mut u16);
    fn CFStringCreateWithCString(allocator: Ref, s: *const c_char, encoding: u32) -> Ref;
}

const RECT: u32 = 3;
const RANGE: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Range {
    at: c_long,
    len: c_long,
}

/// A place on the screen, measured from the top left of the first one.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// An object that is ours, released when dropped.
struct Cf(Ref);

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: ours, and released once.
        unsafe { CFRelease(self.0) };
    }
}

fn owned(r: Ref) -> Option<Cf> {
    // Made only when there is one: releasing nothing stops the program.
    (!r.is_null()).then(|| Cf(r))
}

impl Cf {
    /// An attribute of an element; with `about`, what it says about that.
    fn ask(&self, name: &CStr, about: Option<&Cf>) -> Option<Cf> {
        let mut value: Ref = null();
        // SAFETY: live objects, and a place for one answer.
        let error = unsafe {
            let name = owned(CFStringCreateWithCString(null(), name.as_ptr(), UTF8))?;
            match about {
                None => AXUIElementCopyAttributeValue(self.0, name.0, &mut value),
                Some(a) => {
                    AXUIElementCopyParameterizedAttributeValue(self.0, name.0, a.0, &mut value)
                }
            }
        };
        owned(value).filter(|_| error == 0)
    }

    fn text(&self) -> Option<String> {
        // SAFETY: the type is checked first; the buffer is as long as said.
        unsafe {
            if CFGetTypeID(self.0) != CFStringGetTypeID() {
                return None;
            }
            let len = CFStringGetLength(self.0);
            let mut units = vec![0u16; len as usize];
            CFStringGetCharacters(self.0, Range { at: 0, len }, units.as_mut_ptr());
            Some(String::from_utf16_lossy(&units))
        }
    }

    /// The value in an AXValue of `kind`; `T` must be what that kind holds.
    fn value<T: Default>(&self, kind: u32) -> Option<T> {
        let mut out = T::default();
        // SAFETY: the type is checked first, and macOS checks the kind.
        unsafe {
            (CFGetTypeID(self.0) == AXValueGetTypeID()
                && AXValueGetValue(self.0, kind, (&raw mut out).cast()) != 0)
                .then_some(out)
        }
    }

    fn about(&self, name: &CStr, range: Range) -> Option<Cf> {
        // SAFETY: a range, as the kind says.
        let range = owned(unsafe { AXValueCreate(RANGE, (&raw const range).cast()) })?;
        self.ask(name, Some(&range))
    }
}

/// The box with the focus, unless it is for a password.
fn focused() -> Option<Cf> {
    // SAFETY: plain calls; the time given counts for every element.
    let everything = unsafe {
        let everything = owned(AXUIElementCreateSystemWide())?;
        AXUIElementSetMessagingTimeout(everything.0, PATIENCE);
        everything
    };
    let el = everything.ask(c"AXFocusedUIElement", None)?;
    let kind = el.ask(c"AXSubrole", None).and_then(|k| k.text());
    (kind.as_deref() != Some("AXSecureTextField")).then_some(el)
}

/// Asks a program what it is. Chrome, and the many apps made with it, say
/// nothing about their pages until someone does: it saves them work.
pub fn wake(process: i32) {
    // SAFETY: plain calls; a process that is gone only gives an error.
    let program = unsafe {
        let Some(program) = owned(AXUIElementCreateApplication(process)) else {
            return;
        };
        AXUIElementSetMessagingTimeout(program.0, PATIENCE);
        program
    };
    let _ = program.ask(c"AXRole", None);
}

/// All the text of the box with the focus, for the test.
pub fn focused_text() -> Option<String> {
    focused()?.ask(c"AXValue", None)?.text()
}

/// What is selected there, if anything.
pub fn selected_text() -> Option<String> {
    let text = focused()?.ask(c"AXSelectedText", None)?.text()?;
    (!text.is_empty()).then_some(text)
}

/// What the app says comes before its caret.
#[derive(Debug, PartialEq, Eq)]
pub enum Before {
    /// The word, and before it this character, if any.
    Word(Option<char>),
    /// Something else: most likely the last key has not reached it yet.
    Other,
    /// It does not say.
    Unknown,
}

#[derive(Debug)]
pub struct Place {
    pub before: Before,
    /// Where the word is.
    pub word: Option<Rect>,
    /// Where the box around it is.
    pub field: Option<Rect>,
}

/// What `text`, which ends at the caret, says about `word`.
pub fn before(text: &str, word: &str) -> Before {
    match text.strip_suffix(word) {
        None => Before::Other,
        Some(rest) => Before::Word(rest.chars().next_back()),
    }
}

/// The last `len` units or so of the text before the caret.
pub fn text_before(len: usize) -> Option<String> {
    let el = focused()?;
    let caret = (el.ask(c"AXSelectedTextRange", None))?.value::<Range>(RANGE)?;
    let len = (len as c_long).min(caret.at);
    let at = caret.at - len;
    el.about(c"AXStringForRange", Range { at, len })?.text()
}

/// Where `word`, which was just typed, is; with none, the last character.
pub fn place(word: &str) -> Option<Place> {
    let el = focused()?;
    let field = (el.ask(c"AXFrame", None)).and_then(|v| v.value::<Rect>(RECT));
    let caret = (el.ask(c"AXSelectedTextRange", None)).and_then(|v| v.value::<Range>(RANGE));
    let Some(caret) = caret else {
        return Some(Place {
            before: Before::Unknown,
            word: None,
            field,
        });
    };
    let len = word.encode_utf16().count() as c_long;
    // Two more units: the character before may take two.
    let from = (caret.at - len - 2).max(0);
    let text = (el.about(
        c"AXStringForRange",
        Range {
            at: from,
            len: caret.at - from,
        },
    ))
    .and_then(|t| t.text());
    let before = text.map_or(Before::Unknown, |t| before(&t, word));
    let len = len.max(1).min(caret.at);
    let range = Range {
        at: caret.at - len,
        len,
    };
    let word = (el.about(c"AXBoundsForRange", range))
        .and_then(|v| v.value::<Rect>(RECT))
        // Some apps answer, but with nothing.
        .filter(|r| r.w > 0.0 && r.h > 0.0);
    Some(Place {
        before,
        word,
        field,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_answer_is_not_released() {
        assert!(owned(null()).is_none());
    }
}
