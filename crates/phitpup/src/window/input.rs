use phitpup_core::config::{self, Config, Mode};
use phitpup_core::hotkey::{self, Hotkey, VK_ESCAPE};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL,
    VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow,
    GetWindowLongPtrW, GetWindowTextLengthW, IsWindowVisible, MF_GRAYED, MF_STRING, PostMessageW,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenu, WM_NULL, WS_EX_TOOLWINDOW,
};

use super::pages::{config as load_config, detector, edit, editors, programs};
use super::render::invalidate;
use super::theme::{H, MAX_WORD, R};
use super::{Hit, Page, Which, relabel, with};
use crate::i18n::t;
use crate::wide::wide;
use crate::{clipboard, context, settings, tray, update};

pub(super) fn click(hwnd: HWND, hit: Option<Hit>) {
    with(|w| {
        w.focus = matches!(hit, Some(Hit::Input | Hit::AddWord | Hit::TryIt));
        w.asking = matches!(hit, Some(Hit::AskForget));
        w.caret_on = true;
        if !matches!(hit, Some(Hit::Change(_))) {
            w.capture = None;
        }
        if !matches!(hit, Some(Hit::AddWord)) {
            w.note = None;
        }
    });
    let Some(hit) = hit else {
        invalidate(hwnd);
        return;
    };
    match hit {
        Hit::Nav(page) => {
            with(|w| {
                w.page = page;
                w.scroll = 0.0;
                w.focus = page == Page::Start;
            });
        }
        Hit::On => tray::toggle_pause(),
        Hit::Mode(mode) => edit(|c| c.mode = mode),
        Hit::Language(language) => {
            edit(|c| c.language = language);
            relabel();
        }
        Hit::Underline => edit(|c| c.underline = !c.underline),
        Hit::Spelling => edit(|c| c.spelling = !c.spelling),
        Hit::Typos => edit(|c| c.typos = !c.typos),
        Hit::Slips => edit(|c| c.slips = !c.slips),
        Hit::BubbleAbove => edit(|c| c.bubble_above = !c.bubble_above),
        Hit::ShowLanguage => edit(|c| c.show_language = !c.show_language),
        Hit::SwitchMidword => edit(|c| c.switch_midword = !c.switch_midword),
        Hit::DoubleShift => edit(|c| c.double_shift = !c.double_shift),
        Hit::Startup => settings::toggle_start_with_windows(),
        Hit::Fullscreen => edit(|c| c.off_in_fullscreen = !c.off_in_fullscreen),
        Hit::OpenFile => settings::open_file(),
        // phitpup-update.exe or the Microsoft Store does the checking:
        // PhitPup has no networking code.
        Hit::Updates => update::click(hwnd),
        Hit::Report => crate::report::copy_and_open(hwnd),
        Hit::Rate => settings::open(crate::store::REVIEW),
        Hit::Remind => edit(|c| c.remind_updates = !c.remind_updates),
        Hit::AddProgram => add_program(hwnd),
        Hit::EditorBubble(i) => edit(|c| {
            if let Some(name) = editors(c).get(i).cloned() {
                if c.bubble_apps.contains(&name) {
                    c.bubble_apps.retain(|a| *a != name);
                } else {
                    c.bubble_apps.push(name);
                }
            }
        }),
        Hit::Kind(i, off) => edit(|c| {
            let mut list = programs(c);
            if let Some(item) = list.get_mut(i) {
                item.1 = off;
            }
            set_programs(c, list);
        }),
        Hit::RemoveProgram(i) => edit(|c| {
            let mut list = programs(c);
            if i < list.len() {
                list.remove(i);
            }
            set_programs(c, list);
        }),
        Hit::Input => {}
        Hit::AddWord => add_word(),
        Hit::Learn => edit(|c| {
            c.learn = !c.learn;
            if !c.learn {
                c.dismissed_words.clear();
            }
        }),
        Hit::RemoveLearned(i) => edit(|c| {
            if i < c.learned_words.len() {
                c.learned_words.remove(i);
            }
        }),
        Hit::LearnAuto => edit(|c| c.set_learn_auto(!c.learn_auto)),
        Hit::LearnOwn => edit(|c| c.set_learn_own(!c.learn_own)),
        Hit::RemoveAuto(i) => edit(|c| {
            if i < c.auto_words.len() {
                c.auto_words.remove(i);
            }
        }),
        Hit::RemoveOwn(i) => edit(|c| {
            if i < c.own_words.len() {
                c.own_words.remove(i);
            }
        }),
        Hit::RemoveCount(i) => edit(|c| {
            if let Some((word, what, _)) = c.counting().get(i) {
                c.forget_count(word, *what);
            }
        }),
        Hit::AskForget | Hit::Keep => {}
        Hit::Forget => edit(Config::forget_words),
        Hit::RemoveWord(i) => edit(|c| {
            if i < c.ignore_words.len() {
                c.ignore_words.remove(i);
            }
        }),
        Hit::Change(which) => {
            with(|w| {
                w.capture = if w.capture == Some(which) {
                    None
                } else {
                    Some(which)
                };
                w.note = None;
            });
        }
        Hit::ResetKeys => edit(|c| (c.hotkey, c.accept_key) = (Hotkey::FIX, Hotkey::ACCEPT)),
        Hit::TryIt => {
            let c = load_config();
            with(|w| w.trial.example(detector(), &c));
        }
        Hit::GraveSwitch => crate::switch_key::set_grave(!crate::switch_key::grave()),
    }
    invalidate(hwnd);
}

