//! The window: a page of the app's own (`page/index.html`) that shows the
//! settings and asks for the permission. It loads nothing from outside.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, msg_send};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSColor, NSModalResponseOK, NSOpenPanel, NSPasteboard,
    NSPasteboardTypeString, NSScreen, NSWindow, NSWindowStyleMask, NSWindowTitleVisibility,
    NSWorkspace,
};
use objc2_foundation::{
    NSBundle, NSFileManager, NSPoint, NSProcessInfo, NSRect, NSSize, NSString, NSURL, ns_string,
};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

use crate::ax::{Place, Rect};
use crate::host::Host;
use crate::keys::{Gate, app};
use crate::{apps, ax, settings, sys, ui};

const KEYBOARD: &str = "x-apple.systempreferences:com.apple.Keyboard-Settings.extension";
const SITE: &str = "https://github.com/intity01/phitpup";
const ACCESSIBILITY: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

pub struct Window {
    window: Retained<NSWindow>,
    page: Retained<WKWebView>,
    /// The page has loaded and can be told things.
    ready: Cell<bool>,
    /// The page to go to when it next can.
    go: RefCell<Option<String>>,
    /// The text before the caret in the box to try it in, and where its last
    /// word is on the page.
    caret: RefCell<Option<(String, Rect)>>,
}

impl Window {
    pub fn new(mtm: MainThreadMarker, host: &Host) -> Window {
        let size = NSRect::new(NSPoint::ZERO, NSSize::new(900.0, 640.0));
        // SAFETY: plain creation on the main thread; the host lives as long
        // as the program.
        let page = unsafe {
            let how = WKWebViewConfiguration::new(mtm);
            how.userContentController().addScriptMessageHandler_name(
                ProtocolObject::from_ref(host),
                ns_string!("phitpup"),
            );
            WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), size, &how)
        };
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::FullSizeContentView;
        // SAFETY: plain creation; it is not released when closed.
        let window = unsafe {
            let w = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                size,
                style,
                NSBackingStoreType::Buffered,
                false,
            );
            w.setReleasedWhenClosed(false);
            w
        };
        window.setTitle(ns_string!("PhitPup"));
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setTitlebarAppearsTransparent(true);
        window.setContentMinSize(NSSize::new(760.0, 480.0));
        window.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
        window.setContentView(Some(&page));
        window.center();
        Window {
            window,
            page,
            ready: Cell::new(false),
            go: RefCell::new(None),
            caret: RefCell::new(None),
        }
    }

    /// Shows the window on `page`.
    pub fn open(&self, page: &str) {
        *self.go.borrow_mut() = Some(page.into());
        // SAFETY: plain queries and loading a file of the app's own.
        unsafe {
            if self.page.URL().is_none() {
                let folder = NSBundle::mainBundle().resourceURL();
                let file = (folder.as_ref())
                    .and_then(|f| f.URLByAppendingPathComponent(ns_string!("index.html")));
                if let (Some(folder), Some(file)) = (folder, file) {
                    self.page
                        .loadFileURL_allowingReadAccessToURL(&file, &folder);
                }
            }
        }
        self.window.makeKeyAndOrderFront(None);
        #[allow(
            deprecated,
            reason = "the new way does not bring an app without a Dock icon"
        )]
        NSApplication::sharedApplication(self.window.mtm()).activateIgnoringOtherApps(true);
        self.refresh();
    }

    /// As [`crate::ax::place`], for the box in the window: Accessibility does
    /// not tell an app about its own page. `None`: another window is in use.
    pub fn place(&self, word: &str) -> Option<Option<Place>> {
        if !self.window.isKeyWindow() {
            return None;
        }
        let top = NSScreen::screens(self.window.mtm())
            .firstObject()
            .map_or(0.0, |s| s.frame().size.height);
        // The page fills the window, its title bar included.
        let frame = self.window.frame();
        Some(self.caret.borrow().as_ref().map(|(text, at)| Place {
            before: ax::before(text, word),
            word: Some(Rect {
                x: frame.origin.x + at.x,
                y: top - frame.origin.y - frame.size.height + at.y,
                ..*at
            }),
            field: None,
        }))
    }

    /// Tells the page how things are now.
    pub fn refresh(&self) {
        if !self.ready.get() {
            return;
        }
        let around = settings::Around {
            thai: ui::thai(),
            allowed: sys::allowed(),
            on: !app().state().paused,
            login: login().is_some_and(|l| l.on()),
            corrects: ui::macos_corrects(),
            page: self.go.take(),
            name: Some(name),
        };
        let config = app().state().config.clone();
        let js = format!("show({})", settings::state(&config, &around));
        // SAFETY: a script of our own; every text in it is quoted.
        unsafe {
            self.page
                .evaluateJavaScript_completionHandler(&NSString::from_str(&js), None);
        }
    }
}

