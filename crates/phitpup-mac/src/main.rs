//! PhitPup for the Mac: a trial of the part that reads keys and fixes words.
//!
//! It has no bubble, menu or settings window yet. Shift+Delete fixes the last
//! word (again: one more word back, then undo), and with `--auto` a word is
//! also fixed on Space. `phitpup-mac test` types into TextEdit and checks
//! what it holds; `phitpup-mac thai` adds the Thai keyboard for that test.
//!
//! macOS has no window-message world to mirror, so little of the Windows
//! program carries over; the words, the model and the fixing are the shared
//! `phitpup-core`.

#[cfg(target_os = "macos")]
mod keys;
#[cfg(target_os = "macos")]
mod sys;
#[cfg(target_os = "macos")]
mod test;

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("test") => test::run(),
        Some("thai") => sys::enable_thai(),
        None | Some("--auto") => keys::run(!args.is_empty()),
        Some(other) => Err(format!("unknown: {other}")),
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
