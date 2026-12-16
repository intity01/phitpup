//! What screen readers hear. The menu is drawn by hand, so each row has a
//! real, see-through child window that takes the keyboard focus, and
//! Windows' Dynamic Annotation (`IAccPropServices`) gives each one its
//! name, the menu-item role and its checked state. Narrator reads these
//! through UI Automation's MSAA bridge as it reads a native menu.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows_sys::Win32::UI::Accessibility::{
    CLSID_AccPropServices, PROPID_ACC_DESCRIPTION, PROPID_ACC_NAME, PROPID_ACC_ROLE,
    PROPID_ACC_STATE, ROLE_SYSTEM_MENUITEM, ROLE_SYSTEM_MENUPOPUP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, OBJID_CLIENT, STATE_SYSTEM_CHECKED, STATE_SYSTEM_FOCUSED,
};
use windows_sys::core::{GUID, HRESULT};

use crate::wide::wide;

const IID_IACCPROPSERVICES: GUID = GUID::from_u128(0x6e26e776_04f0_495d_80e4_3330352e3169);
const VT_I4: u16 = 3;
/// From oleacc.h; windows-sys keeps it behind the UI_Controls feature.
const STATE_SYSTEM_FOCUSABLE: u32 = 0x0010_0000;

/// A VARIANT holding a 32-bit integer (the union is two pointers wide).
#[repr(C)]
struct Variant {
    vt: u16,
    reserved: [u16; 3],
    value: [usize; 2],
}

impl Variant {
    fn int(v: u32) -> Self {
        Self {
            vt: VT_I4,
            reserved: [0; 3],
            value: [v as usize, 0],
        }
    }
}

type SetHwndProp =
    unsafe extern "system" fn(*mut std::ffi::c_void, HWND, u32, u32, GUID, Variant) -> HRESULT;
type SetHwndPropStr =
    unsafe extern "system" fn(*mut std::ffi::c_void, HWND, u32, u32, GUID, *const u16) -> HRESULT;
type ClearHwndProps =
    unsafe extern "system" fn(*mut std::ffi::c_void, HWND, u32, u32, *const GUID, i32) -> HRESULT;
type Release = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;

/// The annotation service, for the life of one menu.
pub(super) struct Notes(*mut std::ffi::c_void);

/// What a row is, for a screen reader.
pub(super) struct Row<'a> {
    pub(super) name: &'a str,
    /// How it works: "Press Tab" for a mode.
    pub(super) description: Option<String>,
    pub(super) checked: bool,
}

impl Notes {
    /// `None` if the service is unavailable; the menu then still works,
    /// only unnamed.
    pub(super) fn new() -> Option<Self> {
        let mut p = std::ptr::null_mut();
        // SAFETY: plain COM start-up, as `uia` does (joining the
        // multithreaded apartment; a thread already in COM stays as it is),
        // then creation into a checked out pointer.
        let hr = unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
            CoCreateInstance(
                &CLSID_AccPropServices,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IACCPROPSERVICES,
                &mut p,
            )
        };
        (hr >= 0 && !p.is_null()).then_some(Notes(p))
    }

    /// The `i`th method of the interface.
    ///
    /// SAFETY: `T` must be that method's signature.
    unsafe fn method<T>(&self, i: usize) -> T {
        // SAFETY: a live COM object starts with its vtable pointer.
        unsafe {
            let vtbl = *(self.0 as *const *const usize);
            std::mem::transmute_copy(&*vtbl.add(i))
        }
    }

    fn set_int(&self, hwnd: HWND, prop: GUID, v: u32) {
        // SAFETY: IAccPropServices::SetHwndProp is method 6.
        unsafe {
            let f: SetHwndProp = self.method(6);
            f(
                self.0,
                hwnd,
                OBJID_CLIENT as u32,
                CHILDID_SELF,
                prop,
                Variant::int(v),
            );
        }
    }

    fn set_str(&self, hwnd: HWND, prop: GUID, s: &str) {
        let s = wide(s);
        // SAFETY: SetHwndPropStr is method 7; it copies the string.
        unsafe {
            let f: SetHwndPropStr = self.method(7);
            f(
                self.0,
                hwnd,
                OBJID_CLIENT as u32,
                CHILDID_SELF,
                prop,
                s.as_ptr(),
            );
        }
    }

    /// The popup itself: a menu named `name`.
    pub(super) fn popup(&self, hwnd: HWND, name: &str) {
        self.set_str(hwnd, PROPID_ACC_NAME, name);
        self.set_int(hwnd, PROPID_ACC_ROLE, ROLE_SYSTEM_MENUPOPUP);
    }

    /// One row's window: its name, role, description and state.
    pub(super) fn row(&self, hwnd: HWND, row: &Row, focused: bool) {
        self.set_str(hwnd, PROPID_ACC_NAME, row.name);
        self.set_int(hwnd, PROPID_ACC_ROLE, ROLE_SYSTEM_MENUITEM);
        if let Some(d) = &row.description {
            self.set_str(hwnd, PROPID_ACC_DESCRIPTION, d);
        }
        self.state(hwnd, row.checked, focused);
    }

    /// The row's state, set again as the focus moves: an annotated state
    /// replaces the one Windows would work out.
    pub(super) fn state(&self, hwnd: HWND, checked: bool, focused: bool) {
        let mut state = STATE_SYSTEM_FOCUSABLE;
        if checked {
            state |= STATE_SYSTEM_CHECKED;
        }
        if focused {
            state |= STATE_SYSTEM_FOCUSED;
        }
        self.set_int(hwnd, PROPID_ACC_STATE, state);
    }

    /// Forgets what was said about `hwnd`, before it is destroyed.
    pub(super) fn clear(&self, hwnd: HWND) {
        let props = [
            PROPID_ACC_NAME,
            PROPID_ACC_ROLE,
            PROPID_ACC_DESCRIPTION,
            PROPID_ACC_STATE,
        ];
        // SAFETY: ClearHwndProps is method 9; the array lives for the call.
        unsafe {
            let f: ClearHwndProps = self.method(9);
            f(
                self.0,
                hwnd,
                OBJID_CLIENT as u32,
                CHILDID_SELF,
                props.as_ptr(),
                props.len() as i32,
            );
        }
    }
}

impl Drop for Notes {
    fn drop(&mut self) {
        // SAFETY: IUnknown::Release is method 2; we hold one reference.
        unsafe {
            let f: Release = self.method(2);
            f(self.0);
        }
    }
}
