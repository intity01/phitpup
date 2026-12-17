"""Writes the edit lists in promo/preview/edl/ from the takes in raw/.

Usage: python promo/preview/tools/plan.py

One plan for both languages, so the Thai and English trailers show the
same scenes in the same order (each from a take recorded in that language). Each shot runs at 1.0x from just before the first key to
just before the closing flash, so every bubble plays whole and nothing is
sped up or cut inside a take.
"""

import json
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import beats as B  # noqa: E402
import edl as E  # noqa: E402

PREVIEW = pathlib.Path(__file__).resolve().parents[1]
RAW = PREVIEW / "raw"
MUSIC = "music/キラキラアイドル.mp3"
STORE = "apps.microsoft.com/detail/9pdr0bqr0ll2"
LOGO = "assets/icon/phitpup-256.png"

# crops in raw pixels: (x, y) per picture shape; sizes keep each format's aspect
SIZE = {"store": (960, 540), "square": (640, 640), "short": (600, 600)}
WHERE = {
    "note": {"store": (340, 160), "square": (340, 150), "short": (330, 150)},
    "search": {"store": (350, 150), "square": (350, 120), "short": (340, 140)},
    "chat": {"store": (330, 330), "square": (360, 250), "short": (370, 340)},
    "menu": {"store": (960, 539), "square": (1240, 420), "short": (1020, 330)},
    "settings": {"store": (160, 60), "square": (520, 170), "short": (510, 150)},
}
# wider shots where the window is big or near the caption
WIDE = {("settings", "store"): (1600, 900), ("chat", "store"): (1280, 720),
        ("chat", "square"): (800, 800)}

TEXT = {
    "open": ("ลืมเปลี่ยนภาษา?\nให้ *ผิดปุ๊บ* ช่วยแก้", "Forgot to switch languages?\nLet *PhitPup* fix it"),
    "notepad": ("คำที่ถูกเด้งขึ้นมา กด *Tab* แก้เลย", "The word you meant pops up · press *Tab*"),
    "search": ("ค้นหาบนเว็บผิดภาษา? กด *Tab*", "Wrong language in a web search? Press *Tab*"),
    "chat": ("พิมพ์*แชต*ก็แก้ได้ (หน้าตัวอย่าง)", "Works when you *chat* too (demo page)"),
    "hotkey": ("ลืมกด Tab? *Shift + Backspace* แก้ย้อนทีละคำ", "Missed Tab? *Shift + Backspace* fixes words back, one by one"),
    "auto": ("ตั้งให้*แก้เอง*ตอนพิมพ์ ไม่ต้องกด Tab", "Or let it fix words *as you type*, no Tab"),
    "menu": ("คลิกขวาไอคอนข้างนาฬิกา *เลือก*วิธีแก้", "*Right-click* the icon by the clock to switch"),
    "settings": ("ตั้งค่าได้ทั้งภาษา*ไทย*และอังกฤษ", "Settings in both *Thai* and English"),
    "end": ("*ผิดปุ๊บ* ใช้ฟรี ไม่ต้องต่อเน็ต", "*PhitPup* · free, works offline"),
    "get": (STORE, STORE),
    "thumb": ("ลืมเปลี่ยนภาษา? ให้ *ผิดปุ๊บ* แก้เลย", "Forgot to switch languages? *PhitPup* fixes it"),
    "order": ("พิมพ์ เ สองตัว ก็แก้เป็น *แ* ให้", None),
    "caps": ("ลืมปิด Caps Lock หรือพิมพ์*คำซ้ำ* ก็แก้ให้", None),
    "loop-auto": ("*แก้เอง*ตอนพิมพ์ ไม่ต้องกด Tab", None),
}
WORDS = {"auto": ["สวัสดี"], "hotkey": ["สวัสดี", "วันนี้ว่างไหม"], "notepad": ["สวัสดี", "call"], "search": ["weather"], "chat": ["ได้เลย"], "order": ["แผนงาน"], "caps": ["Hello", "the"]}


def take(scene, lang):
    found = sorted(RAW.glob(f"{scene}-{lang}-*.jsonl"))
    if len(found) != 1:
        raise SystemExit(f"want one {scene}-{lang} take in raw/, found {len(found)}")
    return found[0].stem


def span(name):
    """From 0.9 s before the first key (never in the opening flash) to 0.25 s
    before the closing flash."""
    ev = E.events(RAW, name)
    off = E.offset(RAW, name)
    keys = [e["t"] + off for e in ev if e["ev"] in ("key", "click")]
    (_, opened), (end, _) = E.flashes(RAW, name)
    return round(max(keys[0] - 0.9, opened + 0.05), 2), round(end - 0.25, 2)


def room(name):
    """How far a shot's start may move: after the opening flash, and at least
    0.3 s before the first key."""
    ev = E.events(RAW, name)
    off = E.offset(RAW, name)
    keys = [e["t"] + off for e in ev if e["ev"] in ("key", "click")]
    (_, opened), _ = E.flashes(RAW, name)
    return opened + 0.05, keys[0] - 0.3


