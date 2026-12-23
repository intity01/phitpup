//! The few system calls it takes: watching and posting keys (CoreGraphics),
//! and the keyboard language (Text Input Sources).

use std::ffi::{c_char, c_long, c_ulong, c_void};
use std::ptr::{null, null_mut};

use phitpup_core::model::Lang;

pub type Ref = *const c_void;
pub type Event = *mut c_void;
pub type Callback = extern "C" fn(*mut c_void, u32, Event, *mut c_void) -> Event;

pub const KEY_DOWN: u32 = 10;
pub const LEFT_DOWN: u32 = 1;
pub const RIGHT_DOWN: u32 = 3;
pub const TAP_TIMED_OUT: u32 = 0xFFFF_FFFE;
pub const TAP_OFF: u32 = 0xFFFF_FFFF;

pub const SHIFT: u64 = 0x2_0000;
pub const CONTROL: u64 = 0x4_0000;
pub const OPTION: u64 = 0x8_0000;
pub const COMMAND: u64 = 0x10_0000;

pub const DELETE: u16 = 51;
pub const SPACE: u16 = 49;
const SHIFT_KEY: u16 = 56;

const FIELD_KEYCODE: u32 = 9;
/// The most UTF-16 units one key event carries.
const CHUNK: usize = 20;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateSystemWide() -> Ref;
    fn AXUIElementCopyAttributeValue(element: Ref, name: Ref, value: *mut Ref) -> i32;
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        mask: u64,
        callback: Callback,
        user: *mut c_void,
    ) -> Ref;
    fn CGEventTapEnable(tap: Ref, on: bool);
    fn CGEventGetFlags(event: Event) -> u64;
    fn CGEventSetFlags(event: Event, flags: u64);
    fn CGEventGetIntegerValueField(event: Event, field: u32) -> i64;
    fn CGEventKeyboardGetUnicodeString(
        event: Event,
        max: c_ulong,
        len: *mut c_ulong,
        text: *mut u16,
    );
    fn CGEventKeyboardSetUnicodeString(event: Event, len: c_ulong, text: *const u16);
    fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Event;
    fn CGEventPost(tap: u32, event: Event);
    fn CGEventTapPostEvent(proxy: *mut c_void, event: Event);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: Ref;
    static kCFRunLoopDefaultMode: Ref;
    fn CFRelease(r: Ref);
    fn CFMachPortCreateRunLoopSource(allocator: Ref, port: Ref, order: c_long) -> Ref;
    fn CFRunLoopGetCurrent() -> Ref;
    fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
    fn CFRunLoopRunInMode(mode: Ref, seconds: f64, return_after_one: u8) -> i32;
    fn CFGetTypeID(r: Ref) -> c_ulong;
    fn CFStringGetTypeID() -> c_ulong;
    fn CFStringCreateWithCString(allocator: Ref, s: *const c_char, encoding: u32) -> Ref;
    fn CFArrayGetCount(array: Ref) -> c_long;
    fn CFArrayGetValueAtIndex(array: Ref, i: c_long) -> Ref;
    fn CFStringGetCString(s: Ref, buffer: *mut c_char, size: c_long, encoding: u32) -> u8;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyInputSourceID: Ref;
    fn IsSecureEventInputEnabled() -> u8;
    fn TISCreateInputSourceList(properties: Ref, all_installed: u8) -> Ref;
    fn TISGetInputSourceProperty(source: Ref, key: Ref) -> Ref;
    fn TISCopyCurrentKeyboardInputSource() -> Ref;
    fn TISSelectInputSource(source: Ref) -> i32;
    fn TISEnableInputSource(source: Ref) -> i32;
}

