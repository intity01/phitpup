//! Developer tasks.
//!
//! `cargo xtask gen-layouts` regenerates `crates/phitpup-core/src/layouts/data.rs`
//! from the keyboard layout DLLs that ship with Windows. It reads each DLL's
//! `KbdLayerDescriptor` tables directly, so no layout is loaded into or
//! activated in the user's session.
//!
//! `cargo xtask icons` exports the icon (drawn by `phitpup_core::icon`) to
//! `assets/icon/` for the website and README: an `.ico`, PNGs and a preview.
//!
//! `cargo xtask e2e` checks the built app in a real Notepad with real key
//! presses (see `e2e.rs`); `cargo xtask soak` leaves it running for hours
//! under use and looks for crashes and leaks (see `e2e/soak.rs`).
//!
//! `cargo xtask dpi-shots` draws every PhitPup surface at six screen scales
//! into `tasks/TC-DPI.evidence/shots/` and the settings window preview into
//! `tasks/TC-DPI.evidence/preview/` (see `crates/phitpup/src/window/shots.rs`).
//!
//! `cargo xtask installer-art` draws the installer's side and corner images
//! (red pen on ruled paper, as in the app) into `target/installer-art/`, where
//! `installer/phitpup.iss` picks them up. They are not committed.

mod art;
mod corpus;
mod demo;
#[cfg(windows)]
mod e2e;
mod layouts;
mod msix;
mod train;

use std::path::PathBuf;

use art::installer_art;
use layouts::gen_layouts;
use msix::msix;

/// Training corpora. Downloaded into `corpus/` (not committed); only the model
/// built from them is. (file name, URL, license)
const CORPUS: &[(&str, &str, &str)] = &[
    (
        "tnc_freq.txt",
        "https://raw.githubusercontent.com/PyThaiNLP/pythainlp/dev/pythainlp/corpus/tnc_freq.txt",
        "CC0-1.0 (PyThaiNLP, Thai National Corpus word frequencies)",
    ),
    (
        "en.dic",
        "https://raw.githubusercontent.com/wooorm/dictionaries/main/dictionaries/en/index.dic",
        "SCOWL / Hunspell en, MIT-like (see en.license)",
    ),
    (
        "en.license",
        "https://raw.githubusercontent.com/wooorm/dictionaries/main/dictionaries/en/license",
        "-",
    ),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("gen-layouts") => gen_layouts(),
        Some("fetch-corpus") => fetch_corpus(),
        Some("train-model") => train::train(&root()),
        Some("english-words") => train::english_words(&root()),
        Some("icons") => icons(),
        Some("installer-art") => installer_art(),
        Some("dpi-shots") => dpi_shots(),
        Some("msix") => msix(&args[1..]),
        #[cfg(windows)]
        Some("e2e") => e2e::run(&root(), &args[1..]),
        Some("soak") => e2e::soak(&root(), &args[1..]),
        Some("demo") => demo::run(&root(), &args[1..]),
        Some("eval-detector") => {
            let lexicon = match args.get(1).map(String::as_str) {
                Some("--lexicon") => args
                    .get(2)
                    .and_then(|n| n.parse().ok())
                    .expect("--lexicon <words>"),
                _ => train::THAI_LEXICON,
            };
            train::eval(&root(), lexicon)
        }
        _ => {
            eprintln!(
                "usage: cargo xtask <gen-layouts | fetch-corpus | train-model | english-words | eval-detector | icons | installer-art | dpi-shots | msix | e2e | soak | demo>"
            );
            std::process::exit(2);
        }
    }
}

/// Runs the two ignored drawing tests with their output folders set.
fn dpi_shots() {
    let evidence = root().join("tasks").join("TC-DPI.evidence");
    for (test, folder, var) in [
        ("window::shots::dpi_shots", "shots", "PHITPUP_SHOTS_DIR"),
        (
            "window::tests::window_preview",
            "preview",
            "PHITPUP_PREVIEW_DIR",
        ),
    ] {
        let dir = evidence.join(folder);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the pictures folder");
        let status = std::process::Command::new("cargo")
            .args([
                "test",
                "--release",
                "-p",
                "phitpup",
                "--",
                "--ignored",
                "--exact",
                test,
            ])
            .env(var, &dir)
            .current_dir(root())
            .status()
            .expect("run cargo test");
        assert!(status.success(), "{test} failed");
        let n = std::fs::read_dir(&dir).map_or(0, |d| d.count());
        println!("{n} files in {}", dir.display());
    }
}

fn icons() {
    use phitpup_core::icon::{Tone, ico, images, png, render};
    let dir = root().join("assets").join("icon");
    std::fs::create_dir_all(&dir).expect("create assets/icon/");
    let write = |name: &str, data: &[u8]| {
        std::fs::write(dir.join(name), data).expect("write icon file");
        println!("assets/icon/{name}  ({} bytes)", data.len());
    };
    write("phitpup.ico", &ico(&images(Tone::Active)));
    for size in [16, 24, 32, 48, 64, 128, 256, 512] {
        write(
            &format!("phitpup-{size}.png"),
            &png(&render(size, Tone::Active), size),
        );
    }
    write("phitpup-paused-32.png", &png(&render(32, Tone::Paused), 32));
    write("phitpup.svg", SVG.as_bytes());
}

/// The icon for the web, on the same 120-unit grid as `phitpup_core::icon`
/// (the squircle is approximated with curves).
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120" role="img" aria-label="PhitPup">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#FF8F5E"/>
      <stop offset="1" stop-color="#FF3B1F"/>
    </linearGradient>
    <clipPath id="tile"><path d="M60 0C108 0 120 12 120 60S108 120 60 120 0 108 0 60 12 0 60 0Z"/></clipPath>
  </defs>
  <g clip-path="url(#tile)">
    <rect width="120" height="120" fill="url(#bg)"/>
    <path d="M40 140V54A22 22 0 0 1 62 32H64A22 22 0 0 1 86 54V62" fill="none" stroke="#fff" stroke-width="15" stroke-linecap="round" stroke-linejoin="round"/>
    <circle cx="76" cy="68" r="9.5" fill="none" stroke="#fff" stroke-width="11"/>
    <rect x="92" y="84" width="9" height="22" rx="4.5" fill="#2A0A05"/>
  </g>
</svg>
"##;

/// Cargo's output folder: CARGO_TARGET_DIR, or `.cargo/config.toml`'s.
fn target_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CARGO_TARGET_DIR") {
        return root().join(dir);
    }
    let config =
        std::fs::read_to_string(root().join(".cargo").join("config.toml")).unwrap_or_default();
    let dir = config
        .lines()
        .find_map(|l| l.trim().strip_prefix("target-dir"))
        .and_then(|v| v.split('"').nth(1))
        .unwrap_or("target");
    root().join(dir)
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn fetch_corpus() {
    let dir = root().join("corpus");
    std::fs::create_dir_all(&dir).expect("create corpus/");
    for &(file, url, license) in CORPUS {
        let dest = dir.join(file);
        let ok = std::process::Command::new("curl")
            .args([
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--output",
            ])
            .arg(&dest)
            .arg(url)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "download failed: {url}");
        let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        println!("{file:<14} {size:>9} bytes  {license}");
    }
}
