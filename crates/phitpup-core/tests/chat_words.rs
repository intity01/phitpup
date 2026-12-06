//! Words people type on purpose that PhitPup must not get in the way of:
//! Thai chat and slang, English tech words and brands, mixed capitals, and
//! words that are fine twice.
//!
//! Each word is typed one character at a time on Kedmanee and Pattachote,
//! and every suggestion the bubble would show on the way is counted, as is
//! whether Space would fix it in auto mode. The counts may only go down:
//! when a change lowers one, lower its budget here too.

use phitpup_core::{Detector, Fixer, Layout};

const THAI_CHAT: &str = "มั้ย ไหม ป่าว เปล่า คับ ครับ งับ ค่า คะ ค่ะ จ้า จ้ะ น้า นะ อ่ะ อะ เด้อ เนอะ ป้ะ ปะ มะ ม่ะ หรา เหรอ หรอ เหรอะ ชิมิ จุงเบย จึ้ง ฟิน ปัง ชิว ชิล ตึง เริ่ด เกิ้น นอยด์ เทอ เธอ ชั้น ฉัน เค้า เขา ตัวเอง แก มึง กู ไร อะไร ยังไง ไง เปน เป็น จิง จริง ม่าย ไม่ บ่ แม่ง โคตร โครต สาด จัด ๆ อ้าว เอ้า เออ อืม อื้ม อุ๊ย ว้าว เย้ แง ฮือ ฮ่า ฮ่าๆ 555 กร๊าก ถถถ ถถ งือ ฮัลโหล บาย ไลค์ แชร์ เมนต์ คอมเมนต์ อัพ อัปเดต โพสต์ สตอรี่ ไลฟ์ แคปชั่น แฮชแท็ก เพจ กรุ๊ป แอด แอดมิน ทวิต ทวีต ติ๊กต็อก ยูทูบ เฟซ เฟสบุ๊ค ไลน์ เน็ต ไวไฟ แบต ชาร์จ โหลด ดาวน์โหลด อัปโหลด เซฟ เซ็ต เช็ค เช็ก โอเค โอเคร ด่วน ฟรี เทพ โปร มือโปร มือใหม่ เกรียน ติ่ง โอปป้า ชิปเปอร์ เมน แฟนด้อม สตรีม เวิ่น เอ๋อ งง เพลีย เหนื่อย หิว ง่วง ปวดหัว";
const EN_WORDS: &str = "linux ubuntu debian nginx apache python javascript typescript golang rust kotlin swift java ruby php perl bash zsh powershell kubernetes docker podman terraform ansible jenkins gitlab bitbucket jira confluence slack zoom teams discord twitch reddit instagram facebook twitter whatsapp telegram shopee lazada grab foodpanda lineman agoda booking airbnb uber spotify youtube netflix tiktok canva figma notion trello asana miro chatgpt openai anthropic claude gemini copilot midjourney nvidia amd intel samsung xiaomi oppo vivo huawei realme lenovo asus acer dell msi logitech razer steam valorant roblox minecraft fortnite genshin pubg rov dota csgo emoji gif meme selfie vlog podcast webinar login logout signup username password email inbox spam bot chatbot api backend frontend devops fullstack dev prod repo commit merge rebase debug deploy localhost json yaml csv regex async await npm yarn pnpm webpack vite react vue angular svelte nextjs nuxt django flask laravel spring";
const CAPS: &str = "iPhone iPad iOS macOS eBay iMac iCloud McDonald's YouTube TikTok LinkedIn PowerPoint JavaScript TypeScript GitHub PlayStation pH kWh mRNA dB mAh MHz GHz NASA COVID BTS BNK48 KBank SCB PTT AIS DTAC TRUE OK USB-C";
const DOUBLES: &str = "that that|had had|bye bye|no no|so so|very very|ha ha|go go|is is|the the|เร็ว เร็ว|มาก มาก|ไป ไป|นะ นะ|ค่ะ ค่ะ|ดี ดี";
const THAI_OFFICE: &str = "คอนเฟิร์ม รีเช็ก รีเช็ค สลิป สแกน พร้อมเพย์ มอนิ่ง ซัพพอร์ต เบรค รีวิว เดดไลน์ โปรเจกต์ โปรเจค มีตติ้ง มิตติ้ง ฟีดแบ็ก ฟีดแบค สไลด์ แคป แท็ก พิน แชต แชท ไฟล์ ลิงก์ ลิ้ง เมล อีเมล บรีฟ ดีล เทสต์ บั๊ก ดีเลย์ แคนเซิล รีฟันด์ ปักหมุด คิวอาร์ แอป แอพ คอนแทค เทมเพลต คอนเทนต์ ดราฟต์ ดราฟ แลค แล็ก โอนไว ออฟฟิศ ออนไลน์ ออฟไลน์ ดาต้า โฟลเดอร์ สเปรดชีต เบราว์เซอร์ พาสเวิร์ด ยูสเซอร์ โค้ด เซิร์ฟเวอร์ อัปเดต ดาวน์โหลด โน้ต ช็อต คอล ซูม ทีมส์ สแล็ก แชตบอต แพลตฟอร์ม สตาร์ทอัพ สแตนด์บาย เอาต์ซอร์ส เอไอ พรอมพ์";
const EN_OFFICE_AI: &str = "kbank kplus krungsri promptpay truemoney thaipost kerry lalamove capcut excel powerpoint outlook onedrive sharepoint onenote gdrive gsheets gdocs gslides gmeet airtable clickup linear loom deepseek perplexity grok cursor windsurf vercel supabase prisma tailwind cloudflare omise lineoa grabfood shopeepay lotuss makro bigc watsons uniqlo ikea decathlon iconsiam excalidraw raycast alacritty wezterm neovim vscode jetbrains scb ttb bbl ais dtac trueid truemove indrive jnt dhl fedex thaismile nokair airasia tripadvisor wongnai robinhood gopay notebooklm elevenlabs pdpa dbd gsb uob spx nbtc nhso cvv ebitda";

