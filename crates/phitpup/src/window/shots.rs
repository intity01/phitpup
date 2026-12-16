//! Every surface drawn at each screen scale, for `cargo xtask dpi-shots`:
//! the settings window, the bubble, the underline, the tray icon and its
//! menu (light, dark and high contrast), in Thai and English, at an explicit DPI (nothing here asks the host screen).
//! BMP files and `shots.json` go into `PHITPUP_SHOTS_DIR`, where
//! `tasks/TC-DPI-verify.py` checks them.

use std::fmt::Write as _;
use std::path::Path;

use phitpup_core::config::{Config, Language};
use phitpup_core::icon::{Tone, render as icon};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{DeleteDC, DeleteObject, SelectObject};

use super::render::{canvas, draw};
use super::tests::{test_win, write_bmp};
use super::theme::{H, W};
use super::{Page, menu};
use crate::{bubble, dpi, underline};

const DPIS: [u32; 6] = [96, 120, 144, 168, 192, 240];

/// Premultiplied BGRA over an opaque `bg` (0xRRGGBB), as 0x00RRGGBB.
fn over(px: &[u32], bg: u32) -> Vec<u32> {
    px.iter()
        .map(|&p| {
            let a = p >> 24;
            let mut out = 0;
            for shift in [0, 8, 16] {
                let v = ((p >> shift) & 0xFF) + ((bg >> shift) & 0xFF) * (255 - a) / 255;
                out |= v.min(255) << shift;
            }
            out
        })
        .collect()
}

/// Bounding box of the text: where `with` differs from `plain`.
fn ink(plain: &[u32], with: &[u32], w: i32) -> RECT {
    let mut r = RECT {
        left: i32::MAX,
        top: i32::MAX,
        right: -1,
        bottom: -1,
    };
    for (i, (&a, &b)) in plain.iter().zip(with).enumerate() {
        let d = |s: u32| ((a >> s) & 0xFF).abs_diff((b >> s) & 0xFF);
        if d(0).max(d(8)).max(d(16)) > 0x20 {
            let (x, y) = (i as i32 % w, i as i32 / w);
            r.left = r.left.min(x);
            r.top = r.top.min(y);
            r.right = r.right.max(x + 1);
            r.bottom = r.bottom.max(y + 1);
        }
    }
    r
}

fn rect(r: RECT) -> String {
    format!("[{}, {}, {}, {}]", r.left, r.top, r.right, r.bottom)
}

/// `cargo test --release -p phitpup dpi_shots -- --ignored`
#[test]
#[ignore]
fn dpi_shots() {
    let dir = std::path::PathBuf::from(std::env::var("PHITPUP_SHOTS_DIR").unwrap());
    let mut meta = String::from("[\n");
    let mut add = |file: &str, surface: &str, dpi: u32, w: i32, h: i32, extra: &str| {
        let _ = writeln!(
            meta,
            "  {{\"file\": \"{file}\", \"surface\": \"{surface}\", \"dpi\": {dpi}, \"w\": {w}, \"h\": {h}{extra}}},"
        );
    };
    let c = Config::default();
    for dpi in DPIS {
        let s = dpi as f32 / 96.0;
        for (lang, language) in [("th", Language::Thai), ("en", Language::English)] {
            crate::i18n::set(language);
            let mut win = test_win(Page::General, dpi, false, 0.0);
            win.mouse = None;
            win.kb = None;
            let (w, h) = ((W * s).round() as i32, (H * s).round() as i32);
            let file = format!("window-{lang}-{dpi}.bmp");
            // SAFETY: a memory DC and DIB made and freed here.
            unsafe {
                let (mem, bmp, old, px) = canvas(std::ptr::null_mut(), w, h);
                draw(&mut win, &c, mem, px, w, h);
                write_bmp(&dir.join(&file), px, w, h);
                SelectObject(mem, old);
                DeleteObject(bmp);
                DeleteDC(mem);
            }
            add(&file, &format!("window-{lang}"), dpi, w, h, "");
        }
        for (name, word, badge, keep) in [
            ("en", "hello", "EN", "Leave it"),
            ("th1", "ญี่ปุ่น", "TH", "ไม่ต้องแก้"),
            ("th2", "ปั้น", "TH", "ไม่ต้องแก้"),
            ("th3", "ฎีกา", "TH", "ไม่ต้องแก้"),
        ] {
            let look = bubble::Look {
                word: word.into(),
                badge,
                hint: "Tab".into(),
                keep,
                dpi,
                dark: false,
            };
            let img = bubble::render(&look);
            let off = dpi::OFF_CARD.get();
            let ink = bubble::LAST_PLAIN.with_borrow(|p| ink(p, &img.px, img.w));
            let file = format!("bubble-{name}-{dpi}.bmp");
            write_bmp(&dir.join(&file), &over(&img.px, 0xF3F3F3), img.w, img.h);
            let extra = format!(
                ", \"card\": {}, \"ink\": {}, \"off_card\": {off}",
                rect(img.card),
                rect(ink)
            );
            add(&file, &format!("bubble-{name}"), dpi, img.w, img.h, &extra);
        }
        // The "fixed" stamp, both languages (its pill has round ends).
        for (name, text) in [("en", "Fixed"), ("th", "แก้แล้ว")] {
            let (w, h, px, pill) = bubble::render_stamp(text, dpi, false);
            let off = dpi::OFF_CARD.get();
            let (left, top, right, bottom) = dpi::INK.get();
            let ink = RECT {
                left,
                top,
                right,
                bottom,
            };
            let file = format!("stamp-{name}-{dpi}.bmp");
            write_bmp(&dir.join(&file), &over(&px, 0xF3F3F3), w, h);
            let extra = format!(
                ", \"pill\": {}, \"ink\": {}, \"off_card\": {off}",
                rect(pill),
                rect(ink)
            );
            add(&file, &format!("stamp-{name}"), dpi, w, h, &extra);
        }
        // The tray menu with the keyboard on "Fix automatically".
        for (lang, language) in [("th", Language::Thai), ("en", Language::English)] {
            crate::i18n::set(language);
            let m = menu::tests::sample(false);
            let on = menu::tests::entry_of(&m, crate::tray::CMD_AUTO);
            // High contrast as Windows' "Night sky" theme sets it.
            let night = menu::Look::contrast(0x000000, 0xFFFFFF, 0xFFEB1A, 0x000000, 0x3FF23F);
            for (theme, look) in [
                ("light", menu::Look::LIGHT),
                ("dark", menu::Look::DARK),
                ("contrast", night),
            ] {
                let pic = menu::render(&m, dpi, &look, Some(on));
                let file = format!("menu-{lang}-{theme}-{dpi}.bmp");
                write_bmp(&dir.join(&file), &pic.px, pic.w, pic.h);
                add(
                    &file,
                    &format!("menu-{lang}-{theme}"),
                    dpi,
                    pic.w,
                    pic.h,
                    "",
                );
            }
        }
        // A word 80 px wide and 20 px tall at 100 %, on two lines.
        let px = |v: f32| (v * s).round() as i32;
        let rects = [
            RECT {
                left: 0,
                top: 0,
                right: px(80.0),
                bottom: px(20.0),
            },
            RECT {
                left: 0,
                top: px(24.0),
                right: px(50.0),
                bottom: px(44.0),
            },
        ];
        let line = underline::render(&rects, s, false);
        let file = format!("underline-{dpi}.bmp");
        write_bmp(&dir.join(&file), &over(&line.px, 0xFFFFFF), line.w, line.h);
        add(&file, "underline", dpi, line.w, line.h, "");

        // What `dpi::tray_size` draws for a taskbar at this scale.
        let size = dpi::small_icon(dpi);
        let rgba = icon(size as u32, Tone::Active);
        let premul: Vec<u32> = rgba
            .chunks_exact(4)
            .map(|p| {
                let a = p[3] as u32;
                let pm = |v: u8| v as u32 * a / 255;
                pm(p[2]) | pm(p[1]) << 8 | pm(p[0]) << 16 | a << 24
            })
            .collect();
        let file = format!("tray-{dpi}.bmp");
        write_bmp(&dir.join(&file), &over(&premul, 0x202020), size, size);
        add(&file, "tray", dpi, size, size, "");
    }
    let meta = meta.trim_end_matches(",\n").to_string() + "\n]\n";
    std::fs::write(Path::new(&dir).join("shots.json"), meta).unwrap();
}

