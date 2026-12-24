//! The settings file, and what the window's page is told and asks for.

use std::path::PathBuf;

use phitpup_core::Direction;
use phitpup_core::config::{AUTO_AFTER, Config, DISMISSALS, Language, Mode, OWN_AFTER};

use crate::keys::Gate;
use crate::{apps, keys};

const START: &str = "\
# ผิดปุ๊บ PhitPup settings on the Mac. The menu and the window save here.
# Apps are named by their bundle identifier, such as \"com.apple.TextEdit\".
# off_in_fullscreen means \"off in games\" here.
";

/// `PHITPUP_CONFIG` puts it elsewhere, for the test.
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("PHITPUP_CONFIG") {
        return p.into();
    }
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/PhitPup/config.toml")
}

pub fn load() -> Config {
    let text = std::fs::read_to_string(path()).unwrap_or_default();
    let (config, problems) = Config::parse(&text);
    for p in problems {
        eprintln!("[phitpup] settings: {p}");
    }
    config
}

/// Writes only what changed, through a second file: a crash midway leaves
/// the old settings.
pub fn save(config: &Config) {
    let path = path();
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let new = config.write_to(if old.is_empty() { START } else { &old });
    if new == old {
        return;
    }
    let part = path.with_extension("new");
    let done = (path.parent().map_or(Ok(()), std::fs::create_dir_all))
        .and_then(|()| std::fs::write(&part, new))
        .and_then(|()| std::fs::rename(&part, &path));
    if let Err(why) = done {
        eprintln!("[phitpup] the settings were not saved: {why}");
    }
}

