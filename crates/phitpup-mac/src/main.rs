//! PhitPup for the Mac (a trial): fixes words typed with the wrong keyboard.
//!
//! One thread watches the keys ([`keys`]) and never waits for anything; the
//! main one shows the bubble, the menu and the window ([`ui`]) and asks the
//! app in front where its text is ([`ax`]). The words, the model and the
//! fixing are the shared `phitpup-core`.
//!
//! `phitpup-mac test` types into TextEdit and checks what it holds, and
//! `test-browsers` does so in Safari and Chrome;
//! `phitpup-mac thai` adds the Thai keyboard for that test; `--page` opens
//! the window on a page, or the menu.

#[cfg(target_os = "macos")]
mod apps;
#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
mod bubble;
#[cfg(target_os = "macos")]
mod host;
#[cfg(target_os = "macos")]
mod keys;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod settings;
#[cfg(target_os = "macos")]
mod sys;
#[cfg(target_os = "macos")]
mod test;
#[cfg(target_os = "macos")]
mod ui;
#[cfg(target_os = "macos")]
mod window;

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("test") => test::run(args.get(1).map(String::as_str)),
        Some("thai") => sys::enable_thai(),
        Some("test-corrected") => test::corrected(args.get(1).map(String::as_str)),
        Some("test-browsers") => test::browsers(
            args.get(1).map(String::as_str),
            args.get(2).map(String::as_str),
        ),
        Some("--page") => ui::run(args.get(1).cloned()),
        // Finder may add an argument of its own.
        _ => ui::run(None),
    };
    match done {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("[phitpup] {why}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("phitpup-mac runs on macOS; on Windows use phitpup");
}