/// GDI objects this process holds now.
fn gdi_objects() -> u32 {
    use windows_sys::Win32::System::Threading::{
        GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources,
    };
    // SAFETY: plain query on our own process.
    unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
}

/// Drawing the bubble and the stamp gives back every GDI object it makes
/// (a font still selected when deleted would stay, one per draw).
#[test]
fn bubble_draws_free_their_gdi_objects() {
    let look = bubble::Look {
        word: "ญี่ปุ่น".into(),
        badge: "TH",
        hint: "Tab".into(),
        keep: "Leave it",
        dpi: 144,
        dark: false,
    };
    let _ = bubble::render(&look);
    let _ = bubble::render_stamp("Fixed", 144, false);
    let before = gdi_objects();
    for _ in 0..200 {
        let _ = bubble::render(&look);
        let _ = bubble::render_stamp("Fixed", 144, false);
    }
    let after = gdi_objects();
    assert!(
        after <= before + 4,
        "GDI objects {before} -> {after} over 200 draws"
    );
}

/// Draws the bubble at 144 DPI in this process (after a stamp at 120 DPI if
/// `PHITPUP_STAMP_FIRST` is set) and prints a hash of its pixels; run by
/// [`stamp_leaves_later_bubbles_alone`] in a fresh process each time.
#[test]
#[ignore]
fn stamp_child() {
    use std::hash::{Hash, Hasher};
    if std::env::var_os("PHITPUP_STAMP_FIRST").is_some() {
        let _ = bubble::render_stamp("แก้แล้ว", 120, false);
    }
    let img = bubble::render(&bubble::Look {
        word: "ญี่ปุ่น".into(),
        badge: "TH",
        hint: "Tab".into(),
        keep: "ไม่ต้องแก้",
        dpi: 144,
        dark: false,
    });
    let mut h = std::collections::hash_map::DefaultHasher::new();
    img.px.hash(&mut h);
    println!("PIXELS={:x}", h.finish());
}

/// Drawing the stamp leaves later bubbles as they were. GDI fixes how a
/// font maps the first time it is used, so each case runs in a fresh
/// process: asking the Medium face for a weight it does not have (600) made
/// GDI draw the stamp's Thai, and bubbles after it, with the wrong letters.
#[test]
fn stamp_leaves_later_bubbles_alone() {
    let run = |stamp_first: bool| {
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "window::shots::stamp_child",
            "--ignored",
            "--nocapture",
        ]);
        if stamp_first {
            cmd.env("PHITPUP_STAMP_FIRST", "1");
        }
        let out = String::from_utf8_lossy(&cmd.output().unwrap().stdout).into_owned();
        out.lines()
            .find_map(|l| l.strip_prefix("PIXELS=").map(str::to_owned))
            .unwrap()
    };
    assert_eq!(run(false), run(true), "the bubble changed after a stamp");
}
