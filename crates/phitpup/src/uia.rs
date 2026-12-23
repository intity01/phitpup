//! The few UI Automation calls PhitPup needs, made through raw COM vtables.
//!
//! UI Automation sees inside apps that draw their own controls (browsers,
//! Electron, password managers), which plain Win32 cannot: whether the focused
//! field is a password field, and where its caret is. Slot numbers come from
//! `UIAutomationClient.h` in the Windows SDK; only these interfaces are used:
//!
//! | interface | slot | method |
//! |---|---|---|
//! | IUnknown | 1 | AddRef |
//! | IUnknown | 2 | Release |
//! | IUIAutomation | 8 | GetFocusedElement |
//! | IUIAutomationElement | 14 | GetCurrentPatternAs |
//! | IUIAutomationElement | 20 | get_CurrentProcessId |
//! | IUIAutomationElement | 21 | get_CurrentControlType |
//! | IUIAutomationElement | 35 | get_CurrentIsPassword |
//! | IUIAutomationValuePattern | 5 | get_CurrentIsReadOnly |
//! | IUIAutomationTextPattern | 5 | GetSelection |
//! | IUIAutomationTextRangeArray | 4 | GetElement |
//! | IUIAutomationTextPattern2 | 10 | GetCaretRange |
//! | IUIAutomationTextRange | 3 | Clone |
//! | IUIAutomationTextRange | 10 | GetBoundingRectangles |
//! | IUIAutomationTextRange | 12 | GetText |
//! | IUIAutomationTextRange | 14 | MoveEndpointByUnit |
//! | IUIAutomationTextRange | 15 | MoveEndpointByRange |
//! | IUIAutomationTextRange | 16 | Select |

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{RECT, SysFreeString, SysStringLen};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, SAFEARRAY,
};
use windows_sys::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows_sys::core::{BSTR, GUID, HRESULT};

mod range;

use range::*;

type Raw = *mut c_void;

const CLSID_CUIAUTOMATION: GUID = GUID::from_u128(0xff48dba4_60ef_4201_aa87_54103eef594e);
const IID_IUIAUTOMATION: GUID = GUID::from_u128(0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee);
const IID_TEXT_PATTERN2: GUID = GUID::from_u128(0x506a921a_fcc9_409f_b23b_37eb74106872);
const UIA_TEXT_PATTERN2_ID: i32 = 10024;
const IID_TEXT_PATTERN: GUID = GUID::from_u128(0x32eba289_3583_42c9_9c59_3b6d9a1e9b6a);
const UIA_TEXT_PATTERN_ID: i32 = 10014;
const IID_VALUE_PATTERN: GUID = GUID::from_u128(0xa94cd8b1_0844_4cd6_9d2d_640537ab39e9);
const UIA_VALUE_PATTERN_ID: i32 = 10002;
const CONTROL_EDIT: i32 = 50004;
const CONTROL_DOCUMENT: i32 = 50030;
/// List item, list, menu, menu item, tree item, data item: what the focus is
/// said to be on while a field has a list of suggestions open.
const IN_A_LIST: [i32; 6] = [50007, 50008, 50009, 50011, 50024, 50029];
const ENDPOINT_START: i32 = 0;
const ENDPOINT_END: i32 = 1;
/// The longest word [`Automation::word_at_caret`] looks for on either side.
const REACH: i32 = 40;
const UNIT_CHARACTER: i32 = 0;

/// An owned COM pointer, released on drop.
struct Com(Raw);

/// Takes ownership of `p`, which a call that returned `hr` handed back.
/// `None`, with nothing released, if the call failed or gave nothing.
///
/// Not `then_some(Com(p))`: that builds the `Com` either way, and dropping
/// it calls Release on a null pointer. UI Automation fails like that
/// whenever the focused window goes away, which crashed PhitPup.
fn owned(hr: HRESULT, p: Raw) -> Option<Com> {
    if hr >= 0 && !p.is_null() {
        Some(Com(p))
    } else {
        None
    }
}

