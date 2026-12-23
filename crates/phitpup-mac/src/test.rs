//! Types into TextEdit as a person would and checks what it then holds.
//! Needs a Mac nobody is using: it takes the keyboard and closes TextEdit.

use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use phitpup_core::model::Lang;

use crate::sys;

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
    fn start(auto: bool) -> Result<Running, String> {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut child = Command::new(me)
            .args(auto.then_some("--auto"))
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        pause(1500);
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

/// An empty document in front, typed into with the English keyboard.
fn fresh() -> Result<(), String> {
    close();
    let file = std::env::temp_dir().join("phitpup-test.txt");
    std::fs::write(&file, "").map_err(|e| e.to_string())?;
    let file = file.to_str().ok_or("the test file has an odd name")?;
    // -F: without the windows it had open last time.
    if !command("open", &["-F", "-a", "TextEdit", file])? {
        return Err("TextEdit did not open".into());
    }
    // Ready once the empty page has the focus.
    let ready = (0..40).any(|_| {
        pause(250);
        sys::focused_text().as_deref() == Some("")
    });
    if !ready {
        return Err(format!("no empty page: {:?}", sys::focused_text()));
    }
    if !sys::select(Lang::English) {
        return Err("no English keyboard is turned on".into());
    }
    pause(300);
    Ok(())
}

/// Waits for the text: a rented Mac can take a second over a few keys. Then
/// looks once more, for keys that come after it.
fn holds(expected: &str) -> Result<(), String> {
    let _ = (0..30).any(|_| {
        pause(100);
        sys::focused_text().as_deref() == Some(expected)
    });
    pause(300);
    match sys::focused_text() {
        Some(got) if got == expected => Ok(()),
        got => Err(format!("expected {expected:?}, got {got:?}")),
    }
}

fn hello() {
    for code in HELLO {
        sys::press(code, false);
        pause(40);
    }
}

fn fix_key() {
    sys::press(sys::DELETE, true);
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
    sys::press(HELLO[0], false);
    holds("สวัสดีส")
}

fn on_space() -> Result<(), String> {
    fresh()?;
    hello();
    sys::press(sys::SPACE, false);
    holds("สวัสดี ")
}

fn nothing_to_fix() -> Result<(), String> {
    fresh()?;
    // "a", an arrow, then the key: a plain Delete.
    sys::press(0, false);
    pause(100);
    sys::press(123, false);
    pause(100);
    sys::press(124, false);
    pause(100);
    fix_key();
    holds("")
}

type Case = fn() -> Result<(), String>;

pub fn run() -> Result<(), String> {
    println!("allowed: {}, keyboard: {}", sys::allowed(), sys::keyboard());
    let cases: [(&str, bool, Case); 4] = [
        ("Shift+Delete fixes, and again puts back", false, by_hand),
        ("The next letter is Thai", false, goes_on_in_thai),
        ("Space fixes on its own", true, on_space),
        ("Shift+Delete with nothing to fix", false, nothing_to_fix),
    ];
    let mut failed = 0;
    for (name, auto, case) in cases {
        let result = Running::start(auto).and_then(|_running| case());
        match result {
            Ok(()) => println!("  ok    {name}"),
            Err(why) => {
                failed += 1;
                println!("  FAIL  {name}: {why}");
            }
        }
    }
    if failed == 0 {
        close(); // left open after a failure, for the picture
    }
    if failed == 0 {
        Ok(())
    } else {
        Err(format!("{failed} of {} failed", cases.len()))
    }
}
