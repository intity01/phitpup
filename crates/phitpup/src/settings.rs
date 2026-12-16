//! `%APPDATA%\PhitPup\config.toml`, and the "start with Windows" entry.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

use phitpup_core::config::{self, Config, Language, TEMPLATE};
use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RRF_RT_ANY, RegCloseKey, RegDeleteValueW,
    RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::store::Startup;
use crate::wide::wide;
use crate::{APP, hook};

mod notes;
mod startup;

pub use notes::{
    CHANGES, RELEASES, count_fix, last_crash_seen, last_reminder, last_version, review_asked,
    set_last_crash_seen, set_last_reminder, set_last_version, set_review_asked, words_fixed,
};
pub use startup::{starts_with_windows, startup, toggle_start_with_windows};

/// The settings file. `PHITPUP_HOME` puts it, and the files kept beside it,
/// in another folder (`cargo xtask e2e` uses this to leave yours alone).
pub fn path() -> PathBuf {
    if let Some(home) = std::env::var_os("PHITPUP_HOME") {
        return PathBuf::from(home).join("config.toml");
    }
    if let Some(dir) = crate::store::data_dir() {
        return dir.join("config.toml");
    }
    let base = std::env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
    base.join("PhitPup").join("config.toml")
}

pub fn modified() -> Option<SystemTime> {
    std::fs::metadata(path()).and_then(|m| m.modified()).ok()
}

/// The language Setup ran in ("th" or "en"), left by the installer for
/// the first run.
fn setup_language_path() -> PathBuf {
    path().with_file_name("setup-language")
}

/// Reads the settings, writing the commented template first if there are
/// none, and speaks their language from now on. The second value lists
/// problems to show the user.
pub fn load() -> (Config, Vec<String>) {
    let mut seen = SEEN.lock().unwrap();
    load_with(&mut seen).unwrap_or_else(|| {
        // There is a file, but it could not be read just now (a virus
        // scanner at sign-in, say): run on the defaults without writing them
        // over it. Leaving `SEEN` empty makes the reload timer read the
        // file once it can.
        debug!("the settings file could not be read yet; using the defaults for now");
        *seen = None;
        (Config::default(), Vec::new())
    })
}

/// [`load`] with `SEEN` held, so a save cannot come in between reading the
/// file and noting its time. `None` if the file is there but unreadable.
fn load_with(seen: &mut Option<SystemTime>) -> Option<(Config, Vec<String>)> {
    let path = path();
    let out = match read(&path) {
        Ok(mut text) => {
            // Earlier versions saved long text on their own: take it out of
            // the file as well as the running settings.
            if let Some(clean) = config::forget_long(&text) {
                if let Err(e) = write(&path, &clean) {
                    debug!("could not save settings: {e}");
                }
                text = clean;
            }
            Config::parse(&text)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let c = Config {
                language: first_language(),
                ..Config::default()
            };
            let _ = std::fs::create_dir_all(path.parent().unwrap());
            let _ = write(&path, &c.write_to(TEMPLATE));
            (c, Vec::new())
        }
        Err(e) => {
            debug!("could not read settings: {e}");
            return None;
        }
    };
    *seen = modified();
    crate::i18n::set(out.0.language);
    Some(out)
}

/// Reads `path`, trying a few times while another program holds it.
fn read(path: &std::path::Path) -> std::io::Result<String> {
    let mut tries = 0;
    loop {
        match std::fs::read_to_string(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 5 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            out => return out,
        }
    }
}

