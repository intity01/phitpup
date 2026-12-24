//! The object macOS calls: the app starting and being opened again, another
//! app coming to the front, menu items, and the page in the window.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSMenu, NSMenuDelegate, NSMenuItem, NSWindowDelegate,
    NSWorkspace, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol, NSString};
use objc2_web_kit::{WKScriptMessage, WKScriptMessageHandler, WKUserContentController};

use crate::{ui, window};

define_class!(
    // SAFETY: NSObject may be subclassed, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PhitPupHost"]
    pub struct Host;

    unsafe impl NSObjectProtocol for Host {}

    unsafe impl NSApplicationDelegate for Host {
        /// Opened again while it runs: show the settings.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _app: &NSApplication, _visible: bool) -> bool {
            ui::with(|ui| ui.window.open("fix"));
            false
        }
    }

    unsafe impl NSMenuDelegate for Host {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_opens(&self, _menu: &NSMenu) {
            ui::with(|ui| ui.menu.refresh());
        }
    }

    unsafe impl NSWindowDelegate for Host {}

    unsafe impl WKScriptMessageHandler for Host {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn page_says(&self, _from: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: plain query, on the main thread.
            let body = unsafe { message.body() };
            if let Ok(text) = body.downcast::<NSString>() {
                window::asked(&text.to_string());
            }
        }
    }

    impl Host {
        #[unsafe(method(frontChanged:))]
        fn front_changed(&self, _note: &NSNotification) {
            ui::front_changed();
        }

        #[unsafe(method(settings:))]
        fn settings(&self, _from: Option<&AnyObject>) {
            ui::with(|ui| ui.window.open("fix"));
        }

        #[unsafe(method(power:))]
        fn power(&self, _from: Option<&AnyObject>) {
            window::turn(None);
        }

        /// What the item does is in its tag; see the menu.
        #[unsafe(method(chosen:))]
        fn chosen(&self, item: &NSMenuItem) {
            crate::menu::chosen(item.tag());
        }
    }
);

impl Host {
    pub fn new(mtm: MainThreadMarker) -> Retained<Host> {
        let this = Host::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's own initialiser.
        unsafe { msg_send![super(this), init] }
    }

    /// Has macOS call it from now on. It must live as long as the program.
    pub fn serve(&self, app: &NSApplication) {
        app.setDelegate(Some(ProtocolObject::from_ref(self)));
        // SAFETY: the method takes the notification, as declared above.
        unsafe {
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .addObserver_selector_name_object(
                    self,
                    sel!(frontChanged:),
                    Some(NSWorkspaceDidActivateApplicationNotification),
                    None,
                );
        }
    }
}