impl Com {
    /// The function in vtable slot `i`, typed as `F`.
    ///
    /// SAFETY: `F` must be the exact signature of that slot.
    unsafe fn slot<F: Copy>(&self, i: usize) -> F {
        // SAFETY: a COM object starts with a pointer to its vtable, an array
        // of function pointers; the caller vouches for slot i's type.
        unsafe {
            let vtbl = *(self.0 as *const *const usize);
            std::mem::transmute_copy(&*vtbl.add(i))
        }
    }

    /// Calls a slot that hands back a new object: `(this, *mut Raw)`.
    fn get(&self, i: usize) -> Option<Com> {
        let mut out: Raw = std::ptr::null_mut();
        // SAFETY: callers only pass slots with this signature.
        let hr = unsafe {
            self.slot::<unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT>(i)(self.0, &mut out)
        };
        owned(hr, out)
    }
}

impl Clone for Com {
    fn clone(&self) -> Self {
        // SAFETY: slot 1 is IUnknown::AddRef on every interface; the new
        // reference is released when the copy is dropped.
        unsafe { self.slot::<unsafe extern "system" fn(Raw) -> u32>(1)(self.0) };
        Com(self.0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: slot 2 is IUnknown::Release on every interface.
        unsafe { self.slot::<unsafe extern "system" fn(Raw) -> u32>(2)(self.0) };
    }
}

pub struct Automation(Com);

/// The last box for typing in that had the focus, a password field too: it
/// then takes the place of the box before it, and [`Automation::focused`]
/// never goes back to one. While a list of suggestions is open under a box, browsers and Electron
/// apps say that the focus is on the list; this is where the typing goes.
static LAST_FIELD: Mutex<Option<Field>> = Mutex::new(None);

/// Whether the focus itself was on a box for typing in when it last moved.
/// Then there is no need to ask more about it: each question waits on the
/// other program, and the bubble waits with it.
static DIRECT: AtomicBool = AtomicBool::new(false);

/// Whether the focus was on a box for typing in, not for a password, when it
/// last moved.
pub fn on_a_box() -> bool {
    DIRECT.load(Ordering::Relaxed)
}

struct Field(Com);

// SAFETY: every thread that makes or uses one is in the multithreaded
// apartment (`Automation::new`), whose threads share interface pointers.
unsafe impl Send for Field {}

impl Automation {
    /// Joins the multithreaded apartment on this thread and connects to UI
    /// Automation. `None` if it is unavailable.
    pub fn new() -> Option<Self> {
        let mut p: Raw = std::ptr::null_mut();
        // SAFETY: standard COM start-up; the out pointer is checked.
        let hr = unsafe {
            // Fails on a thread that is in another kind of apartment, where
            // `Field` could not be shared.
            if CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) < 0 {
                return None;
            }
            CoCreateInstance(
                &CLSID_CUIAUTOMATION,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IUIAUTOMATION,
                &mut p,
            )
        };
        (hr >= 0 && !p.is_null()).then(|| Automation(Com(p)))
    }

    /// The element that has the focus, as the app says.
    fn reported(&self) -> Option<Com> {
        self.0.get(8)
    }

    /// The element the typing goes into: the one with the focus, or the box
    /// it was in just before, if that one holds what was just typed (see
    /// [`LAST_FIELD`]).
    fn focused(&self) -> Option<Com> {
        let el = self.reported()?;
        if on_a_box() || is_password(&el) || describe(&el).is_some_and(|f| f.typeable()) {
            return Some(el);
        }
        match last_field() {
            Some(field)
                if same_process(&field, &el)
                    && !is_password(&field)
                    && self.holds_typed(&field) =>
            {
                Some(field)
            }
            _ => Some(el),
        }
    }

    /// Whether the text before the caret of `field` ends with the word
    /// being typed.
    fn holds_typed(&self, field: &Com) -> bool {
        let Some(app) = crate::APP.get() else {
            return false;
        };
        let typed = app.fixer.lock().unwrap().text();
        let word = last_word(&typed);
        if word.is_empty() {
            return false;
        }
        let before = self.caret_range_of(field).and_then(|r| r.get(3));
        before.is_some_and(|range| {
            move_start(&range, -(word.chars().count() as i32));
            text(&range).is_some_and(|t| t.ends_with(word))
        })
    }

