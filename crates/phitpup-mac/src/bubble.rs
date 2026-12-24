//! The bubble under the word: the fix it offers, and the keys that answer.
//! It never takes the focus or the mouse from the app being typed in.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBezierPath, NSColor, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSPanel, NSPopUpMenuWindowLevel, NSScreen, NSStringDrawing,
    NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSAttributedStringKey, NSDictionary, NSPoint, NSRect, NSSize, NSString};

use crate::ax::Rect;

/// What the panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// The language it goes on in: "TH" or "EN".
    pub tag: &'static str,
    pub word: String,
    /// Key and what it does.
    pub keys: Vec<(&'static str, &'static str)>,
    /// A wavy line under the word instead.
    pub line: bool,
}

const PAD: f64 = 14.0;
const GAP: f64 = 12.0;
const HEIGHT: f64 = 46.0;
const LINE: f64 = 6.0;

struct Colors {
    card: Retained<NSColor>,
    line: Retained<NSColor>,
    edge: Retained<NSColor>,
    ink: Retained<NSColor>,
    sub: Retained<NSColor>,
    pen: Retained<NSColor>,
}

fn rgb(hex: u32) -> Retained<NSColor> {
    let part = |shift: u32| f64::from(hex >> shift & 0xFF) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(16), part(8), part(0), 1.0)
}

impl Colors {
    /// As in the settings page.
    fn now(mtm: MainThreadMarker) -> Colors {
        let look = NSApplication::sharedApplication(mtm).effectiveAppearance();
        let [card, line, edge, ink, sub, pen] = if look.name().to_string().contains("Dark") {
            [0x2b2723, 0x3d3731, 0x6d645a, 0xf4eee4, 0xb5aca0, 0xff7a52]
        } else {
            [0xfffdf9, 0xe2d9cb, 0xa89d8d, 0x1e1b18, 0x625b52, 0xc22f0d]
        }
        .map(rgb);
        Colors {
            card,
            line,
            edge,
            ink,
            sub,
            pen,
        }
    }
}

/// A piece of text in one font and colour.
struct Text {
    text: Retained<NSString>,
    look: Retained<NSDictionary<NSAttributedStringKey, AnyObject>>,
    size: NSSize,
}

impl Text {
    fn new(text: &str, font: &NSFont, color: &NSColor) -> Text {
        // SAFETY: the two names are constants of AppKit.
        let names = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
        let look = NSDictionary::from_slices::<NSAttributedStringKey>(
            &names,
            &[font.as_ref(), color.as_ref()],
        );
        let text = NSString::from_str(text);
        // SAFETY: a font and a colour, as the names say.
        let size = unsafe { text.sizeWithAttributes(Some(&look)) };
        Text { text, look, size }
    }

    /// Draws it with its middle at `middle`; returns where it ends.
    fn draw(&self, x: f64, middle: f64) -> f64 {
        let at = NSPoint::new(x, middle - self.size.height / 2.0);
        // SAFETY: as in `new`.
        unsafe { self.text.drawAtPoint_withAttributes(at, Some(&self.look)) };
        x + self.size.width
    }
}

fn mali(size: f64) -> Retained<NSFont> {
    NSFont::fontWithName_size(&NSString::from_str("Mali-SemiBold"), size)
        .unwrap_or_else(|| NSFont::boldSystemFontOfSize(size))
}

fn round(x: f64, w: f64, h: f64, r: f64) -> Retained<NSBezierPath> {
    let rect = NSRect::new(NSPoint::new(x, (HEIGHT - h) / 2.0), NSSize::new(w, h));
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, r, r)
}

/// Lays the bubble out from left to right, drawing if asked; returns its width.
fn lay_out(shown: &Shown, c: &Colors, draw: bool) -> f64 {
    let middle = HEIGHT / 2.0;
    let mut x = PAD;
    let tag = Text::new(shown.tag, &NSFont::boldSystemFontOfSize(12.0), &c.card);
    if draw {
        c.pen.setFill();
        round(x, tag.size.width + 18.0, 21.0, 10.5).fill();
        tag.draw(x + 9.0, middle);
    }
    x += tag.size.width + 18.0 + GAP;
    let word = Text::new(&shown.word, &mali(21.0), &c.pen);
    if draw {
        word.draw(x, middle);
    }
    x += word.size.width;
    let small = NSFont::systemFontOfSize(13.0);
    for (key, does) in &shown.keys {
        x += GAP;
        let key = Text::new(key, &small, &c.ink);
        let does = Text::new(does, &small, &c.sub);
        let cap = key.size.width + 14.0;
        if draw {
            c.edge.setStroke();
            round(x + 0.5, cap - 1.0, 22.0, 5.0).stroke();
            key.draw(x + 7.0, middle);
            does.draw(x + cap + 6.0, middle);
        }
        x += cap + 6.0 + does.size.width;
    }
    x + PAD
}