def on_beat(shots, card_min):
    """Move each shot's start (never its end, never into the typing) so every
    cut lands on a beat of the music, on the first beat of a bar where the room
    allows; the end card runs to the next bar line. Returns (shots, card seconds)."""
    b = B.beats(PREVIEW / MUSIC)
    cut = lambda k: round(k * b["period"] * E.FPS)  # frame of beat k
    k, out = 0, []
    for s in shots:
        lo, hi = room(s["take"])
        fits = []
        for n in range(1, 400):
            na = s["to"] - (cut(k + n) - cut(k)) / E.FPS
            if na < lo:
                break
            if na <= hi:
                fits.append(((k + n) % 4 != 0, abs(na - s["from"]), n, na))
        if not fits:
            raise SystemExit(f"{s['take']}: no beat fits between {lo:.2f} and {hi:.2f} s")
        _, _, n, na = min(fits)
        out.append(s | {"from": round(na, 4)})
        k += n
    n = 1
    while (cut(k + n) - cut(k)) / E.FPS < card_min or (k + n) % 4:
        n += 1
    return out, (cut(k + n) - cut(k)) / E.FPS


def crop(place, fmt):
    w, h = WIDE.get((place, fmt)) or SIZE[fmt]
    x, y = WHERE[place][fmt]
    return [x, y, w, h]


def shot(scene, lang, fmt, text_key=None, place="note", keys=True):
    i = 0 if lang == "th" else 1
    name = take(scene, lang)
    a, b = span(name)
    return {"take": name, "from": a, "to": b, "crop": crop(place, fmt), "speed": 1.0,
            "caption": TEXT[text_key or scene][i], "keys": keys}


def tray(lang, fmt):
    """The menu, then the settings window it opens: one take, no time skipped."""
    i = 0 if lang == "th" else 1
    name = take("tray", lang)
    ev = E.events(RAW, name)
    off = E.offset(RAW, name)
    a, b = span(name)
    opened = next(e["t"] for e in ev if e["ev"] == "shown" and e["window"] == "PhitPupSettings") + off
    cut = round(opened - 0.1, 2)
    return [
        {"take": name, "from": a, "to": cut, "crop": crop("menu", fmt), "speed": 1.0, "caption": TEXT["menu"][i], "keys": False,
         "caption_at": "top"},
        {"take": name, "from": cut, "to": b, "crop": crop("settings", fmt), "speed": 1.0, "caption": TEXT["settings"][i], "keys": False},
    ]


def end_card(lang, seconds):
    i = 0 if lang == "th" else 1
    return {"card": TEXT["end"][i], "sub": TEXT["get"][i], "logo": LOGO, "seconds": seconds,
            "badge": f"promo/preview/badge/{'th' if i == 0 else 'en-us'}-dark.png"}


def fixes(lang, scenes):
    return [{"take": take(s, lang), "word": w} for s in scenes for w in WORDS.get(s, [])]


def store(lang):
    i = 0 if lang == "th" else 1
    note = take("notepad", lang)
    a, _ = span(note)
    clips = [{"card": TEXT["open"][i], "seconds": 2.5}]
    clips += [shot("notepad", lang, "store"), shot("search", lang, "store", place="search"),
              shot("chat", lang, "store", place="chat"), shot("hotkey", lang, "store")]
    clips += tray(lang, "store")
    clips.append(end_card(lang, 4.0))
    moment = E.moments(RAW, note)[0]
    return {
        "output": f"store-{lang}.mp4", "format": "store", "lang": lang, "audio": "silent", "clips": clips,
        "thumbnail": {"take": note, "at": round((moment[0] + moment[1]) / 2 + 0.3, 2), "crop": crop("note", "store"),
                      "caption": TEXT["thumb"][i]},
        "fixes": fixes(lang, ["notepad", "search", "chat", "hotkey"]),
    }


def loop(scene, out, text_key):
    return {"output": f"loop-{out}.mp4", "format": "square", "lang": "th", "audio": "silent",
            "clips": [shot(scene, "th", "square", text_key)], "fixes": fixes("th", [scene])}


def short(n, title, shots):
    shots, card = on_beat(shots, 2.4)
    music = {"music": MUSIC, "gain_db": -1, "from": round(B.beats(PREVIEW / MUSIC)["first"], 4)}
    bar = round(4 * B.beats(PREVIEW / MUSIC)["period"], 5)
    return {"output": f"short-{n}.mp4", "format": "short", "lang": "th", "audio": music, "bar": bar,
            "title": title, "clips": shots + [end_card("th", card)],
            "fixes": fixes("th", [s["take"].split("-")[0] for s in shots])}


def main():
    edls = [store("th"), store("en"),
            loop("auto", "auto", "loop-auto"), loop("order", "order", "order"), loop("caps", "caps", "caps"),
            short(1, "ลืมเปลี่ยนภาษา?\nแค่กด *Tab* ก็แก้ได้", [shot("notepad", "th", "short"), shot("chat", "th", "short", place="chat")]),
            short(2, "พิมพ์ผิดภาษาไปยาวแล้ว?\nไม่ต้อง*ลบ*พิมพ์ใหม่", [shot("search", "th", "short", place="search"), shot("hotkey", "th", "short")]),
            short(3, "เ สองตัว · Caps Lock ค้าง\nก็แก้ได้", [shot("auto", "th", "short"), shot("order", "th", "short"), shot("caps", "th", "short")])]
    folder = PREVIEW / "edl"
    folder.mkdir(exist_ok=True)
    for e in edls:
        name = pathlib.Path(e["output"]).stem
        (folder / f"{name}.json").write_text(json.dumps(e, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
        total = E.timeline(e)[-1][1]
        cards = sum(E.clip_seconds(c) for c in e["clips"] if "card" in c)
        print(f"{name}: {total:.1f} s, cards {cards / total:.0%}")


if __name__ == "__main__":
    main()