/// Words that auto mode wrongly fixes today. Every one is a bug; remove a
/// word here once it is left alone.
const KNOWN_AUTO: &[&str] = &[];

/// The words in `items` the bubble suggests fixing at some point while they
/// are typed, and those auto mode fixes on Space.
fn hits(d: &Detector, items: &[&str]) -> (Vec<String>, Vec<String>) {
    let (mut suggested, mut auto) = (Vec::new(), Vec::new());
    for w in items {
        let mut f = Fixer::new();
        (f.slips, f.typos, f.spelling) = (true, true, true);
        let mut typed = String::new();
        for c in w.chars() {
            f.typed(&c.to_string());
            typed.push(c);
            if let Some(s) = f.suggestion(d, &[]) {
                suggested.push(format!("{w} @{typed} -> {} ({:?})", s.edit.insert, s.kind));
                break;
            }
        }
        let mut f = Fixer::new();
        (f.typos, f.spelling) = (true, true);
        f.typed(w);
        if let Some(e) = f.auto(d, " ", |_| false, &[]) {
            auto.push(format!("{w} -> {}", e.insert.trim_end()));
        }
    }
    (suggested, auto)
}

/// (layout, list, words, how many the bubble may suggest fixing)
fn cases() -> Vec<(&'static str, &'static str, Vec<&'static str>, usize)> {
    let words = |s: &'static str| s.split(' ').collect::<Vec<_>>();
    let doubles = DOUBLES.split('|').collect::<Vec<_>>();
    vec![
        ("Kedmanee", "Thai chat", words(THAI_CHAT), 0),
        ("Kedmanee", "Thai office", words(THAI_OFFICE), 0),
        ("Kedmanee", "English tech", words(EN_WORDS), 1),
        ("Kedmanee", "English office/AI", words(EN_OFFICE_AI), 9),
        ("Kedmanee", "capitals", words(CAPS), 2),
        ("Kedmanee", "doubles", doubles.clone(), 1),
        ("Pattachote", "Thai chat", words(THAI_CHAT), 1),
        ("Pattachote", "Thai office", words(THAI_OFFICE), 3),
        ("Pattachote", "English tech", words(EN_WORDS), 8),
        ("Pattachote", "English office/AI", words(EN_OFFICE_AI), 9),
        ("Pattachote", "capitals", words(CAPS), 2),
        ("Pattachote", "doubles", doubles, 1),
    ]
}

fn detector(layout: &str) -> Detector {
    let thai = match layout {
        "Kedmanee" => Layout::kedmanee(),
        _ => Layout::pattachote(),
    };
    Detector::new(&Layout::us_qwerty(), &thai)
}

#[test]
fn chat_and_brands_are_rarely_suggested() {
    let mut over = Vec::new();
    for (layout, list, words, budget) in cases() {
        let (suggested, _) = hits(&detector(layout), &words);
        if suggested.len() > budget {
            over.push(format!(
                "{layout} {list}: {} suggested, budget {budget}\n    {}",
                suggested.len(),
                suggested.join("\n    ")
            ));
        } else if suggested.len() < budget {
            println!(
                "{layout} {list}: {} < budget {budget}; lower it",
                suggested.len()
            );
        }
    }
    assert!(over.is_empty(), "\n{}", over.join("\n"));
}

