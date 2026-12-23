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

fn script(source: &str) -> Result<String, String> {
    let out = Command::new("osascript")
        .args(["-e", source])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().into());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.strip_suffix('\n').unwrap_or(&text).into())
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
    script(
        "tell application \"TextEdit\"\nactivate\nclose every document saving no\n\
         make new document\nend tell",
    )?;
    pause(800);
    if !sys::switch_to(Lang::English) {
        return Err("no English keyboard is turned on".into());
    }
    pause(300);
    Ok(())
}

fn holds(expected: &str) -> Result<(), String> {
    pause(700);
    let got = script("tell application \"TextEdit\" to get text of document 1")?;
    if got == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {got:?}"))
    }
}

fn hello() {
    for code in HELLO {
        sys::press(code, 0);
        pause(40);
    }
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
    let now = sys::keyboard();
    if !now.contains("Thai") {
        return Err(format!("the keyboard is still {now}"));
    }
    fix_key();
    holds("l;ylfu")
}

fn on_space() -> Result<(), String> {
    fresh()?;
    hello();
    sys::press(sys::SPACE, 0);
    holds("สวัสดี ")
}

fn nothing_to_fix() -> Result<(), String> {
    fresh()?;
    // "a", an arrow, then the key: a plain Delete.
    sys::press(0, 0);
    pause(100);
    sys::press(123, 0);
    pause(100);
    sys::press(124, 0);
    pause(100);
    fix_key();
    holds("")
}

type Case = fn() -> Result<(), String>;

pub fn run() -> Result<(), String> {
    println!("allowed: {}, keyboard: {}", sys::allowed(), sys::keyboard());
    let cases: [(&str, bool, Case); 3] = [
        ("Shift+Delete fixes, and again puts back", false, by_hand),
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
    let _ = script("tell application \"TextEdit\" to close every document saving no");
    if failed == 0 {
        Ok(())
    } else {
        Err(format!("{failed} of {} failed", cases.len()))
    }
}
