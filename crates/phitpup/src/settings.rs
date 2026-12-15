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
use crate::{APP, hook};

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

/// The page with the newest version.
pub const RELEASES: &str = "https://github.com/intity01/phitpup/releases/latest";

/// Remembers when the update reminder last showed, next to the settings.
fn reminded_path() -> PathBuf {
    path().with_file_name("update-reminder")
}

/// When the update reminder last showed, in Unix seconds.
pub fn last_reminder() -> Option<u64> {
    std::fs::read_to_string(reminded_path())
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn set_last_reminder(secs: u64) {
    let _ = std::fs::write(reminded_path(), secs.to_string());
}

/// The page listing what changed in each version.
pub const CHANGES: &str = "https://intity01.github.io/phitpup/changes.html";

/// The version that ran last, kept next to the settings so an update can
/// be announced once.
fn last_version_path() -> PathBuf {
    path().with_file_name("last-version")
}

pub fn last_version() -> Option<String> {
    let v = std::fs::read_to_string(last_version_path()).ok()?;
    Some(v.trim().to_string())
}

pub fn set_last_version(v: &str) {
    let _ = std::fs::write(last_version_path(), v);
}

/// How many words PhitPup has fixed, kept next to the settings. Only the
/// number: never which words.
fn fixed_path() -> PathBuf {
    path().with_file_name("words-fixed")
}

static FIXED: std::sync::OnceLock<std::sync::atomic::AtomicU64> = std::sync::OnceLock::new();

fn fixed_counter() -> &'static std::sync::atomic::AtomicU64 {
    FIXED.get_or_init(|| {
        let n = std::fs::read_to_string(fixed_path())
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        std::sync::atomic::AtomicU64::new(n)
    })
}

/// How many words PhitPup has fixed so far.
pub fn words_fixed() -> u64 {
    fixed_counter().load(std::sync::atomic::Ordering::Relaxed)
}

/// One more word (or selection) fixed.
pub fn count_fix() {
    let n = fixed_counter().fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let _ = std::fs::write(fixed_path(), n.to_string());
}

/// When the newest crash the person was told about happened (as Windows
/// logged it), kept next to the settings so it is offered for reporting
/// once.
fn last_crash_path() -> PathBuf {
    path().with_file_name("last-crash")
}

pub fn last_crash_seen() -> Option<String> {
    let t = std::fs::read_to_string(last_crash_path()).ok()?;
    Some(t.trim().to_string())
}

pub fn set_last_crash_seen(time: &str) {
    let _ = std::fs::write(last_crash_path(), time);
}

/// When the Store build last asked for a review, in Unix seconds, kept
/// next to the settings so it asks once.
fn review_path() -> PathBuf {
    path().with_file_name("review-asked")
}

pub fn review_asked() -> Option<u64> {
    std::fs::read_to_string(review_path())
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn set_review_asked(secs: u64) {
    let _ = std::fs::write(review_path(), secs.to_string());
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

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager and Settings keep the on/off of each Run value.
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const RUN_VALUE: &str = "PhitPup";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A value under HKCU, or None if it is not there.
fn read_value(key: &str, name: &str) -> Option<Vec<u8>> {
    let (key, name) = (wide(key), wide(name));
    let mut buf: Vec<u8> = Vec::new();
    // Asks for the size first (no buffer), then reads; again if it grew.
    for _ in 0..3 {
        let mut len = buf.len() as u32;
        let data = if buf.is_empty() {
            std::ptr::null_mut()
        } else {
            buf.as_mut_ptr().cast()
        };
        // SAFETY: NUL-terminated names; data is null or len bytes long.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_ANY,
                std::ptr::null_mut(),
                data,
                &mut len,
            )
        };
        match r {
            ERROR_SUCCESS if !buf.is_empty() || len == 0 => {
                buf.truncate(len as usize);
                return Some(buf);
            }
            ERROR_SUCCESS | ERROR_MORE_DATA => buf = vec![0; len.max(1) as usize],
            _ => return None,
        }
    }
    None
}

/// Whether and how Windows starts PhitPup at sign-in.
pub fn startup() -> Startup {
    if crate::store::packaged() {
        return crate::store::startup();
    }
    let run = read_value(RUN_KEY, RUN_VALUE).is_some();
    Startup::from_run(run, read_value(APPROVED_KEY, RUN_VALUE).as_deref())
}

/// Whether Windows starts PhitPup at sign-in.
pub fn starts_with_windows() -> bool {
    startup().on()
}

/// The "Start with Windows" switch was clicked. A state only Windows can
/// change opens Settings' Startup apps page instead.
pub fn toggle_start_with_windows() {
    match startup() {
        Startup::On => set_start_with_windows(false),
        Startup::Off => set_start_with_windows(true),
        Startup::OffInWindows | Startup::OffByPolicy | Startup::OnByPolicy => {
            open("ms-settings:startupapps");
        }
    }
}

/// Adds or removes this exe in the current user's Run key.
fn set_start_with_windows(on: bool) {
    if crate::store::packaged() {
        return crate::store::set_start_with_windows(on);
    }
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: NUL-terminated strings; the data length is in bytes and
    // includes the terminator; the key is closed afterwards.
    unsafe {
        let path = wide(RUN_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_SET_VALUE, &mut key)
            != ERROR_SUCCESS
        {
            return;
        }
        let name = wide(RUN_VALUE);
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let data = wide(&format!("\"{}\"", exe.display()));
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                );
            }
        } else {
            RegDeleteValueW(key, name.as_ptr());
        }
        RegCloseKey(key);
    }
}

#[cfg(test)]
mod tests {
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
