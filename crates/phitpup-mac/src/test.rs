//! Types into TextEdit as a person would and checks what it then holds.
//! Needs a Mac nobody is using: it takes the keyboard and closes TextEdit.

use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use phitpup_core::layouts::{Layout, SCANCODES};
use phitpup_core::model::Lang;

use crate::{ax, sys};

/// The keys of l;ylfu, which is สวัสดี on the Thai keyboard.
const HELLO: [u16; 6] = [37, 41, 16, 37, 3, 32];

fn pause(ms: u64) {
    sleep(Duration::from_millis(ms));
}

/// Runs one of the Mac's own commands. TextEdit is opened and closed this
/// way, not by AppleScript, for which macOS asks a person's permission.
fn command(program: &str, args: &[&str]) -> Result<bool, String> {
    Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .map_err(|e| e.to_string())
}

fn close() {
    // Fails if it is not open. Not asked nicely: it would offer to save.
    let _ = command("killall", &["-9", "TextEdit"]);
}

/// PhitPup, stopped when dropped.
struct Running(Child);

impl Running {
    /// With settings of its own, and on `page` of its window if asked.
    fn start(settings: &str, page: Option<&str>) -> Result<Running, String> {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        // Of the two Thai keyboards, the one used last is the one typed on.
        if !sys::select_id(sys::KEDMANEE) {
            return Err("Kedmanee was not selected".into());
        }
        pause(300);
        let file = std::env::temp_dir().join("phitpup-test.toml");
        let settings = format!("language = \"th\"\n{settings}\n");
        std::fs::write(&file, settings).map_err(|e| e.to_string())?;
        let mut child = Command::new(me)
            .args(page.map(|p| ["--page", p]).into_iter().flatten())
            .env("PHITPUP_CONFIG", file)
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        pause(2000);
        match child.try_wait() {
            Ok(None) => Ok(Running(child)),
            _ => Err("PhitPup did not keep running".into()),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn english() -> Result<(), String> {
    if !sys::select(Lang::English) {
        return Err("no English keyboard is turned on".into());
    }
    pause(300);
    Ok(())
}

/// A document with `text` in front, typed into with the English keyboard.
fn page_with(text: &str) -> Result<(), String> {
    close();
    let file = std::env::temp_dir().join("phitpup-test.txt");
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    let file = file.to_str().ok_or("the test file has an odd name")?;
    // -F: without the windows it had open last time.
    if !command("open", &["-F", "-a", "TextEdit", file])? {
        return Err("TextEdit did not open".into());
    }
    // Ready once the page has the focus.
    let ready = (0..40).any(|_| {
        pause(250);
        ax::focused_text().as_deref() == Some(text)
    });
    if !ready {
        return Err(format!("no page: {:?}", ax::focused_text()));
    }
    english()
}

fn fresh() -> Result<(), String> {
    page_with("")
}

/// Waits for the text: a rented Mac can take a second over a few keys. Then
/// looks once more, for keys that come after it. While TextEdit does not
/// answer at all, nothing is known about the text, and it waits longer.
fn holds(expected: &str) -> Result<(), String> {
    let (mut read, mut silent) = (0, 0);
    while read < 30 && silent < 40 {
        pause(100);
        match ax::focused_text() {
            Some(got) if got == expected => break,
            Some(_) => read += 1,
            None => silent += 1,
        }
    }
    if silent > 5 {
        println!("        no answer from the app {silent} times");
    }
    pause(300);
    match ax::focused_text() {
        Some(got) if got == expected => Ok(()),
        got => Err(format!("expected {expected:?}, got {got:?}")),
    }
}

const NONE: u64 = 0;

fn hello() {
    for code in HELLO {
        sys::press(code, NONE);
        pause(40);
    }
}

/// Presses the keys that type `text` on `layout`.
fn keys(layout: &Layout, text: &str) -> Result<(), String> {
    for c in text.chars() {
        let (sc, shift, _) = (layout.chars().find(|k| k.2 == c))
            .ok_or_else(|| format!("no key for {c:?} on {}", layout.name()))?;
        let at = (SCANCODES.iter().position(|s| *s == sc)).ok_or("an odd key")?;
        sys::press(sys::CODES[at], if shift { sys::SHIFT } else { NONE });
        pause(40);
    }
    Ok(())
}

/// The word, and time for the bubble to come.
fn hello_and_bubble() {
    hello();
    pause(700);
}

fn fix_key() {
    sys::press(sys::DELETE, sys::SHIFT);
}

fn by_hand() -> Result<(), String> {
    fresh()?;
    hello();
    holds("l;ylfu")?;
    fix_key();
    holds("สวัสดี")?;
    fix_key();
    holds("l;ylfu")
}

fn goes_on_in_thai() -> Result<(), String> {
    fresh()?;
    hello();
    fix_key();
    holds("สวัสดี")?;
    // The same key again: l on the English keyboard, ส on the Thai one.
    sys::press(HELLO[0], NONE);
    holds("สวัสดีส")
}

fn on_space() -> Result<(), String> {
    fresh()?;
    hello();
    sys::press(sys::SPACE, NONE);
    holds("สวัสดี ")
}

fn nothing_to_fix() -> Result<(), String> {
    fresh()?;
    // "a", an arrow, then the key: a plain Delete.
    sys::press(0, NONE);
    pause(100);
    sys::press(123, NONE);
    pause(100);
    sys::press(124, NONE);
    pause(100);
    fix_key();
    holds("")
}

fn selected() -> Result<(), String> {
    page_with("l;ylfu")?;
    sys::press(0, sys::COMMAND); // A: all of it
    pause(200);
    fix_key();
    holds("สวัสดี")
}

fn tab_takes() -> Result<(), String> {
    fresh()?;
    hello_and_bubble();
    shot("bubble");
    sys::press(sys::TAB, NONE);
    holds("สวัสดี")
}

fn escape_leaves() -> Result<(), String> {
    fresh()?;
    hello_and_bubble();
    sys::press(sys::ESCAPE, NONE);
    pause(100);
    // With the bubble gone, Tab is the app's again.
    sys::press(sys::TAB, NONE);
    holds("l;ylfu\t")
}

fn piece_of_a_word() -> Result<(), String> {
    page_with("he")?;
    sys::press(125, sys::COMMAND); // down: to the end
    pause(200);
    hello_and_bubble();
    sys::press(sys::TAB, NONE);
    holds("hel;ylfu\t")
}

fn underlined() -> Result<(), String> {
    fresh()?;
    hello_and_bubble();
    shot("underline");
    sys::press(sys::TAB, NONE);
    holds("สวัสดี")
}

/// The word meant for the other Thai keyboard, which has its letters elsewhere.
fn pattachote() -> Result<(), String> {
    if !sys::select_id(sys::PATTACHOTE) {
        return Err("Pattachote was not selected".into());
    }
    let layout = sys::layout_of(sys::PATTACHOTE).ok_or("no Pattachote keyboard")?;
    // PhitPup looks once a second.
    pause(2500);
    fresh()?;
    keys(&layout, "สวัสดี")?;
    fix_key();
    holds("สวัสดี")?;
    // Goes on with Pattachote, not Kedmanee.
    keys(&layout, "ครับ")?;
    holds("สวัสดีครับ")
}

/// Undone once, a word is offered again the next time.
fn undone_once() -> Result<(), String> {
    fresh()?;
    hello_and_bubble();
    sys::press(sys::TAB, NONE);
    holds("สวัสดี")?;
    fix_key();
    pause(500);
    let first = ax::focused_text().unwrap_or_default();
    if !first.eq_ignore_ascii_case("l;ylfu") {
        return Err(format!("not put back: {first:?}"));
    }
    sys::press(sys::RETURN, NONE);
    english()?;
    hello_and_bubble();
    sys::press(sys::TAB, NONE);
    pause(800);
    match ax::focused_text().unwrap_or_default() {
        got if got.ends_with("\nสวัสดี") => Ok(()),
        got => Err(format!("not offered again: {got:?}")),
    }
}

/// macOS may have changed the word by then; all of it goes.
fn after_macos() -> Result<(), String> {
    fresh()?;
    keys(&Layout::us_qwerty(), "muj")?;
    sys::press(sys::SPACE, NONE);
    pause(800);
    println!("        macOS left {:?}", ax::focused_text());
    fix_key();
    holds("ที่ ")
}

fn over_the_line() -> Result<(), String> {
    fresh()?;
    sys::press(sys::RETURN, NONE);
    sys::press(sys::RETURN, NONE);
    hello_and_bubble();
    println!("        macOS left {:?}", ax::focused_text());
    shot("bubble-corrected");
    sys::press(sys::TAB, NONE);
    holds("\n\nสวัสดี")
}

/// The box to try it in, in PhitPup's own window.
fn own_window() -> Result<(), String> {
    english()?;
    pause(1500);
    hello_and_bubble();
    shot("page-try");
    sys::press(sys::TAB, NONE);
    pause(600);
    english()?;
    // Copied, as Accessibility does not show the text of this box.
    for key in [0, 8] {
        sys::press(key, sys::COMMAND); // A, C
        pause(300);
    }
    let got =
        (Command::new("pbpaste").env("LC_CTYPE", "UTF-8").output()).map_err(|e| e.to_string())?;
    match String::from_utf8_lossy(&got.stdout) {
        got if got == "สวัสดี" => Ok(()),
        got => Err(format!("got {got:?}")),
    }
}

/// Where the pictures go, if they are asked for.
static SHOTS: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn shot(name: &str) {
    if let Some(folder) = SHOTS.get() {
        let _ = command("screencapture", &["-x", &format!("{folder}/{name}.png")]);
    }
}

/// Types with PhitPup not running, until TextEdit keeps up: on a Mac just
/// started, the first time takes it seconds. Says how long.
fn warm_up() -> Result<(), String> {
    let start = std::time::Instant::now();
    fresh()?;
    hello();
    let kept_up = (0..10).any(|_| holds("l;ylfu").is_ok());
    println!(
        "TextEdit alone: {:.1} s to show six keys",
        start.elapsed().as_secs_f32()
    );
    if kept_up {
        Ok(())
    } else {
        Err("TextEdit does not take keys, even without PhitPup".into())
    }
}

type Case = fn() -> Result<(), String>;

const MANUAL: &str = "mode = \"manual\"";
const AUTO: &str = "mode = \"auto\"\nswitch_midword = false";
const LINE: &str = "underline = true";

/// With `shots`, a folder, also takes pictures of the bubble and each page.
pub fn run(shots: Option<&str>) -> Result<(), String> {
    println!("allowed: {}, keyboard: {}", sys::allowed(), sys::keyboard());
    if let Some(folder) = shots {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let _ = SHOTS.set(folder.into());
    }
    let cases: [(&str, &str, Option<&str>, Case); 12] = [
        (
            "Shift+Delete fixes, and again puts back",
            MANUAL,
            None,
            by_hand,
        ),
        ("The next letter is Thai", MANUAL, None, goes_on_in_thai),
        (
            "Shift+Delete with nothing to fix",
            MANUAL,
            None,
            nothing_to_fix,
        ),
        (
            "Shift+Delete fixes what is selected",
            MANUAL,
            None,
            selected,
        ),
        ("Space fixes on its own", AUTO, None, on_space),
        ("Tab takes the word in the bubble", "", None, tab_takes),
        (
            "Esc leaves it, and the next Tab is a Tab",
            "",
            None,
            escape_leaves,
        ),
        ("No bubble inside a word", "", None, piece_of_a_word),
        ("Tab takes an underlined word", LINE, None, underlined),
        ("Undone once, offered again", "", None, undone_once),
        ("The Pattachote keyboard", MANUAL, None, pattachote),
        ("It works in its own window", "", Some("try"), own_window),
    ];
    warm_up()?;
    let failed = go(&cases);
    close();
    if shots.is_some() {
        let words = "ignore_words = [\"gdp\", \"mvp\"]\nlearned_words = [\"muj\", \"l;ylfu\"]\n\
                     dismissed_words = [\"covid\"]\noff_apps = [\"com.apple.Music\"]";
        for page in ["start", "fix", "keys", "apps", "words", "app", "menu"] {
            let _running = Running::start(words, Some(page))?;
            pause(1000);
            shot(&format!("page-{page}"));
        }
    }
    if failed == 0 {
        Ok(())
    } else {
        Err(format!("{failed} of {} failed", cases.len()))
    }
}

/// Goes through `cases`; how many failed.
fn go(cases: &[(&str, &str, Option<&str>, Case)]) -> usize {
    let mut failed = 0;
    for (name, settings, page, case) in cases.iter().copied() {
        let result = Running::start(settings, page).and_then(|_running| case());
        match result {
            Ok(()) => println!("  ok    {name}"),
            Err(why) => {
                failed += 1;
                shot(&format!("fail-{failed}"));
                println!("  FAIL  {name}: {why}");
            }
        }
    }
    failed
}

/// On a Mac that corrects words by itself, as most do.
pub fn corrected(shots: Option<&str>) -> Result<(), String> {
    if let Some(folder) = shots {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let _ = SHOTS.set(folder.into());
    }
    let failed = go(&[
        (
            "macOS corrects: Tab takes the word",
            "",
            None,
            over_the_line,
        ),
        (
            "macOS corrects: Space fixes on its own",
            AUTO,
            None,
            on_space,
        ),
        (
            "macOS corrects: Shift+Delete after a space",
            MANUAL,
            None,
            after_macos,
        ),
        (
            "macOS corrects: undone once, offered again",
            "",
            None,
            undone_once,
        ),
    ]);
    if shots.is_some() {
        for page in ["start", "fix"] {
            let _running = Running::start("", Some(page))?;
            pause(1500);
            shot(&format!("corrected-{page}"));
        }
    }
    close();
    if failed == 0 {
        Ok(())
    } else {
        Err(format!("{failed} failed"))
    }
}