/// `s` as a JavaScript string.
fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() || matches!(c, '<' | '\u{2028}' | '\u{2029}') => {
                out += &format!("\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out + "\""
}

fn list(items: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}

/// What the page needs beside the settings.
#[derive(Default)]
pub struct Around {
    pub thai: bool,
    pub allowed: bool,
    pub on: bool,
    pub login: bool,
    /// macOS corrects words too.
    pub corrects: bool,
    pub page: Option<String>,
    /// The name of an app, by its identifier.
    pub name: Option<fn(&str) -> String>,
}

/// The state the page draws, as JavaScript.
pub fn state(c: &Config, a: &Around) -> String {
    let name = |id: &str| a.name.map_or_else(|| id.to_string(), |f| f(id));
    let app = |id: &String, kind: &str| {
        format!(
            "{{id:{},name:{},kind:\"{kind}\"}}",
            quoted(id),
            quoted(&name(id))
        )
    };
    let listed = (c.off_apps.iter().map(|i| app(i, "off")))
        .chain(c.quiet_apps.iter().map(|i| app(i, "quiet")));
    let detector = keys::app().detector();
    let fix = |w: &String| {
        let thai = w.chars().any(phitpup_core::thai::is_thai);
        let to = if thai {
            Direction::ToEnglish
        } else {
            Direction::ToThai
        };
        list([quoted(w), quoted(&detector.convert(w, to))])
    };
    let mut counts: Vec<String> = Vec::new();
    for (words, of, what) in [
        (
            &c.dismissed_words,
            DISMISSALS,
            if a.thai { "ไม่ใช้" } else { "left" },
        ),
        (&c.accepted_words, AUTO_AFTER, "⇥"),
        (&c.passed_words, OWN_AFTER, "…"),
    ] {
        let mut seen: Vec<&String> = Vec::new();
        for w in words {
            if !seen.contains(&w) {
                seen.push(w);
                let n = words.iter().filter(|x| *x == w).count();
                counts.push(list([quoted(w), quoted(&format!("{what} {n}/{of}"))]));
            }
        }
    }
    let page = (a.page.as_ref()).map_or(String::new(), |p| format!("page:{},", quoted(p)));
    format!(
        "{{{page}lang:\"{}\",language:\"{}\",ok:{},power:{},mode:\"{}\",order:{},caps:{},slip:{},\
         under:{},above:{},corrects:{},twice:{},games:{},learn:{},login:{},version:\"{}\",\
         apps:{},ignore:{},fixes:{},counts:{}}}",
        if a.thai { "th" } else { "en" },
        c.language.as_str(),
        a.allowed,
        a.on,
        c.mode.as_str(),
        c.spelling,
        c.typos,
        c.slips,
        c.underline,
        c.bubble_above,
        a.corrects,
        c.double_shift,
        c.off_in_fullscreen,
        c.learn,
        a.login,
        env!("CARGO_PKG_VERSION"),
        list(listed),
        list(c.ignore_words.iter().chain(&c.own_words).map(|w| quoted(w))),
        list(c.learned_words.iter().chain(&c.auto_words).map(fix)),
        list(counts),
    )
}

pub fn mode(name: &str) -> Option<Mode> {
    [Mode::Manual, Mode::Suggest, Mode::Auto]
        .into_iter()
        .find(|m| m.as_str() == name)
}

/// Does what the page asks for with the settings. False if it is not one of
/// those things.
pub fn change(c: &mut Config, asked: &[&str]) -> bool {
    match *asked {
        ["set", "mode", v] => c.mode = mode(v).unwrap_or(c.mode),
        ["set", "language", v] => c.language = Language::parse(v).unwrap_or(c.language),
        ["set", key, v] => {
            let on = match key {
                "order" => &mut c.spelling,
                "caps" => &mut c.typos,
                "slip" => &mut c.slips,
                "under" => &mut c.underline,
                "above" => &mut c.bubble_above,
                "twice" => &mut c.double_shift,
                "games" => &mut c.off_in_fullscreen,
                "learn" => &mut c.learn,
                _ => return false,
            };
            *on = v == "1";
        }
        ["app", id, "off"] => apps::put(c, id, Gate::Off),
        ["app", id, "quiet"] => apps::put(c, id, Gate::Quiet),
        ["app", id, "on"] => apps::put(c, id, Gate::On),
        ["forget", kind, word] => {
            let lists: &mut [&mut Vec<String>] = match kind {
                "ignore" => &mut [&mut c.ignore_words, &mut c.own_words],
                "fixes" => &mut [&mut c.learned_words, &mut c.auto_words],
                "counts" => &mut [
                    &mut c.dismissed_words,
                    &mut c.accepted_words,
                    &mut c.passed_words,
                ],
                _ => return false,
            };
            for list in lists {
                list.retain(|w| w != word);
            }
        }
        ["forget-all"] => {
            for list in [
                &mut c.ignore_words,
                &mut c.own_words,
                &mut c.learned_words,
                &mut c.auto_words,
                &mut c.dismissed_words,
                &mut c.accepted_words,
                &mut c.passed_words,
            ] {
                list.clear();
            }
        }
        _ => return false,
    }
    true
}

/// What "Report a problem" copies: the version and the switches, and how
/// many words and apps there are, never which.
pub fn report(c: &Config, macos: &str) -> String {
    format!(
        "PhitPup {} (Mac trial), {macos}\nmode {}, order {}, caps {}, slips {}, underline {}, \
         above {}, shift twice {}, learn {}\napps set: {}, words kept: {}\n",
        env!("CARGO_PKG_VERSION"),
        c.mode.as_str(),
        c.spelling,
        c.typos,
        c.slips,
        c.underline,
        c.bubble_above,
        c.double_shift,
        c.learn,
        c.off_apps.len() + c.quiet_apps.len(),
        c.ignore_words.len() + c.own_words.len() + c.learned_words.len() + c.auto_words.len(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_keeps_what_the_page_set() {
        let mut c = Config::default();
        for asked in [
            &["set", "mode", "auto"][..],
            &["set", "slip", "0"],
            &["set", "twice", "1"],
            &["set", "language", "en"],
            &["app", "com.apple.TextEdit", "quiet"],
        ] {
            assert!(change(&mut c, asked), "{asked:?}");
        }
        assert!(!change(&mut c, &["set", "login", "1"]));
        c.ignore("gdp");
        let (read, problems) = Config::parse(&c.write_to(START));
        assert_eq!((read, problems), (c, vec![]));
    }

    #[test]
    fn the_page_shows_and_forgets_every_word() {
        let mut c = Config::default();
        c.ignore("gdp");
        c.learn_word("l;ylfu");
        c.dismiss("covid");
        c.dismiss("covid");
        let js = state(&c, &Around::default());
        for part in [
            r#"ignore:["gdp"]"#,
            r#"fixes:[["l;ylfu","สวัสดี"]]"#,
            r#"counts:[["covid","left 2/3"]]"#,
        ] {
            assert!(js.contains(part), "{part} in {js}");
        }
        assert!(!report(&c, "macOS").contains("gdp"));
        assert!(change(&mut c, &["forget", "counts", "covid"]));
        assert!(c.dismissed_words.is_empty());
        assert!(change(&mut c, &["forget-all"]));
        assert_eq!(c, Config::default());
    }

    #[test]
    fn a_word_cannot_end_the_script() {
        assert_eq!(quoted("a\"\\</b>\n"), r#""a\"\\\u003c/b>\u000a""#);
    }
}
