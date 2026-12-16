//! Tests of the bubble: its pictures, its timing and where it goes.

use super::*;

/// Writes the bubble over light and dark backgrounds as BMP files into
/// `PHITPUP_PREVIEW_DIR`, to look at without a live desktop:
/// `cargo test -p phitpup preview -- --ignored`
#[test]
#[ignore]
fn preview() {
    let dir = std::path::PathBuf::from(std::env::var("PHITPUP_PREVIEW_DIR").unwrap());
    for (dark, bg) in [(false, 0xF3F3F3u32), (false, 0xFFFFFF), (true, 0x202020)] {
        for (dpi, keep) in [(96, "ไม่ต้องแก้"), (144, "ไม่ต้องแก้"), (144, "Leave it")]
        {
            for (word, badge, name) in [
                ("สวัสดี", "TH", "th"),
                ("hello", "EN", "en"),
                ("good", "EN", "good"),
                ("แม่", "สะกด", "spelling"),
                ("สวัสดี", "สะกด", "slip"),
                ("Hello", "Aa", "caps"),
                ("the", "×2", "doubled"),
            ] {
                let look = Look {
                    word: word.into(),
                    badge,
                    hint: "Tab".into(),
                    keep,
                    dpi,
                    dark,
                };
                let img = render(&look);
                let tone = match (dark, bg) {
                    (true, _) => "dark",
                    (false, 0xFFFFFF) => "white",
                    _ => "light",
                };
                let lang = if keep == "Leave it" { "-en" } else { "" };
                let name = format!("bubble-{tone}-{name}-{dpi}{lang}.bmp");
                write_bmp(&dir.join(name), &img, hex(bg));
            }
        }
        // The language stamp.
        for (n, (text, dpi)) in [
            ("TH", 96),
            ("EN", 96),
            ("TH", 144),
            ("แก้แล้ว · TH", 144),
            ("Fixed · EN", 144),
        ]
        .into_iter()
        .enumerate()
        {
            let (w, h, px, card) = render_stamp(text, dpi, dark);
            let img = Image {
                w,
                h,
                px,
                card,
                keep: card,
            };
            let tone = if dark {
                "dark"
            } else if bg == 0xFFFFFF {
                "white"
            } else {
                "light"
            };
            write_bmp(
                &dir.join(format!("stamp-{tone}-{n}-{dpi}.bmp")),
                &img,
                hex(bg),
            );
        }
    }
}

/// The image composited over `bg`, as a 24-bit bottom-up BMP.
fn write_bmp(path: &std::path::Path, img: &Image, bg: Rgb) {
    let row = (img.w * 3 + 3) & !3;
    let size = 54 + row * img.h;
    let mut f = Vec::with_capacity(size as usize);
    f.extend(b"BM");
    f.extend((size as u32).to_le_bytes());
    f.extend([0u8; 4]);
    f.extend(54u32.to_le_bytes());
    f.extend(40u32.to_le_bytes());
    f.extend(img.w.to_le_bytes());
    f.extend(img.h.to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(24u16.to_le_bytes());
    f.extend([0u8; 24]);
    for y in (0..img.h).rev() {
        for x in 0..img.w {
            let p = img.px[(y * img.w + x) as usize];
            let a = (p >> 24) as f32 / 255.0;
            for (ch, shift) in [(2, 0), (1, 8), (0, 16)] {
                let v = ((p >> shift) & 0xFF) as f32 / 255.0 + bg[ch] * (1.0 - a);
                f.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
        f.resize(f.len() + (row - img.w * 3) as usize, 0);
    }
    std::fs::write(path, f).unwrap();
}
