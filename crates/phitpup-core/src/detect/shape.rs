//! Text that is not a layout slip by its shape: abbreviations, numbers, units, addresses, laughter and camelCase.

use super::*;

/// Abbreviations, and Thai chat words in Latin letters (krub, khob), typed
/// in English on purpose, which the English letter model cannot tell from
/// Thai typed on the English layout ("pdf" reads as ยกด). Left out: those
/// that spell a common Thai word on Kedmanee or Pattachote, such as cd (แก,
/// ลง), pc (แล), fb (ดิ), ok (นา) and kha (นี้).
pub const ABBREVIATIONS: &[&str] = &[
    "afaik", "afk", "ai", "aka", "api", "apk", "asap", "bcc", "bff", "bkk", "brb", "bruh", "bts",
    "btw", "ceo", "covid", "cpu", "css", "csv", "cto", "cvv", "dbd", "dhl", "diy", "dm", "dns",
    "doc", "docx", "dvd", "ebitda", "esg", "eta", "etc", "eu", "exe", "faq", "fps", "ftp", "fyi",
    "gg", "ghz", "gif", "git", "glhf", "gps", "gpt", "gpu", "gsb", "haha", "hahaha", "hbu", "hdd",
    "hdmi", "hehe", "heic", "hr", "html", "http", "https", "ide", "idk", "ig", "ikr", "imho",
    "imo", "ios", "iot", "irl", "jpeg", "jpg", "js", "json", "kbank", "khao", "khob", "khun",
    "khz", "kpi", "krab", "krap", "krub", "kwh", "lan", "lcd", "lgtm", "llm", "lmao", "lol", "mah",
    "mba", "mcp", "mhz", "mkv", "mp3", "mp4", "mrt", "msi", "nas", "nbtc", "nft", "ngl", "nhso",
    "npc", "npm", "nsfw", "nvm", "okr", "oled", "omw", "otp", "pdf", "pdpa", "pfp", "phd", "php",
    "pls", "plz", "png", "ppt", "pptx", "ps5", "ptt", "pttep", "qr", "ram", "rgb", "rlhf", "rmf",
    "roi", "rom", "scgp", "sdk", "seo", "sft", "smh", "sms", "spx", "sql", "ssd", "ssh", "svg",
    "tba", "tbh", "thx", "tmr", "tmrw", "todo", "tsv", "tv", "txt", "ty", "uae", "uob", "uri",
    "url", "usa", "usb", "ux", "vdo", "vlm", "vpn", "vs", "wan", "webp", "wifi", "wip", "wtf",
    "www", "wyd", "xls", "xlsx", "xml", "yaml", "yeet", "yt", "zip", "zsh",
];

/// Whether `word` is one of the [`ABBREVIATIONS`] or its plural, in
/// lowercase, capitals or Capitalised. Mixed case is not: Shift types other
/// Thai letters, so wyD is ต่ำ, not "wyd".
pub(super) fn is_abbreviation(word: &str) -> bool {
    let usual = word.chars().skip(1).all(|c| !c.is_ascii_uppercase())
        || word.chars().all(|c| !c.is_ascii_lowercase());
    if !usual {
        return false;
    }
    let w = word.to_ascii_lowercase();
    let known = |w: &str| ABBREVIATIONS.binary_search(&w).is_ok();
    known(&w) || w.strip_suffix('s').is_some_and(known)
}

/// Digits with number punctuation (12.5, 10:30, 1/2) stay as typed.
pub(super) fn looks_numeric(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ".,:-/+%".contains(c))
}

/// Thai letters in short groups ending in dots (ดร., ก.พ., ส.ส.กำ): a Thai
/// abbreviation. As English it would hold " or * (what the Thai dot's key
/// types), which words do not.
pub(super) fn thai_abbreviation(text: &str) -> bool {
    let groups: Vec<&str> = text.split('.').collect();
    groups.len() > 1
        && groups
            .iter()
            .all(|g| g.chars().count() <= 3 && g.chars().all(thai::is_thai))
        && groups[..groups.len() - 1].iter().all(|g| !g.is_empty())
}

