//! The scenes recorded for the promo videos, step by step.
//!
//! Text is written as it is meant ("สวัสดี"), not as keys: the driver types
//! the keys that make it on its own layout (Kedmanee for Thai, US for
//! English), and the layout that is on at that moment decides what appears.
//! So `Keys("สวัสดี")` with the US layout on types `l;ylfu`, the slip.

/// A keyboard layout to switch the window to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Us,
    Thai,
}

/// A key press the scene makes on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Tab,
    Space,
    Enter,
    /// Shift+Backspace, PhitPup's hotkey.
    Hotkey,
    /// Caps Lock, on or off.
    Caps,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Layout(Board),
    /// Types the keys of this text at a person's pace.
    Keys(&'static str),
    /// PhitPup's bubble must show, offering this word.
    Offer(&'static str),
    /// PhitPup's "fixed" stamp must show (auto mode).
    Stamp,
    Press(Press),
    /// Waits, so a viewer can read what is on screen.
    Hold(u64),
    /// Clicks PhitPup's tray icon, opening its menu.
    Tray,
    /// Moves the pointer onto row `n` (from 0) of the open tray menu.
    MenuRow(usize),
    /// Clicks where the pointer is.
    Click,
}

/// Where the scene types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Notepad,
    /// A page of ours (`promo/preview/pages/<name>.html`) in an Edge app window.
    Page(&'static str),
    /// The address bar of a new Edge window.
    AddressBar,
    /// No window: the tray menu and the settings window.
    Desktop,
}

#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub name: &'static str,
    pub target: Target,
    /// PhitPup's `mode` for this scene: "suggest" or "auto".
    pub mode: &'static str,
    pub steps: &'static [Step],
    /// The whole text in the field at the end, read back to prove the fixes.
    /// Empty for scenes with no field.
    pub text: &'static str,
}

use Board::*;
use Step::*;

pub const SCENES: &[Scene] = &[
    Scene {
        name: "notepad",
        target: Target::Notepad,
        mode: "suggest",
        steps: &[
            Layout(Us),
            Hold(1200),
            Keys("สวัสดี"),
            Offer("สวัสดี"),
            Hold(900),
            Press(Press::Tab),
            Keys("ครับ"),
            Press(Press::Enter),
            Keys("พรุ่งนี้มี "),
            Keys("call"),
            Offer("call"),
            Hold(900),
            Press(Press::Tab),
            Keys(" 10 am"),
            Hold(1500),
        ],
        text: "สวัสดีครับ\r\nพรุ่งนี้มี call 10 am",
    },
    Scene {
        name: "search",
        target: Target::AddressBar,
        mode: "suggest",
        steps: &[
            Layout(Thai),
            Hold(1200),
            Keys("weather"),
            Offer("weather"),
            Hold(900),
            Press(Press::Tab),
            Keys(" bangkok"),
            Hold(1500),
        ],
        text: "weather bangkok",
    },
    Scene {
        name: "chat",
        target: Target::Page("chat"),
        mode: "suggest",
        steps: &[
            Layout(Us),
            Hold(1500),
            Keys("ได้เลย"),
            Offer("ได้เลย"),
            Hold(900),
            Press(Press::Tab),
            Keys(" เดี๋ยวโทรหา"),
            Hold(1500),
        ],
        text: "ได้เลย เดี๋ยวโทรหา",
    },
    Scene {
        name: "hotkey",
        target: Target::Notepad,
        mode: "suggest",
        steps: &[
            Layout(Us),
            Hold(1200),
            Keys("สวัสดี วันนี้ว่างไหม"),
            Hold(1200),
            Press(Press::Hotkey),
            Hold(1100),
            Press(Press::Hotkey),
            Hold(2000),
        ],
        text: "สวัสดี วันนี้ว่างไหม",
    },
    Scene {
        name: "tray",
        target: Target::Desktop,
        mode: "suggest",
        steps: &[
            Hold(1200),
            Tray,
            Hold(1500),
            MenuRow(2),
            Hold(900),
            MenuRow(0),
            Hold(700),
            Click,
            Hold(3000),
        ],
        text: "",
    },
    Scene {
        name: "auto",
        target: Target::Notepad,
        mode: "auto",
        steps: &[
            Layout(Us),
            Hold(1200),
            Keys("สวัสดี"),
            Press(Press::Space),
            Stamp,
            Keys("ครับ"),
            Hold(1800),
        ],
        text: "สวัสดี ครับ",
    },
    Scene {
        name: "order",
        target: Target::Notepad,
        mode: "suggest",
        steps: &[
            Layout(Thai),
            Hold(1200),
            Keys("เเผนงาน"),
            Offer("แผนงาน"),
            Hold(900),
            Press(Press::Tab),
            Keys(" ปีหน้า"),
            Hold(1500),
        ],
        text: "แผนงาน ปีหน้า",
    },
    Scene {
        name: "caps",
        target: Target::Notepad,
        mode: "suggest",
        steps: &[
            Layout(Us),
            Press(Press::Caps),
            Hold(1200),
            Keys("Hello"),
            Offer("Hello"),
            Hold(900),
            Press(Press::Tab),
            Press(Press::Caps),
            Keys(" the the"),
            Offer("the"),
            Hold(900),
            Press(Press::Tab),
            Hold(1500),
        ],
        text: "Hello the",
    },
];

#[cfg(windows)]
pub fn find(name: &str) -> Option<&'static Scene> {
    SCENES.iter().find(|s| s.name == name)
}