fn set_programs(c: &mut Config, list: Vec<(String, bool)>) {
    c.off_apps = list.iter().filter(|p| p.1).map(|p| p.0.clone()).collect();
    c.quiet_apps = list.into_iter().filter(|p| !p.1).map(|p| p.0).collect();
}

fn add_word() {
    let Some(draft) = with(|w| std::mem::take(&mut w.draft)) else {
        return;
    };
    let word = draft.trim().to_lowercase();
    let c = load_config();
    let note = if word.is_empty() {
        Some(t("Type a word first.").to_string())
    } else if word.contains(char::is_whitespace) {
        Some(t("One word at a time, without spaces.").to_string())
    } else if !config::storable(&word) {
        Some(t("Quotes and backslashes can't be saved.").to_string())
    } else if c.ignore_words.contains(&word) {
        Some(t("\u{201C}{word}\u{201D} is already in the list.").replace("{word}", &word))
    } else {
        None
    };
    match note {
        Some(note) => {
            with(|w| {
                w.note = Some(note);
                w.draft = draft;
            });
        }
        None => {
            edit(|c| {
                c.ignore(&word);
            });
            with(|w| w.note = None);
        }
    }
}

fn add_program(hwnd: HWND) {
    let Some((r, s)) = with(|w| {
        let r = w.hits.iter().find(|(_, h)| *h == Hit::AddProgram)?.0;
        Some((r, w.scale()))
    })
    .flatten() else {
        return;
    };
    let c = load_config();
    let listed: Vec<String> = programs(&c).into_iter().map(|p| p.0).collect();
    let names: Vec<String> = running_programs()
        .into_iter()
        .filter(|n| !listed.contains(n))
        .collect();
    // SAFETY: the menu is built, shown and destroyed here; strings are
    // NUL-terminated and copied by AppendMenu.
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if names.is_empty() {
            AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                wide(t("No other programs are open")).as_ptr(),
            );
        }
        for (i, n) in names.iter().enumerate() {
            AppendMenuW(menu, MF_STRING, i + 1, wide(n).as_ptr());
        }
        let mut pt = POINT {
            x: (r.x * s).round() as i32,
            y: ((r.y + r.h + 4.0) * s).round() as i32,
        };
        ClientToScreen(hwnd, &mut pt);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        cmd as usize
    };
    if let Some(name) = cmd.checked_sub(1).and_then(|i| names.get(i)) {
        edit(|c| c.off_apps.push(name.clone()));
    }
}

