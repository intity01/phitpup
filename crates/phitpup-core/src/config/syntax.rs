//! Reading and writing one `key = value` line of the settings file.

use super::*;

/// Returns `text` with `key` set to `value` (a TOML literal such as
/// `"suggest"`), leaving comments and other lines alone. Appends the key if
/// it is missing.
pub fn set(text: &str, key: &str, value: &str) -> String {
    let mut out = String::with_capacity(text.len() + key.len() + value.len() + 4);
    let mut found = false;
    for line in text.lines() {
        let is_key = strip_comment(line)
            .split_once('=')
            .is_some_and(|(k, _)| k.trim() == key);
        if is_key && !found {
            found = true;
            out.push_str(&format!("{key} = {value}"));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    if !found {
        out.push_str(&format!("{key} = {value}\n"));
    }
    out
}

pub(super) fn format_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The part of `line` before a `#` that is not inside a string.
pub(super) fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
        } else {
            match c {
                '"' => quoted = true,
                '#' => return &line[..i],
                _ => {}
            }
        }
    }
    line
}

fn parse_quoted(s: &str) -> Option<(String, &str)> {
    let body = s.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = body.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &body[i + 1..])),
            '\\' => match chars.next()?.1 {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                _ => return None,
            },
            _ => out.push(c),
        }
    }
    None
}

pub(super) fn string(v: &str) -> Option<String> {
    let (s, rest) = parse_quoted(v)?;
    rest.is_empty().then_some(s)
}

pub(super) fn boolean(v: &str) -> Option<bool> {
    match v {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

pub(super) fn shortcut(v: &str) -> Option<Hotkey> {
    Hotkey::parse(&string(v)?).filter(|k| k.problem().is_none())
}

/// A one-line array of strings (exe names, words), lowercased.
pub(super) fn list(v: &str) -> Option<Vec<String>> {
    let mut rest = v.strip_prefix('[')?.strip_suffix(']')?.trim();
    let mut items = Vec::new();
    while !rest.is_empty() {
        let (s, after) = parse_quoted(rest)?;
        items.push(s.to_lowercase());
        rest = after.trim_start();
        if rest.is_empty() {
            break;
        }
        rest = rest.strip_prefix(',')?.trim_start();
    }
    Some(items)
}
