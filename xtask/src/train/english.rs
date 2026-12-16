//! The English words the model learns: SCOWL levels, extra and common words, and `english-words`.

use super::*;

/// SCOWL size levels kept for English slips, and what a word at each level
/// is taken to cost in bits (level 10 holds the most common words).
const ENGLISH_LEVELS: &[(u32, f64)] = &[
    (10, 10.0),
    (20, 12.5),
    (35, 14.5),
    (40, 15.5),
    (50, 16.5),
    // Rarer words: known, so never "fixed", but seldom offered.
    (55, 22.0),
    (60, 22.0),
    (70, 22.0),
];

/// Everyday words that dictionaries leave out, taken as typed on purpose.
const ENGLISH_EXTRA: &[&str] = &[
    "todo",
    "json",
    "url",
    "urls",
    "btw",
    "omg",
    "wifi",
    "imo",
    "imho",
    "pls",
    "plz",
    "lol",
    "idk",
    "tbh",
    "smh",
    "nvm",
    "thx",
    "lgtm",
    "wip",
    "fyi",
    "asap",
    "afaik",
    "brb",
    "gg",
    "covid",
    "tiktok",
    "vlog",
    "vlogs",
    "docker",
    "github",
    "gitlab",
    "repo",
    "repos",
    "config",
    "async",
    "npm",
    "api",
    "apis",
    "app",
    "apps",
    "ui",
    "ux",
    "faq",
    "pdf",
    "ok",
    "okay",
    "emoji",
    "emojis",
    "selfie",
    "selfies",
    "hashtag",
    "hashtags",
    "podcast",
    "podcasts",
    "blog",
    "blogs",
    "login",
    "logout",
    "signup",
    "username",
    "email",
    "emails",
    "online",
    "offline",
    "website",
    "websites",
    "webpage",
    "smartphone",
    "laptop",
    "laptops",
    "gonna",
    "wanna",
    "gotta",
    "yeah",
    "nope",
    "yep",
    "kinda",
    "sorta",
    "dunno",
    "bangkok",
    "pattaya",
    "chiang",
    "mai",
    "phuket",
    "youtube",
    "google",
    "netflix",
    "iphone",
    "thai",
    // Chat.
    "haha",
    "hahaha",
    "hehe",
    "bruh",
    "yeet",
    "irl",
    "hbu",
    "wyd",
    "ngl",
    "tmr",
    "tmrw",
    "ikr",
    "lmk",
    "pfp",
    "bff",
    "dms",
    "rn",
];

/// Words typed every day in chat and at work that dictionaries leave out or
/// rank as rare: taken as common English, so that typed on the Thai layout
/// they are fixed, not only left alone when typed right.
pub(super) const ENGLISH_COMMON: &[&str] = &[
    // Chat.
    "lol",
    "lmao",
    "rofl",
    "omg",
    "btw",
    "idk",
    "tbh",
    "imo",
    "fyi",
    "asap",
    "brb",
    "afk",
    "nvm",
    "thx",
    "pls",
    "plz",
    "ok",
    "okay",
    "yep",
    "yup",
    "nope",
    "sup",
    "bro",
    "dude",
    "haha",
    "hahaha",
    "xd",
    "wtf",
    "dm",
    "dms",
    "ngl",
    "irl",
    "lmk",
    "ikr",
    "tmr",
    "cya",
    "noob",
    "meme",
    "memes",
    "emoji",
    "emojis",
    "selfie",
    "vlog",
    "podcast",
    "hashtag",
    // Work and computers.
    "cpu",
    "gpu",
    "ram",
    "ssd",
    "hdd",
    "usb",
    "hdmi",
    "wifi",
    "vpn",
    "dns",
    "ip",
    "lan",
    "http",
    "https",
    "html",
    "css",
    "js",
    "ts",
    "jsx",
    "tsx",
    "php",
    "sql",
    "api",
    "apis",
    "sdk",
    "ide",
    "cli",
    "gui",
    "os",
    "ios",
    "json",
    "yaml",
    "toml",
    "xml",
    "csv",
    "pdf",
    "png",
    "jpg",
    "jpeg",
    "gif",
    "svg",
    "mp3",
    "mp4",
    "zip",
    "exe",
    "msi",
    "dll",
    "url",
    "urls",
    "git",
    "github",
    "gitlab",
    "npm",
    "repo",
    "repos",
    "config",
    "async",
    "await",
    "admin",
    "login",
    "logout",
    "signup",
    "username",
    "email",
    "emails",
    "inbox",
    "online",
    "offline",
    "website",
    "app",
    "apps",
    "ui",
    "ux",
    "faq",
    "todo",
    "fps",
    "ping",
    "lag",
    "localhost",
    "backend",
    "frontend",
    "devops",
    "deploy",
    "debug",
    "docker",
    "linux",
    "ubuntu",
    "python",
    "javascript",
    "typescript",
    "kotlin",
    "rust",
    "golang",
    // Names typed in lowercase all the time.
    "google",
    "gmail",
    "youtube",
    "facebook",
    "instagram",
    "tiktok",
    "twitter",
    "reddit",
    "discord",
    "zoom",
    "canva",
    "figma",
    "notion",
    "netflix",
    "spotify",
    "shopee",
    "lazada",
    "grab",
    "line",
    "chatgpt",
    "openai",
    "claude",
    "gemini",
    "copilot",
    "chrome",
    "brave",
    "firefox",
    "iphone",
    "ipad",
    "samsung",
    "windows",
    "excel",
    "powerpoint",
    "outlook",
    // Brands and tools.
    "xiaomi",
    "oppo",
    "vivo",
    "huawei",
    "lenovo",
    "nvidia",
    "amd",
    "uber",
    "roblox",
    "dota",
    "csgo",
    "rov",
    "miro",
    "nginx",
    "ruby",
    "zsh",
    "dev",
    "pnpm",
    "regex",
    "vue",
    "svelte",
    "nextjs",
    "nuxt",
    "chatbot",
    "faq",
    "gif",
];

