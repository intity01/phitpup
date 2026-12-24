//! The icon in the menu bar and its menu.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSButton, NSButtonType, NSCellImagePosition, NSColor,
    NSControlStateValueOff, NSControlStateValueOn, NSFont, NSImage, NSMenu, NSMenuItem,
    NSStatusBar, NSStatusItem, NSTextField, NSVariableStatusItemLength, NSView,
};
use objc2_foundation::{NSData, NSPoint, NSRect, NSSize, NSString, ns_string};
use phitpup_core::config::Mode;

use crate::host::Host;
use crate::keys::{Gate, app};
use crate::ui::{self, t};
use crate::{apps, sys};

/// A switch, on and off, in one colour with the knob cut out.
const SWITCH_ON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="36" height="20"><path fill-rule="evenodd" d="M10 0h16a10 10 0 0 1 0 20H10a10 10 0 0 1 0-20zM26 2a8 8 0 1 0 0 16a8 8 0 1 0 0-16z"/></svg>"#;
const SWITCH_OFF: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="36" height="20"><path fill-opacity=".4" fill-rule="evenodd" d="M10 0h16a10 10 0 0 1 0 20H10a10 10 0 0 1 0-20zM10 2a8 8 0 1 0 0 16a8 8 0 1 0 0-16z"/></svg>"#;
/// The mark alone, black on clear: macOS colours it to suit the menu bar.
const ICON: &[u8] = include_bytes!("../page/menu-icon.png");

const WIDTH: f64 = 264.0;

pub struct Menu {
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    host: Retained<Host>,
}

const MODES: [Mode; 3] = [Mode::Suggest, Mode::Auto, Mode::Manual];
/// Tags of the other items.
const THIS_APP: isize = 10;
const ALLOW: isize = 11;

/// An item of the menu was chosen.
pub fn chosen(tag: isize) {
    match tag {
        THIS_APP => {
            let id = ui::with(|ui| ui.front.borrow().id.clone()).unwrap_or_default();
            let mut s = app().state();
            let off = apps::is_off(&s.config, &id);
            apps::put(&mut s.config, &id, if off { Gate::On } else { Gate::Off });
        }
        ALLOW => {
            ui::with(|ui| ui.window.open("start"));
            return;
        }
        n => {
            if let Some(mode) = usize::try_from(n).ok().and_then(|n| MODES.get(n)) {
                let mut s = app().state();
                s.config.mode = *mode;
                s.forget();
            }
        }
    }
    ui::offer_changed();
    ui::save();
}