/// Whether the person has allowed PhitPup under Accessibility.
pub fn allowed() -> bool {
    // SAFETY: plain query.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Whether a password field, here or in any app, keeps its keys to itself.
/// macOS then sends them to no event tap at all.
pub fn secure_input() -> bool {
    // SAFETY: plain query.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Shows every key and click to `callback` before the apps get it, and calls
/// `after` once each has been let go: the Mac's keys wait for `callback`, so
/// what may be slow belongs in `after`. Returns only if that is refused.
pub fn watch(callback: Callback, after: fn()) -> Result<(), String> {
    let mask = 1 << KEY_DOWN | 1 << LEFT_DOWN | 1 << RIGHT_DOWN;
    // SAFETY: the tap lives as long as the program; the run loop is this
    // thread's own.
    unsafe {
        let tap = CGEventTapCreate(1, 0, 0, mask, callback, null_mut());
        if tap.is_null() {
            return Err("macOS refused to show the keys; allow PhitPup under Accessibility".into());
        }
        TAP.store(tap.cast_mut(), std::sync::atomic::Ordering::Relaxed);
        let source = CFMachPortCreateRunLoopSource(null(), tap, 0);
        CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopCommonModes);
        CGEventTapEnable(tap, true);
        const FINISHED: i32 = 1;
        while CFRunLoopRunInMode(kCFRunLoopDefaultMode, 60.0, 1) != FINISHED {
            after();
        }
    }
    Err("the run loop ended".into())
}

static TAP: std::sync::atomic::AtomicPtr<c_void> = std::sync::atomic::AtomicPtr::new(null_mut());

/// macOS turns a tap off when it was slow once; this turns it on again.
pub fn watch_again() {
    let tap = TAP.load(std::sync::atomic::Ordering::Relaxed);
    if !tap.is_null() {
        // SAFETY: the tap made in `watch`, never released.
        unsafe { CGEventTapEnable(tap, true) };
    }
}

/// A key as a callback of [`watch`] gets it.
pub struct Key {
    pub code: u16,
    pub flags: u64,
    pub text: String,
}

impl Key {
    /// `event` must be the key event the callback was given.
    pub fn of(event: Event) -> Key {
        let mut units = [0u16; CHUNK];
        let mut len: c_ulong = 0;
        // SAFETY: a live event from the callback, and a buffer of the size
        // given.
        unsafe {
            CGEventKeyboardGetUnicodeString(event, CHUNK as c_ulong, &mut len, units.as_mut_ptr());
            Key {
                code: CGEventGetIntegerValueField(event, FIELD_KEYCODE) as u16,
                flags: CGEventGetFlags(event),
                text: String::from_utf16_lossy(&units[..(len as usize).min(CHUNK)]),
            }
        }
    }
}

/// Makes a key event, hands it to `send`, and releases it. `text` is what it
/// types, when not what the keyboard says.
fn event(code: u16, down: bool, flags: u64, text: Option<&[u16]>, send: impl Fn(Event)) {
    // SAFETY: an event made here and released.
    unsafe {
        let event = CGEventCreateKeyboardEvent(null(), code, down);
        if event.is_null() {
            return;
        }
        CGEventSetFlags(event, flags);
        if let Some(units) = text {
            CGEventKeyboardSetUnicodeString(event, units.len() as c_ulong, units.as_ptr());
        }
        send(event);
        CFRelease(event);
    }
}

/// A key pressed as if by the person, for the test: with Shift held down
/// around it, if asked. A flag alone would leave the Mac thinking that Shift
/// is still down.
pub fn press(code: u16, shift: bool) {
    let flags = if shift { SHIFT } else { 0 };
    // SAFETY: a live event.
    let post = |code, down, flags| event(code, down, flags, None, |e| unsafe { CGEventPost(1, e) });
    if shift {
        post(SHIFT_KEY, true, SHIFT);
    }
    post(code, true, flags);
    post(code, false, flags);
    if shift {
        post(SHIFT_KEY, false, 0);
    }
}

/// Erases `delete` characters before the caret and types `insert`, in place
/// of the key that the callback of [`watch`] was given `proxy` for. They go
/// to the app from there, ahead of any later key, and are not seen again.
pub fn replace(proxy: *mut c_void, delete: usize, insert: &str) {
    let post = |code, text: Option<&[u16]>| {
        for down in [true, false] {
            // SAFETY: a live event, and the proxy of the callback running now.
            event(code, down, 0, text, |e| unsafe {
                CGEventTapPostEvent(proxy, e)
            });
        }
    };
    for _ in 0..delete {
        post(DELETE, None);
    }
    let units: Vec<u16> = insert.encode_utf16().collect();
    // Every letter PhitPup types is one unit, so no pair is cut in two.
    for part in units.chunks(CHUNK) {
        post(0, Some(part));
    }
}

const UTF8: u32 = 0x0800_0100;

/// What `name` says about `element`; the caller releases it.
fn attribute(element: Ref, name: &std::ffi::CStr) -> Option<Ref> {
    let mut value: Ref = null();
    // SAFETY: a live element, and a name made here and released.
    let error = unsafe {
        let name = CFStringCreateWithCString(null(), name.as_ptr(), UTF8);
        let error = AXUIElementCopyAttributeValue(element, name, &mut value);
        CFRelease(name);
        error
    };
    (error == 0 && !value.is_null()).then_some(value)
}

/// The text of the box with the focus, for the test: a short one, and only
/// if the app tells. Needs no more than the Accessibility permission.
pub fn focused_text() -> Option<String> {
    // SAFETY: each object is ours until released.
    unsafe {
        let everything = AXUIElementCreateSystemWide();
        let focused = attribute(everything, c"AXFocusedUIElement");
        CFRelease(everything);
        let focused = focused?;
        let value = attribute(focused, c"AXValue");
        CFRelease(focused);
        let value = value?;
        let mut buffer = [0 as c_char; 256];
        let is_text = CFGetTypeID(value) == CFStringGetTypeID()
            && CFStringGetCString(value, buffer.as_mut_ptr(), 256, UTF8) != 0;
        CFRelease(value);
        is_text.then(|| {
            std::ffi::CStr::from_ptr(buffer.as_ptr())
                .to_string_lossy()
                .into_owned()
        })
    }
}

fn id_of(source: Ref) -> String {
    let mut buffer = [0 as c_char; 256];
    // SAFETY: a live input source; its id is a string it owns.
    unsafe {
        let id = TISGetInputSourceProperty(source, kTISPropertyInputSourceID);
        if id.is_null() || CFStringGetCString(id, buffer.as_mut_ptr(), 256, UTF8) == 0 {
            return String::new();
        }
        std::ffi::CStr::from_ptr(buffer.as_ptr())
            .to_string_lossy()
            .into_owned()
    }
}

/// The keyboard in use, such as "com.apple.keylayout.Thai".
pub fn keyboard() -> String {
    // SAFETY: a copy of our own, released.
    unsafe {
        let source = TISCopyCurrentKeyboardInputSource();
        if source.is_null() {
            return String::new();
        }
        let id = id_of(source);
        CFRelease(source);
        id
    }
}

fn fits(id: &str, lang: Lang) -> bool {
    let Some(name) = id.strip_prefix("com.apple.keylayout.") else {
        return false;
    };
    match lang {
        // Kedmanee. The other one, "Thai-Pattachote", has its letters
        // elsewhere, and the words are not worked out for it.
        Lang::Thai => name == "Thai",
        Lang::English => matches!(name, "US" | "ABC" | "British" | "USExtended"),
    }
}

/// Does `act` to the first keyboard for `lang`, among those turned on or
/// among all that macOS has.
fn with_keyboard(lang: Lang, all: bool, act: unsafe extern "C" fn(Ref) -> i32) -> bool {
    // SAFETY: the list is ours until released, and its entries with it.
    unsafe {
        let list = TISCreateInputSourceList(null(), u8::from(all));
        if list.is_null() {
            return false;
        }
        let found = (0..CFArrayGetCount(list))
            .map(|i| CFArrayGetValueAtIndex(list, i))
            .find(|s| fits(&id_of(*s), lang));
        let done = found.is_some_and(|s| act(s) == 0);
        CFRelease(list);
        done
    }
}

/// Goes on typing in `lang`. Only on the main thread. False if the person
/// has no such keyboard turned on.
pub fn switch_to(lang: Lang) -> bool {
    fits(&keyboard(), lang) || select(lang)
}

/// As [`switch_to`], whatever the keyboard in use seems to be: a program
/// with no run loop, such as the test, is not told when it changes.
pub fn select(lang: Lang) -> bool {
    with_keyboard(lang, false, TISSelectInputSource)
}

/// Turns the Thai keyboard on, for a Mac that is only for testing.
pub fn enable_thai() -> Result<(), String> {
    if with_keyboard(Lang::Thai, true, TISEnableInputSource) {
        Ok(())
    } else {
        Err("this Mac has no Thai keyboard to turn on".into())
    }
}