/// Endings after a dot that make a web address or a file name.
const DOT_ENDINGS: &[&str] = &[
    "app", "co", "com", "dev", "edu", "gov", "info", "io", "md", "me", "net", "org", "th",
];

/// Units and the like after a number (5km, 3pm, 4k, 1080p).
const UNITS: &[&str] = &[
    "am", "c", "cm", "fps", "g", "gb", "h", "hr", "hz", "k", "kb", "kg", "km", "m", "mb", "mg",
    "min", "ml", "mm", "ms", "p", "pm", "s", "tb", "x",
];

/// Latin text shaped like English rather than a word: e.g., Mr., U.S.
/// (letters in short groups with dots), google.com, my-file.pdf, john@x,
/// 5km, x64, v1.2.3, and faces such as -_- with hardly a letter. Thai typed
/// on the English layout can take these shapes too (ทำให้ is me.h on
/// Kedmanee), so the caller checks the Thai reading as well.
pub(super) fn english_shape(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let letters = |g: &str| !g.is_empty() && g.bytes().all(|b| b.is_ascii_alphabetic());
    let groups: Vec<&str> = lower.split('.').collect();
    let dotted = groups.len() > 1
        && letters(groups[0])
        && groups
            .iter()
            .all(|g| g.is_empty() || (letters(g) && g.len() <= 3))
        && groups
            .iter()
            .skip_while(|g| !g.is_empty())
            .all(|g| g.is_empty());
    let named = groups.len() > 1
        && groups
            .last()
            .is_some_and(|e| DOT_ENDINGS.contains(e) || ABBREVIATIONS.binary_search(e).is_ok())
        && !groups[0].is_empty();
    let hyphened = lower.split('-').count() > 1 && lower.split('-').all(letters);
    let digits = lower.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let unit = digits.len() < lower.len()
        && lower.starts_with(|c: char| c.is_ascii_digit())
        && UNITS.contains(&digits);
    let numbered = lower.len() >= 2
        && lower.starts_with(|c: char| c.is_ascii_alphabetic())
        && lower[1..].bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && lower[1..].starts_with(|c: char| c.is_ascii_digit());
    dotted
        || named
        || hyphened
        || unit
        || numbered
        || lower.contains('@')
        || lower.starts_with('#')
        || lower.starts_with("~/")
        || lower.contains(":\\")
        || lower.contains("://")
        || lower.starts_with("www.")
        // A face (-_-, :P, ^^): hardly a letter, and the marks faces use.
        // " and * are the Thai dot's key: ส.ว. is l";" on Kedmanee.
        || (lower.bytes().filter(u8::is_ascii_alphabetic).count() < 2
            && lower.bytes().any(|b| b":;=^_<>()".contains(&b))
            && !lower.contains(['"', '*'])
            && lower.len() >= 2)
}

/// 555 is how Thai laughs (5 reads ห้า, "ha"); "ok55" and "lol555" are
/// meant as typed, not นาถถ. No Thai word ends in ถถ.
pub(super) fn laughs(text: &str) -> bool {
    text.ends_with("55")
}

/// ถถถ: Thai laughter, as 555 is.
pub(super) fn thai_laughs(text: &str) -> bool {
    text.chars().count() >= 2 && text.chars().all(|c| c == 'ถ')
}

/// Capitals inside a brand or unit (TikTok, KBank, MHz): it starts with a
/// capital, has another one later, and ends in lowercase. Thai typed in the
/// wrong layout gets capitals from its Shift letters, but rarely in this
/// shape.
pub(super) fn camel_case(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() >= 3
        && b.iter().all(u8::is_ascii_alphabetic)
        && b[0].is_ascii_uppercase()
        && b[1..].iter().any(u8::is_ascii_uppercase)
        && b[b.len() - 1].is_ascii_lowercase()
}
