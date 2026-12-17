//! `cargo xtask demo`: real recordings of PhitPup for the promo videos.
//!
//! `cargo xtask demo words` plays every scene through PhitPup's detector,
//! offline, and fails if a scene waits for a fix the detector would not
//! make (see `demo/words.rs`). `cargo xtask demo list` names the scenes.
//!
//! `xtask demo take <scene> --exe <phitpup.exe> --out <folder>` records one
//! take: it starts that PhitPup with settings of its own, opens the window,
//! starts ffmpeg on the whole screen, and types the scene with `SendInput`
//! at a person's pace in the wrong layout, waiting for the real bubble or
//! stamp before pressing Tab, Space or Shift+Backspace. Next to the video it
//! writes `<take>.jsonl`, a line per key, per bubble shown or hidden, and the
//! text read back from the field at the end. A black flash at the start and
//! the end of each take marks the log's clock in the video. It is meant to
//! run inside Windows Sandbox (see `promo/preview/stage/`), never on a desktop
//! someone is using: it takes the keyboard and mouse for about half a minute.

mod scenes;
#[cfg(windows)]
mod screen;
#[cfg(windows)]
mod take;
mod words;

use std::path::Path;

pub fn run(root: &Path, args: &[String]) {
    let code = match args.first().map(String::as_str) {
        Some("words") => words::check(),
        Some("list") => {
            for s in scenes::SCENES {
                println!(
                    "{:8} {:?} mode={} -> {:?}",
                    s.name, s.target, s.mode, s.text
                );
            }
            0
        }
        #[cfg(windows)]
        Some("take") => take::run(root, &args[1..]),
        _ => {
            eprintln!(
                "usage: cargo xtask demo <words | list | take <scene> --exe <phitpup.exe> --out <folder> [--lang th|en]>"
            );
            2
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_scene_plays_through_the_detector() {
        for s in super::scenes::SCENES {
            if let Err(e) = super::words::play(s) {
                panic!("{}: {e}", s.name);
            }
        }
    }

    #[test]
    fn thai_is_typed_with_its_kedmanee_keys() {
        assert_eq!(super::words::us_keys("สวัสดี"), "l;ylfu");
        assert_eq!(super::words::us_keys("ok 10"), "ok 10");
    }
}