/// Exe names of programs with a window on the taskbar, sorted, without
/// PhitPup itself and Windows' own hosts.
fn running_programs() -> Vec<String> {
    const SKIP: &[&str] = &[
        "applicationframehost.exe",
        "explorer.exe",
        "searchhost.exe",
        "shellexperiencehost.exe",
        "startmenuexperiencehost.exe",
        "textinputhost.exe",
        "systemsettings.exe",
    ];
    unsafe extern "system" fn each(hwnd: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the Vec passed to EnumWindows below; the rest are
        // plain queries.
        unsafe {
            let shown = IsWindowVisible(hwnd) != 0
                && GetWindow(hwnd, GW_OWNER).is_null()
                && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
                && GetWindowTextLengthW(hwnd) > 0;
            if shown {
                (*(list as *mut Vec<HWND>)).push(hwnd);
            }
        }
        1
    }
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call.
    unsafe { EnumWindows(Some(each), &mut windows as *mut Vec<HWND> as LPARAM) };
    let own = context::exe_of_process(std::process::id());
    let mut names: Vec<String> = windows
        .into_iter()
        .map(context::exe_of)
        .filter(|n| !n.is_empty() && *n != own && !SKIP.contains(&n.as_str()))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Takes the pressed key as the new shortcut. Returns false to let Windows
/// handle the key.
/// Tab and Shift+Tab move a focus ring through everything that can be
/// clicked (the pages first), Enter or Space click it, Esc hides the ring.
/// `typing` is true while the Words box takes the keys.
fn navigate(hwnd: HWND, vk: u16, typing: bool) -> bool {
    // SAFETY: plain key-state query for this thread's input.
    let shift = unsafe { GetKeyState(VK_SHIFT.into()) < 0 };
    match vk {
        VK_TAB => {
            with(|w| {
                let mut order: Vec<(R, Hit)> = Vec::new();
                let nav = w.hits.iter().filter(|(_, h)| matches!(h, Hit::Nav(_)));
                let rest = w.hits.iter().filter(|(_, h)| !matches!(h, Hit::Nav(_)));
                for &(r, h) in nav.chain(rest) {
                    if !order.iter().any(|&(_, o)| o == h) {
                        order.push((r, h));
                    }
                }
                let n = order.len();
                if n == 0 {
                    return;
                }
                let at = w.kb.and_then(|k| order.iter().position(|&(_, h)| h == k));
                let next = match (at, shift) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                let (r, h) = order[next];
                w.kb = Some(h);
                w.focus = h == Hit::Input;
                // Bring it into view; the pages in the sidebar never scroll.
                if !matches!(h, Hit::Nav(_)) {
                    if r.y < 16.0 {
                        w.scroll = (w.scroll - (16.0 - r.y)).max(0.0);
                    } else if r.y + r.h > H - 16.0 {
                        w.scroll = (w.scroll + r.y + r.h - (H - 16.0)).min(w.max_scroll);
                    }
                }
            });
            invalidate(hwnd);
            true
        }
        VK_RETURN | VK_SPACE if !typing => match with(|w| w.kb).flatten() {
            Some(h) => {
                click(hwnd, Some(h));
                with(|w| w.kb = Some(h));
                invalidate(hwnd);
                true
            }
            None => false,
        },
        VK_ESCAPE if with(|w| w.kb.take()).flatten().is_some() => {
            invalidate(hwnd);
            true
        }
        _ => false,
    }
}

/// The keys that fix, in the line on the How to use page. False if `key` is
/// not one of them there now.
fn try_key(key: Hotkey) -> bool {
    let c = load_config();
    let lang = with(|w| {
        if w.page != Page::Start {
            return None;
        }
        let offered = c.mode != Mode::Manual && w.trial.offer().is_some();
        let lang = if key == c.hotkey {
            w.trial.hotkey(detector())
        } else if key == c.accept_key && offered {
            w.trial.take()
        } else if key == Hotkey::new(false, false, false, VK_ESCAPE) && offered {
            w.trial.leave();
            None
        } else {
            return None;
        };
        w.eat = true;
        Some(lang)
    })
    .flatten();
    if let Some(Some(lang)) = lang {
        crate::app::switch_to(lang);
    }
    lang.is_some()
}

pub(super) fn key_down(hwnd: HWND, vk: u16) -> bool {
    let Some((capture, focus)) = with(|w| {
        w.eat = false;
        (w.capture, w.typing())
    }) else {
        return false;
    };
    // SAFETY: plain key-state queries for this thread's input.
    let held = |k: u16| unsafe { GetKeyState(k.into()) < 0 };
    let key = Hotkey::new(held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU), vk);
    if capture.is_none() && focus && try_key(key) {
        invalidate(hwnd);
        return true;
    }
    let Some(which) = capture else {
        if focus && vk == VK_ESCAPE {
            with(|w| w.focus = false);
            invalidate(hwnd);
            return true;
        }
        return navigate(hwnd, vk, focus);
    };
    let modifier = [
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ];
    if modifier.contains(&vk) {
        return true;
    }
    let c = load_config();
    let other = match which {
        Which::Fix => c.accept_key,
        Which::Accept => c.hotkey,
    };
    let note = if key == Hotkey::new(false, false, false, VK_ESCAPE) {
        with(|w| w.capture = None);
        None
    } else if held(VK_LWIN) || held(VK_RWIN) {
        Some(t("Shortcuts with the Windows key belong to Windows.").to_string())
    } else if !hotkey::is_main_key(vk) {
        Some(t("That key can't be used. Try a letter, F-key, Space, Tab or Backspace.").to_string())
    } else if let Some(problem) = key.problem() {
        Some(t(problem).to_string())
    } else if key == other {
        Some(t("{key} is already used for the other shortcut.").replace("{key}", &key.label()))
    } else {
        edit(|c| match which {
            Which::Fix => c.hotkey = key,
            Which::Accept => c.accept_key = key,
        });
        with(|w| w.capture = None);
        None
    };
    with(|w| w.note = note);
    invalidate(hwnd);
    true
}