/// Writes `text` to `path` whole: into a file beside it, then moved over
/// it, so whoever reads it sees the old text or the new, never half.
fn write(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let part = path.with_extension("toml.part");
    std::fs::write(&part, text)?;
    let mut tries = 0;
    loop {
        match std::fs::rename(&part, path) {
            Err(e) if tries < 5 => {
                tries += 1;
                debug!("could not put the saved settings in place yet: {e}");
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
            Ok(()) => return Ok(()),
        }
    }
}

/// The first run speaks the language Setup was run in, if that is not the
/// Windows one anyway.
fn first_language() -> Language {
    let setup = std::fs::read_to_string(setup_language_path());
    let _ = std::fs::remove_file(setup_language_path());
    match (setup.as_deref().map(str::trim), crate::i18n::windows_thai()) {
        (Ok("th"), false) => Language::Thai,
        (Ok("en"), true) => Language::English,
        _ => Language::Auto,
    }
}

/// The file's modification time when we last read or wrote it, so our own
/// saves are not mistaken for edits made by hand.
static SEEN: Mutex<Option<SystemTime>> = Mutex::new(None);

/// Writes `config` into the file, keeping its comments and layout.
pub fn save(config: &Config) {
    let path = path();
    // Held while writing, so the reload timer does not take this save for
    // an edit made by hand.
    let mut seen = SEEN.lock().unwrap();
    let text = read(&path).unwrap_or_else(|_| TEMPLATE.into());
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    match write(&path, &config.write_to(&text)) {
        Ok(()) => *seen = modified(),
        Err(e) => debug!("could not save settings: {e}"),
    }
}

/// Makes `config` the running settings and saves it.
pub fn apply(config: Config) {
    let Some(app) = APP.get() else { return };
    save(&config);
    crate::i18n::set(config.language);
    *app.config.lock().unwrap() = config;
    crate::context::forget();
    hook::reset("settings changed");
}

/// Reads the file again if it changed since we last read or wrote it.
pub fn changed_on_disk() -> Option<(Config, Vec<String>)> {
    let mut seen = SEEN.lock().unwrap();
    let now = modified();
    if *seen == now {
        return None;
    }
    // Unreadable just now: keep the running settings and try again on the
    // next tick (`SEEN` is left as it was).
    load_with(&mut seen)
}

/// Opens `target` (a web address or a file) with its default program.
pub fn open(target: &str) {
    // SAFETY: NUL-terminated strings.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(target).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

/// Opens the settings file in Notepad, creating it first if needed.
pub fn open_file() {
    load();
    let file = wide(&format!("\"{}\"", path().display()));
    // SAFETY: NUL-terminated strings.
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide("notepad.exe").as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

#[cfg(test)]
mod tests {
    use super::startup::read_value;
    use super::*;

    #[test]
    fn registry_values_of_any_length_are_read() {
        // Every Windows account has TEMP under HKCU\Environment.
        let temp = read_value("Environment", "TEMP").expect("HKCU\\Environment\\TEMP");
        assert!(temp.len() > 2);
        assert_eq!(read_value("Environment", "PhitPup no such value"), None);
    }

    /// Both cases in one test: they point `PHITPUP_HOME` at a folder of
    /// their own, which is the whole process's.
    #[test]
    fn settings_are_never_read_half_written_or_overwritten_while_locked() {
        let home = std::env::temp_dir().join(format!("phitpup-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        // SAFETY: no other test in this crate reads PHITPUP_HOME.
        unsafe { std::env::set_var("PHITPUP_HOME", &home) };

        // R8: a reader running alongside saves sees whole files only.
        let config = Config {
            passed_words: (0..400).map(|i| format!("word{i}")).collect(),
            ..Config::default()
        };
        save(&config);
        let writer = {
            let config = config.clone();
            std::thread::spawn(move || {
                for i in 0..200 {
                    let mut c = config.clone();
                    c.passed_words.truncate(if i % 2 == 0 { 400 } else { 10 });
                    save(&c);
                }
            })
        };
        let mut reads = 0;
        while !writer.is_finished() {
            if let Ok(text) = std::fs::read_to_string(path()) {
                let (c, problems) = Config::parse(&text);
                assert!(
                    problems.is_empty(),
                    "read a half-written file: {problems:?}"
                );
                assert!(c.passed_words.len() >= 10, "read a half-written file");
                reads += 1;
            }
        }
        writer.join().unwrap();
        assert!(reads > 0);

        // R9: a file another program holds is not replaced by the defaults.
        let before = std::fs::read_to_string(path()).unwrap();
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path())
                .unwrap()
        };
        let (c, problems) = load();
        assert!(problems.is_empty());
        assert!(c.passed_words.is_empty(), "the defaults are used meanwhile");
        drop(held);
        assert_eq!(std::fs::read_to_string(path()).unwrap(), before);
        // Readable again: the next reload picks the file up.
        let (c, _) = changed_on_disk().expect("the file is read once it can be");
        assert!(!c.passed_words.is_empty());

        // Long text an earlier version saved on its own is taken out of the
        // file itself, and the words the user chose stay.
        let long = "x".repeat(config::MAX_LEARNED + 5);
        let seeded = format!(
            "mode = \"auto\"\r\nignore_words = [\"{long}\"]\r\nlearned_words = [\"{long}\", \"jira\"]\r\n"
        );
        std::fs::write(path(), &seeded).unwrap();
        let (c, _) = load();
        let on_disk = std::fs::read_to_string(path()).unwrap();
        assert_eq!(c.learned_words, ["jira"]);
        assert_eq!(c.ignore_words, std::slice::from_ref(&long));
        assert!(
            on_disk.contains("learned_words = [\"jira\"]\r\n"),
            "{on_disk}"
        );
        assert!(on_disk.contains(&long) && on_disk.starts_with("mode = \"auto\"\r\n"));
        assert_eq!(
            on_disk.matches(&long).count(),
            1,
            "only the chosen one stays"
        );
        assert!(
            changed_on_disk().is_none(),
            "our own cleanup is not a reload"
        );

        unsafe { std::env::remove_var("PHITPUP_HOME") };
        let _ = std::fs::remove_dir_all(&home);
    }
}
