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

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, SysFreeString, SysStringLen};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, SAFEARRAY,
};
use windows_sys::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetForegroundWindow, GetWindowThreadProcessId,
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
/// never goes back to one. While a list of suggestions is open under a box,
/// browsers and Electron apps say that the focus is on the list; this is
/// where the typing goes.
static LAST_FIELD: Mutex<Option<Field>> = Mutex::new(None);

/// Whether the focus itself was on a box for typing in, not for a password,
/// when it last moved. Then there is no need to look for the box: each
/// question waits on the other program, and the bubble waits with it.
static DIRECT: AtomicBool = AtomicBool::new(false);

/// A box, the window it is in, and whether it is for a password.
struct Field {
    el: Com,
    window: isize,
    password: bool,
}

/// Where the typing goes, as far as passwords are concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A password field, or something nobody types in, such as a list of
    /// saved passwords, with one as the last box before it.
    Password,
    /// Anything else.
    Plain,
    /// A list with no box known before it: it may belong to a password field.
    List,
    /// Nothing has the focus, or the app did not say what.
    Nothing,
    /// Something has the focus, but it did not say what it is.
    Unclear,
}

/// One whole answer about the focus. It changes nothing until it is kept
/// with [`keep`], which is only for one that is still true.
pub struct Seen {
    pub place: Place,
    /// What the person types goes into a box for typing in.
    pub typeable: bool,
    /// The box, if the focus itself is on one.
    field: Option<Field>,
    /// What has the focus.
    el: Option<Com>,
}

impl Seen {
    fn at(place: Place) -> Seen {
        Seen {
            place,
            typeable: false,
            field: None,
            el: None,
        }
    }

    /// Whether the focus itself is on a box: the app is ready to answer.
    pub fn names_a_box(&self) -> bool {
        self.field.is_some()
    }
}

/// The focus is moving: nothing is known about where it is now.
pub fn moving() {
    DIRECT.store(false, Ordering::Relaxed);
}

/// Notes the box in `seen` for [`LAST_FIELD`]. Only for the thread that
/// follows the focus, once it knows that the answer is still true: a late
/// one could put back the box the person has just left for a password field.
pub fn keep(seen: Seen, window: isize) {
    if let Some(field) = seen.field {
        DIRECT.store(!field.password, Ordering::Relaxed);
        // Let go of only once unlocked: that may wait on the other program.
        let before = LAST_FIELD.lock().unwrap().replace(field);
        drop(before);
    }
    if let Some(el) = seen.el {
        let before = LAST_SEEN.lock().unwrap().replace((Shared(el), window));
        drop(before);
    }
}

/// What had the focus when the last answer was kept, and in which window.
static LAST_SEEN: Mutex<Option<(Shared, isize)>> = Mutex::new(None);

struct Shared(Com);