    /// Whether the typing goes into a password field: the focused element
    /// says it is one, or it is something nobody types in, such as a list
    /// of saved passwords, and the last box that had the focus is one.
    /// `None` for such a list when no box of the program was seen before it:
    /// it may belong to a password field.
    ///
    /// Notes the box for [`LAST_FIELD`]. Only for the thread that follows
    /// the focus: another one, slow to get its answer, could put back the
    /// box the person has just left for a password field.
    pub fn focus_moved_to_password(&self) -> Option<bool> {
        DIRECT.store(false, Ordering::Relaxed);
        let Some(el) = self.reported() else {
            return Some(false);
        };
        let password = is_password(&el);
        let focus = describe(&el);
        if password || focus.as_ref().is_some_and(Focus::typeable) {
            DIRECT.store(!password, Ordering::Relaxed);
            *LAST_FIELD.lock().unwrap() = Some(Field(el));
            return Some(password);
        }
        match last_field() {
            Some(field) if same_process(&field, &el) => Some(is_password(&field)),
            _ if focus.is_some_and(|f| IN_A_LIST.contains(&f.control_type)) => None,
            _ => Some(false),
        }
    }

    /// What the focused element says about itself, to tell a box the
    /// person types in from everything else that can have the focus.
    pub fn focus(&self) -> Option<Focus> {
        describe(&self.focused()?)
    }

    /// The caret of the focused text field, in screen pixels.
    pub fn caret(&self) -> Option<RECT> {
        let range = self.caret_range()?;
        if let Some(r) = rects(&range).first() {
            return Some(edge(r, false));
        }
        // An empty range often has no rectangle; take the character before
        // the caret and use its right edge.
        let before = range.get(3)?;
        move_start(&before, -1);
        rects(&before).last().map(|r| edge(r, true))
    }

    /// Where `word`, typed just before the caret, is drawn: one rectangle
    /// per line, in screen pixels. Empty if the app cannot say, or if the
    /// text there is not `word`.
    pub fn word_rects(&self, word: &str) -> Vec<RECT> {
        let Some(range) = self.caret_range().and_then(|r| r.get(3)) else {
            return Vec::new();
        };
        let n = word.chars().count() as i32;
        move_start(&range, -n);
        // Apps count characters differently (a Thai vowel or tone mark can be
        // a character of its own or part of the one before), so step the
        // start until the range holds exactly `word`.
        for _ in 0..=n {
            let Some(text) = text(&range) else { break };
            if text == word {
                return rects(&range).iter().map(rect).collect();
            }
            let step = if text.ends_with(word) {
                1 // took too much
            } else if word.ends_with(text.as_str()) {
                -1 // took too little
            } else {
                break;
            };
            if move_start(&range, step) == 0 {
                break;
            }
        }
        Vec::new()
    }

    /// The character right before `typed`, which was just typed before the
    /// caret. `None` if the app cannot say or the text there is not (yet)
    /// `typed`; `Some(None)` if nothing comes before it.
    pub fn char_before(&self, typed: &str) -> Option<Option<char>> {
        let range = self.caret_range()?.get(3)?;
        move_start(&range, -(typed.chars().count() as i32 + 1));
        let text = text(&range)?;
        Some(text.strip_suffix(typed)?.chars().next_back())
    }

    /// About the last `n` characters before the caret of the focused field,
    /// at most 320 (some apps step over a character and its marks at once,
    /// so it may be more). `None` if the app cannot say.
    pub fn text_before(&self, n: usize) -> Option<String> {
        let range = self.caret_range()?.get(3)?;
        let n = n.min(320) as i32;
        move_start(&range, -n);
        // Room for a letter with its marks at each step: cut short, it
        // would lose the end, which is what counts.
        text_up_to(&range, n * 4)
    }

    /// Whether the focused field says that something is selected in it.
    /// False also when it cannot say.
    pub fn has_selection(&self) -> bool {
        self.focused()
            .and_then(|el| self.selection(&el))
            .and_then(|r| text(&r))
            .is_some_and(|t| !t.is_empty())
    }