fn wave(width: f64, c: &Colors) {
    let path = NSBezierPath::bezierPath();
    path.setLineWidth(1.6);
    path.moveToPoint(NSPoint::new(1.0, LINE / 2.0));
    let mut x = 1.0;
    let mut up = true;
    while x + 3.0 <= width {
        x += 3.0;
        path.lineToPoint(NSPoint::new(x, if up { 1.0 } else { LINE - 1.0 }));
        up = !up;
    }
    c.pen.setStroke();
    path.stroke();
}

define_class!(
    // SAFETY: NSView may be subclassed, and there is no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "PhitPupBubble"]
    #[ivars = RefCell<Shown>]
    struct Drawing;

    impl Drawing {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw(&self, _dirty: NSRect) {
            let c = Colors::now(self.mtm());
            let shown = self.ivars().borrow();
            let all = self.bounds();
            if shown.line {
                return wave(all.size.width, &c);
            }
            let card = NSRect::new(
                NSPoint::new(0.5, 0.5),
                NSSize::new(all.size.width - 1.0, all.size.height - 1.0),
            );
            let card = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(card, 12.0, 12.0);
            c.card.setFill();
            card.fill();
            c.line.setStroke();
            card.stroke();
            lay_out(&shown, &c, true);
        }
    }
);

pub struct Bubble {
    panel: Retained<NSPanel>,
    view: Retained<Drawing>,
}

impl Bubble {
    pub fn new(mtm: MainThreadMarker) -> Bubble {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            NSRect::ZERO,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        let view = Drawing::alloc(mtm).set_ivars(RefCell::default());
        // SAFETY: NSView's own initialiser.
        let view: Retained<Drawing> =
            unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO] };
        // SAFETY: the panel is kept for the life of the program.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setContentView(Some(&view));
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setLevel(NSPopUpMenuWindowLevel);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        Bubble { panel, view }
    }

    pub fn hide(&self) {
        self.panel.orderOut(None);
    }

    /// Shows it by `word`, which is on the screen there: under it, or above
    /// if asked or if there is no room under it.
    pub fn show(&self, shown: Shown, word: Rect, above: bool) {
        let mtm = self.panel.mtm();
        let screens = NSScreen::screens(mtm);
        // Accessibility counts down from the top of the first screen,
        // windows up from its bottom.
        let Some(first) = screens.firstObject() else {
            return;
        };
        let top = first.frame().size.height;
        let (left, over, under) = (word.x, top - word.y, top - word.y - word.h);
        let inside = |s: &NSRect| {
            (s.origin.x..s.origin.x + s.size.width).contains(&left)
                && (s.origin.y..s.origin.y + s.size.height).contains(&under)
        };
        let room = (screens.iter())
            .find(|s| inside(&s.frame()))
            .unwrap_or(first)
            .visibleFrame();
        let line = shown.line;
        let size = if line {
            NSSize::new(word.w.max(12.0), LINE)
        } else {
            NSSize::new(lay_out(&shown, &Colors::now(mtm), false).ceil(), HEIGHT)
        };
        let low = under - size.height - 6.0;
        let y = if line {
            under - LINE / 2.0
        } else if above || low < room.origin.y {
            over + 6.0
        } else {
            low
        };
        let right = room.origin.x + room.size.width - size.width - 8.0;
        let x = if line {
            left
        } else {
            left.min(right).max(room.origin.x + 8.0)
        };
        *self.view.ivars().borrow_mut() = shown;
        self.panel.setHasShadow(!line);
        self.panel
            .setFrame_display(NSRect::new(NSPoint::new(x, y), size), true);
        self.view.setNeedsDisplay(true);
        self.panel.orderFrontRegardless();
        self.panel.invalidateShadow();
    }
}