// SAFETY: as for `Field`.
unsafe impl Send for Shared {}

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
    /// [`LAST_FIELD`]). `None` for a password field, and for one that does
    /// not say: nothing is read there, and nothing shown.
    fn focused(&self) -> Option<Com> {
        let el = self.reported()?;
        if password(&el) != Ok(false) {
            return None;
        }
        if DIRECT.load(Ordering::Relaxed) || describe(&el).is_some_and(|f| f.typeable()) {
            return Some(el);
        }
        Some(self.box_before(&el).unwrap_or(el))
    }

    /// The last box, if the typing goes there while the focus is on `el`.
    fn box_before(&self, el: &Com) -> Option<Com> {
        let (field, window, was) = last_field()?;
        // SAFETY: plain query.
        let front = unsafe { GetForegroundWindow() } as isize;
        (!was
            && window == front
            && same_process(&field, el)
            && password(&field) == Ok(false)
            && self.holds_typed(&field))
        .then_some(field)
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

    /// Asks once where the focus is, in `window`, the one in front. If it
    /// has only `just` come there, the answer may still be about the window
    /// before it.
    pub fn look(&self, window: isize, just: bool) -> Seen {
        let Some(el) = self.reported() else {
            return Seen::at(Place::Nothing);
        };
        if just && self.is_left_behind(&el, window) {
            return Seen::at(Place::Unclear);
        }
        let (Ok(password), Some(focus)) = (password(&el), describe(&el)) else {
            return Seen::at(Place::Unclear);
        };
        if password || focus.typeable() {
            return Seen {
                place: if password {
                    Place::Password
                } else {
                    Place::Plain
                },
                typeable: !password,
                el: Some(el.clone()),
                field: Some(Field {
                    el,
                    window,
                    password,
                }),
            };
        }
        let list = focus.in_a_list();
        // Into the last box, though the focus is on a list under it.
        let goes_there = self.box_before(&el).is_some() || list && self.owns(&el);
        let place = match self.place_before(&el, window) {
            // A page can go from that box to a password field with a list,
            // and the browser then tells only of the list.
            Some(Place::Plain) if list && !goes_there => Place::List,
            Some(place) => place,
            None if list => Place::List,
            None => Place::Plain,
        };
        Seen {
            place,
            typeable: place == Place::Plain && goes_there,
            field: None,
            el: Some(el),
        }
    }

    /// Whether the last box says that the list `el` is, or is in, is its own.
    fn owns(&self, el: &Com) -> bool {
        // Slot 48 is get_CurrentControllerFor, slot 16 get_RawViewWalker.
        let Some((lists, walker)) =
            last_field().and_then(|(field, ..)| Some((field.get(48)?, self.0.get(16)?)))
        else {
            return false;
        };
        let mut count = 0i32;
        // SAFETY: slot 3 is get_Length(this, *mut int).
        unsafe {
            lists.slot::<unsafe extern "system" fn(Raw, *mut i32) -> HRESULT>(3)(
                lists.0, &mut count,
            )
        };
        let lists: Vec<Com> = (0..count.min(4))
            .filter_map(|i| {
                let mut list: Raw = std::ptr::null_mut();
                // SAFETY: slot 4 is GetElement(this, int, *mut Raw).
                let hr = unsafe {
                    lists.slot::<unsafe extern "system" fn(Raw, i32, *mut Raw) -> HRESULT>(4)(
                        lists.0, i, &mut list,
                    )
                };
                owned(hr, list)
            })
            .collect();
        if lists.is_empty() {
            return false;
        }
        // The line with the focus, what it is grouped in, and the list.
        let mut at = Some(el.clone());
        for _ in 0..10 {
            let Some(here) = at else { break };
            if lists.iter().any(|list| self.same(list, &here)) {
                return true;
            }
            let mut parent: Raw = std::ptr::null_mut();
            // SAFETY: slot 3 is GetParentElement(this, element, *mut Raw).
            let hr = unsafe {
                walker.slot::<unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT>(3)(
                    walker.0,
                    here.0,
                    &mut parent,
                )
            };
            at = owned(hr, parent);
        }
        false
    }

    /// Whether `el` belongs to another window than `window`: it is what had
    /// the focus in the window before, or of a program with no part in this
    /// one (some windows show another program's inside them).
    fn is_left_behind(&self, el: &Com, window: isize) -> bool {
        let last = (LAST_SEEN.lock().unwrap().as_ref()).map(|(el, of)| (el.0.clone(), *of));
        if last.is_some_and(|(last, of)| of != window && self.same(&last, el)) {
            return true;
        }
        // Standard Windows boxes, such as Notepad's, give 0: not known.
        process(el).is_some_and(|pid| pid != 0 && !takes_part(pid as u32, window as HWND))
    }

    fn same(&self, a: &Com, b: &Com) -> bool {
        let mut yes = 0i32;
        // SAFETY: slot 3 is CompareElements(this, el1, el2, *mut BOOL).
        let hr = unsafe {
            self.0
                .slot::<unsafe extern "system" fn(Raw, Raw, Raw, *mut i32) -> HRESULT>(3)(
                self.0.0, a.0, b.0, &mut yes,
            )
        };
        hr >= 0 && yes != 0
    }

    /// What the last box in `window` was, when the focus is on `el`, which is
    /// no box. `None` if there was none, or it is gone.
    fn place_before(&self, el: &Com, window: isize) -> Option<Place> {
        let (field, of, was) = last_field()?;
        if of != window || !same_process(&field, el) {
            return None;
        }
        match password(&field) {
            Err(GONE) => None,
            now if was || now == Ok(true) => Some(Place::Password),
            Ok(_) => Some(Place::Plain),
            Err(_) => Some(Place::Unclear),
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

fn password(el: &Com) -> Result<bool, HRESULT> {
    let mut yes = 0i32;
    // SAFETY: slot 35 is get_CurrentIsPassword(this, *mut BOOL).
    let hr = unsafe {
        el.slot::<unsafe extern "system" fn(Raw, *mut i32) -> HRESULT>(35)(el.0, &mut yes)
    };
    if hr >= 0 { Ok(yes != 0) } else { Err(hr) }
}

/// UIA_E_ELEMENTNOTAVAILABLE: the element is no longer there.
const GONE: HRESULT = 0x8004_0201_u32 as HRESULT;

/// The last box, its window and whether it was for a password. A reference
/// of its own, so that no lock is held while another program is asked.
fn last_field() -> Option<(Com, isize, bool)> {
    LAST_FIELD
        .lock()
        .unwrap()
        .as_ref()
        .map(|f| (f.el.clone(), f.window, f.password))
}

/// Whether both say they belong to the same process.
fn same_process(a: &Com, b: &Com) -> bool {
    process(a).is_some_and(|p| process(b) == Some(p))
}

/// Whether `window`, or a window inside it, is of the process `pid`.
fn takes_part(pid: u32, window: HWND) -> bool {
    unsafe extern "system" fn look(child: HWND, wanted: LPARAM) -> i32 {
        // SAFETY: `wanted` is the pair below, alive while this runs.
        let (pid, found) = unsafe { &mut *(wanted as *mut (u32, bool)) };
        *found = owner(child) == *pid;
        i32::from(!*found) // 0 stops the search
    }
    fn owner(window: HWND) -> u32 {
        let mut pid = 0;
        // SAFETY: plain query.
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        pid
    }
    if owner(window) == pid {
        return true;
    }
    let mut wanted = (pid, false);
    // SAFETY: the callback runs only during this call.
    unsafe { EnumChildWindows(window, Some(look), &raw mut wanted as LPARAM) };
    wanted.1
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

    /// Whether this is a list, or a line of one, as opened under a box.
    pub fn in_a_list(&self) -> bool {
        IN_A_LIST.contains(&self.control_type)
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
