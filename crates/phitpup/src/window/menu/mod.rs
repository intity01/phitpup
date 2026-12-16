//! The tray icon's right-click menu, drawn by hand in the settings window's
//! look (red pen on paper) instead of a native Win32 menu, so that it
//! follows the dark taskbar, uses the app's own Thai and Latin fonts and can
//! show each mode's key as part of the mode, not as a menu shortcut.

mod a11y;
mod paint;
mod popup;
mod screen;
#[cfg(test)]
pub(super) mod tests;

#[cfg(test)]
pub(crate) use paint::{Look, render};
pub(crate) use popup::show;
pub(crate) use screen::Anchor;

/// What a row does when chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Action,
    /// On or off, ticked when on.
    Check(bool),
    /// One of a group of which one is chosen.
    Radio(bool),
}

/// One choice in the menu.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    /// The tray's command number, returned when chosen.
    pub(crate) id: usize,
    pub(crate) label: String,
    pub(crate) kind: Kind,
    /// For a mode: the key that fixes a word in it.
    pub(crate) key: Option<String>,
    /// The default choice (what a left click on the icon does), in bold.
    pub(crate) strong: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum Entry {
    Item(Item),
    /// A thin line between groups.
    Line,
}

/// The whole menu.
#[derive(Clone, Debug, Default)]
pub(crate) struct Menu {
    pub(crate) entries: Vec<Entry>,
    /// For the name plate: grey icon and "Paused".
    pub(crate) paused: bool,
}

impl Menu {
    pub(crate) fn item(&self, i: usize) -> Option<&Item> {
        match self.entries.get(i) {
            Some(Entry::Item(item)) => Some(item),
            _ => None,
        }
    }

    /// The next choosable row after `from` going `step` (+1 or -1),
    /// wrapping round; the first (or last) when nothing is selected.
    pub(crate) fn next(&self, from: Option<usize>, step: isize) -> Option<usize> {
        let n = self.entries.len() as isize;
        if n == 0 {
            return None;
        }
        let mut i = match from {
            Some(i) => i as isize,
            None if step > 0 => -1,
            None => n,
        };
        for _ in 0..n {
            i = (i + step).rem_euclid(n);
            if self.item(i as usize).is_some() {
                return Some(i as usize);
            }
        }
        None
    }
}