    /// Whether the focused field can say what text is around its caret.
    pub fn reads_text(&self) -> bool {
        self.caret_range().is_some()
    }

    /// The word the caret is in or right after, ready to be selected.
    pub fn word_at_caret(&self) -> Option<WordAt> {
        let caret = self.caret_range()?;
        let boundary = |c: char| c.is_whitespace() || c.is_control() || c == '\u{fffc}';
        let before = caret.get(3)?;
        move_start(&before, -REACH);
        let before = text(&before)?;
        let after = caret.get(3)?;
        move_endpoint(&after, ENDPOINT_END, REACH);
        let after = text(&after)?;
        let left = before.rsplit(boundary).next().unwrap_or_default();
        let right = after.split(boundary).next().unwrap_or_default();
        let word = format!("{left}{right}");
        let reach = REACH as usize;
        if word.is_empty() || left.chars().count() >= reach || right.chars().count() >= reach {
            return None;
        }
        // Stretch a range over exactly that word.
        let range = caret.get(3)?;
        let end = caret.get(3)?;
        if !fit(&range, ENDPOINT_START, left) || !fit(&end, ENDPOINT_END, right) {
            return None;
        }
        // SAFETY: slot 15 is MoveEndpointByRange(this, endpoint, range, endpoint).
        let hr = unsafe {
            range.slot::<unsafe extern "system" fn(Raw, i32, Raw, i32) -> HRESULT>(15)(
                range.0,
                ENDPOINT_END,
                end.0,
                ENDPOINT_END,
            )
        };
        (hr >= 0 && text(&range).as_deref() == Some(word.as_str()))
            .then_some(WordAt { text: word, range })
    }

    /// The (usually empty) range at the caret of the focused text field.
    fn caret_range(&self) -> Option<Com> {
        self.caret_range_of(&self.focused()?)
    }

    fn caret_range_of(&self, el: &Com) -> Option<Com> {
        let mut tp: Raw = std::ptr::null_mut();
        // SAFETY: slot 14 is GetCurrentPatternAs(this, id, riid, *mut Raw).
        let hr = unsafe {
            el.slot::<unsafe extern "system" fn(Raw, i32, *const GUID, *mut Raw) -> HRESULT>(14)(
                el.0,
                UIA_TEXT_PATTERN2_ID,
                &IID_TEXT_PATTERN2,
                &mut tp,
            )
        };
        if hr < 0 || tp.is_null() {
            return self.empty_selection(el);
        }
        let tp = Com(tp);
        let mut active = 0i32;
        let mut range: Raw = std::ptr::null_mut();
        // SAFETY: slot 10 is GetCaretRange(this, *mut BOOL, *mut Raw).
        let hr = unsafe {
            tp.slot::<unsafe extern "system" fn(Raw, *mut i32, *mut Raw) -> HRESULT>(10)(
                tp.0,
                &mut active,
                &mut range,
            )
        };
        owned(hr, range)
    }

    /// The caret of a field that only has the older TextPattern (Notepad):
    /// its selection, when that is empty.
    fn empty_selection(&self, el: &Com) -> Option<Com> {
        let range = self.selection(el)?;
        text(&range).is_some_and(|t| t.is_empty()).then_some(range)
    }

    /// The (first) selected range of `el`, empty at the caret when nothing
    /// is selected.
    fn selection(&self, el: &Com) -> Option<Com> {
        let mut tp: Raw = std::ptr::null_mut();
        // SAFETY: slot 14 is GetCurrentPatternAs(this, id, riid, *mut Raw).
        let hr = unsafe {
            el.slot::<unsafe extern "system" fn(Raw, i32, *const GUID, *mut Raw) -> HRESULT>(14)(
                el.0,
                UIA_TEXT_PATTERN_ID,
                &IID_TEXT_PATTERN,
                &mut tp,
            )
        };
        if hr < 0 || tp.is_null() {
            return None;
        }
        // Slot 5 is IUIAutomationTextPattern::GetSelection, which hands back
        // an IUIAutomationTextRangeArray.
        let ranges = Com(tp).get(5)?;
        let mut range: Raw = std::ptr::null_mut();
        // SAFETY: slot 4 is IUIAutomationTextRangeArray::GetElement(this, index, *mut Raw).
        let hr = unsafe {
            ranges.slot::<unsafe extern "system" fn(Raw, i32, *mut Raw) -> HRESULT>(4)(
                ranges.0, 0, &mut range,
            )
        };
        if hr < 0 || range.is_null() {
            return None;
        }
        Some(Com(range))
    }
}