/// SCOWL levels whose words go into the detector's English lexicon, with
/// their cost in bits for the whole word.
pub(super) const ENGLISH_LEXICON_LEVELS: &[(u32, f64)] = &[(10, 11.0), (20, 13.0)];

/// Plain lowercase words of the given SCOWL levels, each with its level's
/// bits (the lowest level a word is in wins).
pub(super) fn scowl(corpus: &Path, levels: &[(u32, f64)]) -> Vec<(String, f64)> {
    let dir = corpus.join("scowl/final");
    let mut words: std::collections::HashMap<String, f64> = Default::default();
    for &(level, bits) in levels {
        for list in ["english-words", "american-words"] {
            let path = dir.join(format!("{list}.{level}"));
            let bytes = std::fs::read(&path).unwrap_or_else(|e| {
                panic!("{}: {e} (unpack SCOWL into corpus/scowl)", path.display())
            });
            let text: String = bytes.iter().map(|&b| char::from(b)).collect();
            for w in text.lines() {
                if w.len() >= 2 && w.bytes().all(|b| b.is_ascii_lowercase()) {
                    let e = words.entry(w.to_owned()).or_insert(f64::MAX);
                    *e = e.min(bits);
                }
            }
        }
    }
    words.into_iter().collect()
}

/// What one of [`ENGLISH_COMMON`] costs in the detector's English model,
/// in bits for the whole word.
pub(super) const ENGLISH_LEXICON_BITS: f64 = 10.0;

/// The cost in bits given to [`ENGLISH_COMMON`]: as the dictionary's
/// everyday words (level 20).
const COMMON_BITS: f64 = 12.5;

/// Writes `en-words.bin` from SCOWL, unpacked into `corpus/scowl/` (from
/// <http://wordlist.aspell.net/>; only its `final/` lists are read).
/// Within a level, a word spelt the usual way (by the English trigrams)
/// counts as a little more common, so `the` beats `ten` for `teh`.
pub fn english_words(root: &Path) {
    let dir = root.join("corpus/scowl/final");
    let model = Model::embedded().lang(Lang::English);
    let mut words: std::collections::HashMap<String, f64> = Default::default();
    for &(level, bits) in ENGLISH_LEVELS {
        for list in ["english-words", "american-words", "english-contractions"] {
            let path = dir.join(format!("{list}.{level}"));
            // Not every level has contractions.
            if list == "english-contractions" && !path.exists() {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap_or_else(|e| {
                panic!("{}: {e} (unpack SCOWL into corpus/scowl)", path.display())
            });
            // Latin-1; only plain lowercase words are kept anyway.
            let text: String = bytes.iter().map(|&b| char::from(b)).collect();
            for w in text.lines() {
                if w.is_empty() || !w.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'') {
                    continue;
                }
                let symbols = (w.len() + 1) as f64;
                let cost = bits + 0.2 * f64::from(model.cost(w)) * symbols;
                let e = words.entry(w.to_owned()).or_insert(f64::MAX);
                *e = e.min(cost);
            }
        }
    }
    let rare = ENGLISH_LEVELS.last().unwrap().1;
    // The abbreviations the detector leaves in English are known words
    // here too, so no slip fix turns "gps" into "gas".
    let abbreviations = phitpup_core::detect::ABBREVIATIONS
        .iter()
        .filter(|w| w.bytes().all(|b| b.is_ascii_lowercase()));
    for w in ENGLISH_EXTRA.iter().chain(abbreviations) {
        words.entry((*w).to_owned()).or_insert(rare);
    }
    for w in ENGLISH_COMMON {
        let symbols = (w.len() + 1) as f64;
        let cost = COMMON_BITS + 0.2 * f64::from(model.cost(w)) * symbols;
        let e = words.entry((*w).to_owned()).or_insert(f64::MAX);
        *e = e.min(cost);
    }
    let mut words: Vec<(String, u16)> = words
        .into_iter()
        .map(|(w, bits)| (w, (bits * 10.0).round() as u16))
        .collect();
    words.sort_unstable();
    let bytes = phitpup_core::model::words_to_bytes(&words);
    let dest = root.join("crates/phitpup-core/src/en-words.bin");
    std::fs::write(&dest, &bytes).expect("write en-words.bin");
    println!(
        "wrote {} ({} KB; {} words)",
        dest.display(),
        bytes.len() / 1024,
        words.len()
    );
}