#[test]
fn auto_mode_leaves_them_alone() {
    let mut new = Vec::new();
    let mut fixed = std::collections::BTreeSet::new();
    for (layout, list, words, _) in cases() {
        let (_, auto) = hits(&detector(layout), &words);
        for a in auto {
            let word = a.split(" -> ").next().unwrap().to_string();
            if KNOWN_AUTO.contains(&word.as_str()) {
                fixed.insert(word);
            } else {
                new.push(format!("{layout} {list}: {a}"));
            }
        }
    }
    assert!(
        new.is_empty(),
        "auto mode fixes words typed on purpose:\n{}",
        new.join("\n")
    );
    let gone: Vec<_> = KNOWN_AUTO.iter().filter(|w| !fixed.contains(**w)).collect();
    assert!(
        gone.is_empty(),
        "no longer fixed, remove from KNOWN_AUTO: {gone:?}"
    );
}

/// Short words typed every day, in chat and at work.
const EN_EVERYDAY: &str = "lol lmao omg btw idk tbh imo fyi asap brb afk nvm thx pls plz okay yep nope sup bro dude haha cool nice cya noob meme emoji cpu gpu ram ssd usb hdmi wifi vpn dns http https html css php sql api sdk ide cli gui ios json yaml xml csv pdf png jpg gif svg zip exe msi dll url git npm repo admin login email inbox online app apps faq todo fps ping lag got fix zoom gmail cloud";

/// How many of `words`, typed in the other layout, auto mode fixes back.
fn fixed_back(d: &Detector, words: &[&str], to: phitpup_core::Direction) -> (usize, Vec<String>) {
    use phitpup_core::Direction;
    let back = match to {
        Direction::ToThai => Direction::ToEnglish,
        Direction::ToEnglish => Direction::ToThai,
    };
    let (mut n, mut missed) = (0, Vec::new());
    for w in words {
        let typed = d.convert(w, back);
        let mut f = Fixer::new();
        (f.typos, f.spelling) = (true, true);
        f.typed(&typed);
        match f.auto(d, " ", |_| false, &[]) {
            Some(e) if e.insert.trim_end() == *w => n += 1,
            _ => missed.push(format!("{w} ({typed})")),
        }
    }
    (n, missed)
}

/// Everyday words typed in the wrong layout are fixed in auto mode. The
/// floors may only go up: when a change raises a count, raise it here too.
#[test]
fn everyday_words_in_the_wrong_layout_are_fixed() {
    use phitpup_core::Direction;
    let words = |s: &'static str| {
        s.split(' ')
            .filter(|w| w.chars().count() >= 3)
            .collect::<Vec<_>>()
    };
    let mut under = Vec::new();
    for (layout, list, items, to, floor) in [
        (
            "Kedmanee",
            "Thai chat",
            words(THAI_CHAT),
            Direction::ToThai,
            118,
        ),
        (
            "Kedmanee",
            "Thai office",
            words(THAI_OFFICE),
            Direction::ToThai,
            71,
        ),
        (
            "Kedmanee",
            "English tech",
            words(EN_WORDS),
            Direction::ToEnglish,
            143,
        ),
        (
            "Kedmanee",
            "English office/AI",
            words(EN_OFFICE_AI),
            Direction::ToEnglish,
            69,
        ),
        (
            "Kedmanee",
            "English everyday",
            words(EN_EVERYDAY),
            Direction::ToEnglish,
            79,
        ),
        (
            "Pattachote",
            "Thai chat",
            words(THAI_CHAT),
            Direction::ToThai,
            114,
        ),
        (
            "Pattachote",
            "Thai office",
            words(THAI_OFFICE),
            Direction::ToThai,
            70,
        ),
        (
            "Pattachote",
            "English tech",
            words(EN_WORDS),
            Direction::ToEnglish,
            144,
        ),
        (
            "Pattachote",
            "English office/AI",
            words(EN_OFFICE_AI),
            Direction::ToEnglish,
            58,
        ),
        (
            "Pattachote",
            "English everyday",
            words(EN_EVERYDAY),
            Direction::ToEnglish,
            82,
        ),
    ] {
        let (n, missed) = fixed_back(&detector(layout), &items, to);
        println!(
            "{layout} {list}: {n} of {} fixed; missed {}",
            items.len(),
            missed.join(" ")
        );
        if n < floor {
            under.push(format!("{layout} {list}: {n} fixed, floor {floor}"));
        } else if n > floor {
            println!("  {n} > floor {floor}; raise it");
        }
    }
    assert!(under.is_empty(), "\n{}", under.join("\n"));
}