impl Menu {
    pub fn new(mtm: MainThreadMarker, host: &Retained<Host>) -> Menu {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(ICON));
        if let (Some(button), Some(image)) = (item.button(mtm), image) {
            image.setSize(NSSize::new(18.0, 18.0));
            image.setTemplate(true);
            image.setAccessibilityDescription(Some(ns_string!("PhitPup")));
            button.setImage(Some(&image));
        }
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(&**host)));
        item.setMenu(Some(&menu));
        let this = Menu {
            item,
            menu,
            host: host.clone(),
        };
        this.keys(mtm);
        this
    }

    /// Opens it as a click would; returns when it closes.
    pub fn open(&self) {
        if let Some(button) = self.item.button(self.menu.mtm()) {
            // SAFETY: no sender.
            unsafe { button.performClick(None) };
        }
    }

    /// The keys that work in the window, which has no menu bar of its own.
    fn keys(&self, mtm: MainThreadMarker) {
        let bar = NSMenu::new(mtm);
        let top = NSMenuItem::new(mtm);
        let menu = NSMenu::new(mtm);
        for (title, act, key) in [
            ("Settings", sel!(settings:), ","),
            ("Undo", sel!(undo:), "z"),
            ("Cut", sel!(cut:), "x"),
            ("Copy", sel!(copy:), "c"),
            ("Paste", sel!(paste:), "v"),
            ("Select All", sel!(selectAll:), "a"),
            ("Close", sel!(performClose:), "w"),
            ("Quit", sel!(terminate:), "q"),
        ] {
            let item = self.make(title, Some(act), key);
            if title == "Settings" {
                self.to_host(&item);
            }
            menu.addItem(&item);
        }
        top.setSubmenu(Some(&menu));
        bar.addItem(&top);
        NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
    }

    fn make(&self, title: &str, act: Option<Sel>, key: &str) -> Retained<NSMenuItem> {
        // SAFETY: each selector takes the sender, or nothing answers it.
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.menu.mtm()),
                &NSString::from_str(title),
                act,
                &NSString::from_str(key),
            )
        }
    }

    fn to_host(&self, item: &NSMenuItem) {
        let host: &AnyObject = &self.host;
        // SAFETY: the host lives as long as the program.
        unsafe { item.setTarget(Some(host)) };
    }

    fn add(&self, title: &str, tag: isize, on: bool) {
        let item = self.make(title, Some(sel!(chosen:)), "");
        self.to_host(&item);
        item.setTag(tag);
        item.setState(if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        self.menu.addItem(&item);
    }

    fn line(&self) {
        self.menu
            .addItem(&NSMenuItem::separatorItem(self.menu.mtm()));
    }

    /// The first row: whether it is on, with a switch.
    fn power(&self, on: bool) -> Retained<NSMenuItem> {
        let mtm = self.menu.mtm();
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let row = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, WIDTH, 34.0));
        let title = t2(on);
        let label = NSTextField::labelWithString(&NSString::from_str(title), mtm);
        label.setFont(Some(&NSFont::boldSystemFontOfSize(13.0)));
        label.setTextColor(Some(&NSColor::labelColor()));
        label.setFrame(rect(14.0, 8.0, WIDTH - 80.0, 18.0));
        // Not macOS's own switch: in a menu that one is grey when on.
        let switch = NSButton::new(mtm);
        switch.setButtonType(NSButtonType::Toggle);
        switch.setBordered(false);
        switch.setImagePosition(NSCellImagePosition::ImageOnly);
        switch.setImage(picture(SWITCH_OFF).as_deref());
        switch.setAlternateImage(picture(SWITCH_ON).as_deref());
        switch.setContentTintColor(Some(&NSColor::labelColor()));
        switch.setFrame(rect(WIDTH - 36.0 - 14.0, 7.0, 36.0, 20.0));
        switch.setState(if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        NSAccessibility::setAccessibilityLabel(&*switch, Some(ns_string!("PhitPup")));
        let host: &AnyObject = &self.host;
        // SAFETY: the host lives as long as the program and has the method.
        unsafe {
            switch.setTarget(Some(host));
            switch.setAction(Some(sel!(power:)));
        }
        row.addSubview(&label);
        row.addSubview(&switch);
        let item = self.make(title, None, "");
        item.setView(Some(&row));
        item
    }

    /// Shows how things are now.
    pub fn refresh(&self) {
        let mtm = self.menu.mtm();
        let (on, mode, config) = {
            let s = app().state();
            (!s.paused, s.config.mode, s.config.clone())
        };
        let allowed = sys::allowed();
        if let Some(button) = self.item.button(mtm) {
            button.setAppearsDisabled(!on || !allowed);
        }
        self.menu.removeAllItems();
        if allowed {
            self.menu.addItem(&self.power(on));
        } else {
            self.add(t("ต้องอนุญาตก่อน…", "Needs your permission…"), ALLOW, false);
        }
        self.line();
        let when = self.make(t("แก้ตอนไหน", "When to fix"), None, "");
        when.setEnabled(false);
        self.menu.addItem(&when);
        for (i, m) in MODES.iter().enumerate() {
            let title = match m {
                Mode::Suggest => t("เสนอให้ก่อน", "Offer it first"),
                Mode::Auto => t("แก้ให้เลย", "Fix it for me"),
                Mode::Manual => t("เฉพาะตอนฉันกด", "Only when I ask"),
            };
            self.add(title, i as isize, *m == mode);
        }
        self.line();
        let front = ui::with(|ui| ui.front.borrow().clone()).unwrap_or_default();
        if !front.id.is_empty() {
            let off = apps::is_off(&config, &front.id);
            let title = if off {
                format!("{}{}", t("เปิดในแอป ", "Turn on in "), front.name)
            } else {
                format!("{}{}", t("ปิดในแอป ", "Turn off in "), front.name)
            };
            self.add(&title, THIS_APP, false);
        }
        let settings = self.make(t("ตั้งค่า…", "Settings…"), Some(sel!(settings:)), ",");
        self.to_host(&settings);
        self.menu.addItem(&settings);
        self.line();
        self.menu
            .addItem(&self.make(t("ออก", "Quit"), Some(sel!(terminate:)), "q"));
    }
}

/// A drawing macOS colours to suit the menu.
fn picture(svg: &str) -> Option<Retained<NSImage>> {
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(svg.as_bytes()))?;
    image.setTemplate(true);
    Some(image)
}

fn t2(on: bool) -> &'static str {
    if on {
        t("ผิดปุ๊บเปิดอยู่", "PhitPup is on")
    } else {
        t("ผิดปุ๊บปิดอยู่", "PhitPup is off")
    }
}