/// The name people know an app by.
fn name(id: &str) -> String {
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(id))
        .and_then(|u| u.path())
        .map(|p| NSFileManager::defaultManager().displayNameAtPath(&p))
        .map_or_else(
            || id.to_string(),
            |n| n.to_string().trim_end_matches(".app").to_string(),
        )
}

fn open_url(url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// Turns PhitPup on or off until it is started again; `None`: the other way.
pub fn turn(on: Option<bool>) {
    {
        let mut s = app().state();
        s.paused = on.map_or(!s.paused, |on| !on);
        s.forget();
    }
    ui::offer_changed();
    ui::refresh();
}

/// The page asks for something: words between U+001F.
pub fn asked(text: &str) {
    let asked: Vec<&str> = text.split('\u{1f}').collect();
    match asked[..] {
        ["ready"] => {
            ui::with(|ui| ui.window.ready.set(true));
        }
        ["set", "power", v] => return turn(Some(v == "1")),
        ["set", "login", v] => {
            if let Some(login) = login() {
                login.set(v == "1");
            }
        }
        ["allow"] => {
            sys::ask_to_be_allowed();
            open_url(ACCESSIBILITY);
        }
        ["add"] => add_app(),
        ["web"] => open_url(SITE),
        ["keyboard"] => open_url(KEYBOARD),
        ["report"] => {
            let os = NSProcessInfo::processInfo().operatingSystemVersionString();
            let config = app().state().config.clone();
            let text = settings::report(&config, &format!("macOS {os}"));
            let board = NSPasteboard::generalPasteboard();
            board.clearContents();
            // SAFETY: a constant of AppKit.
            let kind = unsafe { NSPasteboardTypeString };
            board.setString_forType(&NSString::from_str(&text), kind);
            return;
        }
        ["caret", ref at @ ..] => {
            let caret = match at {
                [text, x, y, w, h] => (|| {
                    let n = |s: &str| s.parse().ok();
                    let at = Rect {
                        x: n(x)?,
                        y: n(y)?,
                        w: n(w)?,
                        h: n(h)?,
                    };
                    Some((text.to_string(), at))
                })(),
                _ => None,
            };
            ui::with(|ui| *ui.window.caret.borrow_mut() = caret);
            return;
        }
        ["close"] => {
            ui::with(|ui| ui.window.window.orderOut(None));
            return;
        }
        _ => {
            let mut s = app().state();
            if !settings::change(&mut s.config, &asked) {
                return;
            }
            s.forget();
            drop(s);
            ui::offer_changed();
            return ui::save();
        }
    }
    ui::refresh();
}

fn add_app() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(ns_string!("/Applications"))));
    panel.setAllowsMultipleSelection(false);
    if panel.runModal() != NSModalResponseOK {
        return;
    }
    let id = (panel.URLs().firstObject())
        .and_then(|u| NSBundle::bundleWithURL(&u))
        .and_then(|b| b.bundleIdentifier());
    if let Some(id) = id {
        apps::put(&mut app().state().config, &id.to_string(), Gate::Off);
        ui::save();
    }
}

/// macOS's own list of what opens at login (macOS 13 and later).
struct Login(Retained<AnyObject>);

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

fn login() -> Option<Login> {
    let class = AnyClass::get(c"SMAppService")?;
    // SAFETY: a class method without arguments that returns the service.
    let service: Option<Retained<AnyObject>> = unsafe { msg_send![class, mainAppService] };
    service.map(Login)
}

impl Login {
    fn on(&self) -> bool {
        const ENABLED: isize = 1;
        // SAFETY: a property of type NSInteger.
        let status: isize = unsafe { msg_send![&self.0, status] };
        status == ENABLED
    }

    fn set(&self, on: bool) {
        let error: *mut *mut AnyObject = std::ptr::null_mut();
        // SAFETY: both take where to put an error, which may be null.
        let done: bool = unsafe {
            if on {
                msg_send![&self.0, registerAndReturnError: error]
            } else {
                msg_send![&self.0, unregisterAndReturnError: error]
            }
        };
        if !done {
            eprintln!("[phitpup] macOS did not change what opens at login");
        }
    }
}