fn is_password(el: &Com) -> bool {
    let mut yes = 0i32;
    // SAFETY: slot 35 is get_CurrentIsPassword(this, *mut BOOL).
    let hr = unsafe {
        el.slot::<unsafe extern "system" fn(Raw, *mut i32) -> HRESULT>(35)(el.0, &mut yes)
    };
    hr >= 0 && yes != 0
}

/// A reference of its own, so that no lock is held while another program is
/// asked about it.
fn last_field() -> Option<Com> {
    LAST_FIELD.lock().unwrap().as_ref().map(|f| f.0.clone())
}

/// Whether both say they belong to the same process.
fn same_process(a: &Com, b: &Com) -> bool {
    process(a).is_some_and(|p| process(b) == Some(p))
}

/// The id of the process `el` belongs to.
fn process(el: &Com) -> Option<i32> {
    let mut pid = 0i32;
    // SAFETY: slot 20 is get_CurrentProcessId(this, *mut int).
    let hr = unsafe {
        el.slot::<unsafe extern "system" fn(Raw, *mut i32) -> HRESULT>(20)(el.0, &mut pid)
    };
    (hr >= 0).then_some(pid)
}

/// What comes after the last space in `typed`.
fn last_word(typed: &str) -> &str {
    typed.rsplit(char::is_whitespace).next().unwrap_or_default()
}

/// What `el` says about itself.
fn describe(el: &Com) -> Option<Focus> {
    let mut control_type = 0i32;
    // SAFETY: slot 21 is get_CurrentControlType(this, *mut CONTROLTYPEID).
    let hr = unsafe {
        el.slot::<unsafe extern "system" fn(Raw, *mut i32) -> HRESULT>(21)(el.0, &mut control_type)
    };
    if hr < 0 {
        return None;
    }
    let read_only = pattern(el, UIA_VALUE_PATTERN_ID, &IID_VALUE_PATTERN).and_then(|vp| {
        let mut yes = 0i32;
        // SAFETY: slot 5 is get_CurrentIsReadOnly(this, *mut BOOL).
        let hr = unsafe {
            vp.slot::<unsafe extern "system" fn(Raw, *mut i32) -> HRESULT>(5)(vp.0, &mut yes)
        };
        (hr >= 0).then_some(yes != 0)
    });
    let has_text = pattern(el, UIA_TEXT_PATTERN_ID, &IID_TEXT_PATTERN).is_some();
    Some(Focus {
        control_type,
        read_only,
        has_text,
    })
}

/// The focused element's pattern `id`, if it has it.
fn pattern(el: &Com, id: i32, iid: &GUID) -> Option<Com> {
    let mut p: Raw = std::ptr::null_mut();
    // SAFETY: slot 14 is GetCurrentPatternAs(this, id, riid, *mut Raw).
    let hr = unsafe {
        el.slot::<unsafe extern "system" fn(Raw, i32, *const GUID, *mut Raw) -> HRESULT>(14)(
            el.0, id, iid, &mut p,
        )
    };
    owned(hr, p)
}

/// What the focused element is, as far as typing goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Focus {
    /// A UIA control type id (Edit is 50004, Document 50030).
    pub control_type: i32,
    /// What its Value pattern says, if it has one.
    pub read_only: Option<bool>,
    /// Whether it has the Text pattern.
    pub has_text: bool,
}