/// Typing into the line on the page.
pub(super) fn char_typed(hwnd: HWND, ch: u32) {
    let page = with(|w| {
        let eaten = std::mem::take(&mut w.eat);
        (w.typing() && w.capture.is_none() && !eaten).then_some(w.page)
    });
    let Some(page) = page.flatten() else {
        return;
    };
    if page == Page::Start {
        let c = load_config();
        let lang = with(|w| {
            w.caret_on = true;
            match char::from_u32(ch) {
                Some('\u{8}') => w.trial.backspace(detector(), &c),
                Some(ch) if !ch.is_control() => return w.trial.typed(ch, detector(), &c),
                _ => {}
            }
            None
        });
        if let Some(Some(lang)) = lang {
            crate::app::switch_to(lang);
        }
        invalidate(hwnd);
        return;
    }
    match ch {
        0x08 => {
            with(|w| w.draft.pop());
        }
        0x0D => add_word(),
        0x16 => {
            let pasted = clipboard::text(hwnd).unwrap_or_default();
            let word: String = pasted.lines().next().unwrap_or("").trim().into();
            with(|w| {
                w.draft.push_str(&word);
                w.draft = w.draft.chars().take(MAX_WORD).collect();
            });
        }
        _ => {
            if let Some(c) = char::from_u32(ch).filter(|c| !c.is_control()) {
                with(|w| {
                    if w.draft.chars().count() < MAX_WORD {
                        w.draft.push(c);
                    }
                });
            }
        }
    }
    with(|w| {
        w.caret_on = true;
        if ch != 0x0D {
            w.note = None;
        }
    });
    invalidate(hwnd);
}

pub(super) fn mouse_at(lparam: LPARAM, scale: f32) -> (f32, f32) {
    let x = (lparam & 0xFFFF) as i16 as f32;
    let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
    (x / scale, y / scale)
}