impl Focus {
    /// Whether this is a box the person can type in. A value that can be
    /// changed says so either way; without one, an edit box can, and a
    /// document can if it has text (Word, rich editors). A web page itself
    /// is a read-only document; game windows, buttons and lists are not
    /// text at all.
    pub fn typeable(&self) -> bool {
        match self.read_only {
            Some(read_only) => !read_only,
            None => {
                self.control_type == CONTROL_EDIT
                    || self.control_type == CONTROL_DOCUMENT && self.has_text
            }
        }
    }
}

/// A word in the focused text field.
pub struct WordAt {
    pub text: String,
    range: Com,
}

impl WordAt {
    /// Selects the word, so that what is typed next replaces it.
    pub fn select(&self) -> bool {
        // SAFETY: slot 16 is Select(this).
        let hr = unsafe {
            self.range
                .slot::<unsafe extern "system" fn(Raw) -> HRESULT>(16)(self.range.0)
        };
        hr >= 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn focus(control_type: i32, read_only: Option<bool>, has_text: bool) -> Focus {
        Focus {
            control_type,
            read_only,
            has_text,
        }
    }

    #[test]
    fn the_last_word_is_what_the_field_must_hold() {
        assert_eq!(last_word("hello l;ylfu"), "l;ylfu");
        assert_eq!(last_word("l;ylfu"), "l;ylfu");
        // Nothing to compare: the last field is not believed.
        assert_eq!(last_word("hello "), "");
        assert_eq!(last_word(""), "");
    }

    #[test]
    fn only_boxes_for_typing_are_typeable() {
        // A text box, or anything whose value can be changed.
        assert!(focus(CONTROL_EDIT, Some(false), true).typeable());
        assert!(focus(CONTROL_EDIT, None, false).typeable());
        assert!(focus(50003, Some(false), false).typeable()); // an editable combo box
        // A rich editor or Word's page.
        assert!(focus(CONTROL_DOCUMENT, None, true).typeable());
        // A web page with no text box: a document whose value (the
        // address) is read-only.
        assert!(!focus(CONTROL_DOCUMENT, Some(true), true).typeable());
        assert!(!focus(CONTROL_EDIT, Some(true), true).typeable());
        // A game window, a pane, a button.
        assert!(!focus(50033, None, false).typeable());
        assert!(!focus(50000, None, false).typeable());
        assert!(!focus(CONTROL_DOCUMENT, None, false).typeable());
    }
    use std::cell::Cell;
    use std::mem::ManuallyDrop;

    /// A stand-in COM object that counts its Releases.
    #[repr(C)]
    struct Fake {
        vtbl: *const usize,
        released: Cell<u32>,
    }

    unsafe extern "system" fn release(this: Raw) -> u32 {
        // SAFETY: only ever called on a Fake.
        let fake = unsafe { &*(this as *const Fake) };
        fake.released.set(fake.released.get() + 1);
        0
    }

    /// What UI Automation answers once the focused window is gone.
    unsafe extern "system" fn fails(_: Raw, out: *mut Raw) -> HRESULT {
        unsafe { *out = std::ptr::null_mut() };
        0x8000_FFFF_u32 as HRESULT // E_UNEXPECTED
    }

    unsafe extern "system" fn succeeds_with_nothing(_: Raw, out: *mut Raw) -> HRESULT {
        unsafe { *out = std::ptr::null_mut() };
        0
    }

    unsafe extern "system" fn hands_back_itself(this: Raw, out: *mut Raw) -> HRESULT {
        unsafe { *out = this };
        0
    }

    #[test]
    fn a_failed_call_releases_nothing() {
        let vtbl = [
            0,
            0,
            release as *const () as usize,
            fails as *const () as usize,
            succeeds_with_nothing as *const () as usize,
            hands_back_itself as *const () as usize,
        ];
        let fake = Fake {
            vtbl: vtbl.as_ptr(),
            released: Cell::new(0),
        };
        let com = ManuallyDrop::new(Com(&fake as *const Fake as Raw));
        assert!(com.get(3).is_none());
        assert!(com.get(4).is_none());
        assert_eq!(fake.released.get(), 0);
        let got = com.get(5);
        assert!(got.is_some());
        drop(got);
        assert_eq!(fake.released.get(), 1);
    }
}
