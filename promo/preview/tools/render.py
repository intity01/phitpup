"""Renders one edit list to promo/preview/out/, from the raw takes only.

Usage: python promo/preview/tools/render.py promo/preview/edl/NAME.json [--gif]

Every clip is the raw take, cropped and scaled to the format's picture box,
at the clip's speed (1.0 unless labelled). Text is drawn by libass with the
project's own fonts (assets/fonts, OFL). Keys shown on screen come from the
take's log, never typed by hand. A thumbnail, when the list has one, is one
raw frame plus its caption.
"""

import pathlib
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import edl as E  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[3]
PREVIEW = ROOT / "promo" / "preview"
RAW = PREVIEW / "raw"
OUT = PREVIEW / "out"
WORK = PREVIEW / "work"

KEY_NAMES = {"Tab": "Tab", "Space": "Space", "Enter": "Enter", "Hotkey": "Shift + Backspace", "Caps": "Caps Lock"}
LABELS = {"th": {"speed": "เร่ง {x}×", "cut": "ตัดช่วงรอ"}, "en": {"speed": "{x}× speed", "cut": "pause cut"}}


def ass_colour(hex_rgb, alpha=0):
    r, g, b = hex_rgb[1:3], hex_rgb[3:5], hex_rgb[5:7]
    return f"&H{alpha:02X}{b}{g}{r}".upper()


def ass_time(t):
    """Half a frame early, rounded down to 1/100 s: a line that ends at a cut
    never shows on the next shot's first frame, one that starts there shows on
    it, whatever rounding ffmpeg gives the frame's own time."""
    cs = int(max(t - 0.5 / E.FPS, 0) * 100)
    return f"{cs // 360000}:{cs // 6000 % 60:02d}:{cs // 100 % 60:02d}.{cs % 100:02d}"


def ass_text(s):
    """*word* -> red pen colour; newlines -> \\N. Refuses { } and backslashes,
    which libass would read as drawing or position tags."""
    if any(c in s for c in "{}\\"):
        raise SystemExit(f"text may not hold {{ }} or \\: {s!r}")
    out, red = [], False
    for part in s.replace("\n", "\\N").split("*"):
        out.append(part)
        red = not red
        out.append("{\\c" + (ass_colour(E.ACCENT) if red else ass_colour(E.TEXT)) + "&}")
    return "".join(out[:-1])


# End card with the logo, as fractions of the canvas height: bottom of the logo,
# top of the text line, top of the store badge, badge width (of the canvas width).
END = {"store": {"logo": 0.37, "text": 0.40, "badge": 0.56, "badge_w": 0.24},
       "short": {"logo": 0.36, "text": 0.39, "badge": 0.50, "badge_w": 0.50},
       "square": {"logo": 0.37, "text": 0.40, "badge": 0.56, "badge_w": 0.40}}
BADGE = (644, 176)  # size of the badge PNGs


def styles(fmt):
    w, h = E.LAYOUTS[fmt]["canvas"]
    big = 58 if fmt != "short" else 64
    fg, box, accent = ass_colour(E.TEXT), ass_colour(E.SURFACE, 0x10), ass_colour(E.ACCENT)
    s = [
        # Name, Font, Size, Primary, Secondary, Outline, Back, Bold, Italic, Underline, Strike, ScaleX, ScaleY,
        # Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
        f"Style: Cap,IBM Plex Sans Thai Medium,{big},{fg},{fg},{box},{box},0,0,0,0,100,100,0,0,3,18,0,2,80,80,{40 if fmt != 'short' else 300},1",
        f"Style: CapTop,IBM Plex Sans Thai Medium,{big},{fg},{fg},{box},{box},0,0,0,0,100,100,0,0,3,18,0,8,80,80,40,1",
        f"Style: Title,Mali SemiBold,{big + 14},{fg},{fg},{box},{box},0,0,0,0,100,100,0,0,1,0,0,8,60,60,150,1",
        f"Style: Label,IBM Plex Sans Thai,34,{accent},{accent},{box},{box},0,0,0,0,100,100,0,0,3,10,0,7,36,36,30,1",
        f"Style: Key,IBM Plex Sans Thai Medium,40,{fg},{fg},{box},{box},0,0,0,0,100,100,0,0,3,12,0,9,40,40,{30 if fmt != 'short' else 330},1",
        f"Style: Card,Mali SemiBold,{big + 38},{fg},{fg},{box},{box},0,0,0,0,100,100,0,0,1,0,0,5,120,120,0,1",
    ]
    return (
        "[Script Info]\nScriptType: v4.00+\nWrapStyle: 0\nScaledBorderAndShadow: yes\n"
        f"PlayResX: {w}\nPlayResY: {h}\n\n[V4+ Styles]\n"
        "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, "
        "Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, "
        "MarginR, MarginV, Encoding\n" + "\n".join(s) + "\n\n[Events]\n"
        "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    )


def bounce(edl, start, end):
    """ASS tags that pop a line to 107% and back on the first beat of every bar
    (the music starts on a bar line at 0 s). Empty when the video has no music."""
    bar = edl.get("bar")
    if not bar:
        return ""
    tags, k = [], int(start / bar) + (start % bar > 1e-6)
    while k * bar < end - 0.2:
        t = round((k * bar - start) * 1000)
        tags.append(f"\\t({t},{t + 70},\\fscx107\\fscy107)\\t({t + 70},{t + 250},\\fscx100\\fscy100)")
        k += 1
    return "{" + "".join(tags) + "}" if tags else ""


def dialogue(start, end, style, text):
    return f"Dialogue: 0,{ass_time(start)},{ass_time(end)},{style},,0,0,0,,{text}\n"


def subtitles(edl, line):
    fmt, lang = edl["format"], edl.get("lang", "th")
    total = line[-1][1]
    ass = styles(fmt)
    if edl.get("title"):
        ass += dialogue(0, total, "Title", ass_text(edl["title"]))
    for start, end, clip in line:
        if "card" in clip:
            cw, ch = E.LAYOUTS[fmt]["canvas"]
            text = ass_text(clip["card"])
            if clip.get("logo"):
                p = END[fmt]
                text = "{\\an8\\pos(" + f"{cw // 2},{round(ch * p['text'])}" + ")}" + text
                if clip.get("sub"):
                    bh = round(cw * p["badge_w"] * BADGE[1] / BADGE[0]) if clip.get("badge") else 0
                    y = round(ch * p["badge"]) + bh + round(ch * 0.025)
                    size = round(ch / (26 if fmt == "short" else 20))
                    ass += dialogue(start, end, "Card", "{\\an8\\pos(" + f"{cw // 2},{y}" + ")\\fnIBM Plex Sans Thai Medium"
                                    "\\fs" + str(size) + "}" + ass_text(clip["sub"]))
            elif clip.get("sub"):
                size = round(ch / (24 if fmt == "short" else 18))
                text += "\\N{\\fnIBM Plex Sans Thai Medium\\fs" + str(size) + "}" + ass_text(clip["sub"])
            ass += dialogue(start, end, "Card", text)
            continue
        if clip.get("caption"):
            style = "CapTop" if clip.get("caption_at") == "top" else "Cap"
            ass += dialogue(start, end, style, bounce(edl, start, end) + ass_text(clip["caption"]))
        speed = clip.get("speed", 1.0)
        label = clip.get("label", "")
        if label in LABELS[lang]:
            label = LABELS[lang][label].format(x=f"{speed:g}")
        if label:
            ass += dialogue(start, end, "Label", label)
        if clip.get("keys"):
            off = E.offset(RAW, clip["take"])
            for e in E.events(RAW, clip["take"]):
                name = KEY_NAMES.get(e.get("key", "")) if e["ev"] == "key" else None
                vt = e["t"] + off if name else None
                if vt is not None and clip["from"] <= vt < clip["to"]:
                    t0 = start + (vt - clip["from"]) / speed
                    ass += dialogue(t0, min(t0 + 0.9, end), "Key", name)
    return ass


def video_filters(edl, line):
    fmt = edl["format"]
    cw, ch = E.LAYOUTS[fmt]["canvas"]
    bx, by, bw, bh = E.LAYOUTS[fmt]["box"]
    inputs, parts, labels = [], [], []
    for i, (start, end, clip) in enumerate(line):
        frames = round((end - start) * E.FPS)
        if "card" in clip and clip.get("logo"):
            n = inputs.count("-i")
            inputs += ["-loop", "1", "-i", str(ROOT / clip["logo"])]
            side = round(min(cw, ch) * 0.2)
            p = END[fmt]
            chain = (f"color=c={E.BG}:s={cw}x{ch}:r={E.FPS}[c{i}];[{n}:v]scale={side}:{side},format=rgba[l{i}];"
                     f"[c{i}][l{i}]overlay=(W-w)/2:{round(ch * p['logo'])}-h:shortest=1")
            if clip.get("badge"):
                inputs += ["-loop", "1", "-i", str(ROOT / clip["badge"])]
                bw = round(cw * p["badge_w"] / 2) * 2
                chain += (f"[d{i}];[{n + 1}:v]scale={bw}:-2:flags=lanczos,format=rgba[b{i}];"
                          f"[d{i}][b{i}]overlay=(W-w)/2:{round(ch * p['badge'])}:shortest=1")
            parts.append(chain + f",trim=end_frame={frames},setsar=1,format=yuv420p[v{i}]")
        elif "card" in clip:
            parts.append(f"color=c={E.BG}:s={cw}x{ch}:r={E.FPS},trim=end_frame={frames},setsar=1,format=yuv420p[v{i}]")
        else:
            n = inputs.count("-i")
            inputs += ["-ss", f"{clip['from']:.3f}", "-t", f"{clip['to'] - clip['from'] + 0.2:.3f}",
                       "-i", str(RAW / f"{clip['take']}.mkv")]
            x, y, w, h = clip["crop"]
            parts.append(
                f"[{n}:v]crop={w}:{h}:{x}:{y},scale={bw}:{bh}:flags=lanczos,"
                f"setpts=(PTS-STARTPTS)/{clip.get('speed', 1.0)},fps={E.FPS},trim=end_frame={frames},"
                f"pad={cw}:{ch}:{bx}:{by}:color={E.BG},setsar=1,format=yuv420p[v{i}]")
        labels.append(f"[v{i}]")
    parts.append("".join(labels) + f"concat=n={len(line)}:v=1:a=0[cat]")
    return inputs, parts


def run(cmd):
    r = subprocess.run(cmd, cwd=PREVIEW, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise SystemExit("ffmpeg failed:\n" + r.stderr[-2000:])


def render(path, gif=False):
    edl = E.load(path)
    line = E.timeline(edl)
    total = line[-1][1]
    WORK.mkdir(exist_ok=True)
    OUT.mkdir(exist_ok=True)
    name = pathlib.Path(edl["output"]).stem
    ass = WORK / f"{name}.ass"
    ass.write_text(subtitles(edl, line), encoding="utf-8")
    inputs, parts = video_filters(edl, line)
    parts.append("[cat]subtitles=work/" + ass.name + ":fontsdir=../../assets/fonts[v]")
    audio = edl.get("audio", "silent")
    n = inputs.count("-i")
    if audio == "silent":
        inputs += ["-f", "lavfi", "-t", f"{total:.3f}", "-i", "anullsrc=r=48000:cl=stereo"]
        amap = f"{n}:a"
    else:
        inputs += ["-i", str(PREVIEW / audio["music"])]
        fade = max(total - 1.5, 0)
        parts.append(f"[{n}:a]atrim={audio.get('from', 0):.4f}:{audio.get('from', 0) + total:.4f},asetpts=PTS-STARTPTS,volume={audio.get('gain_db', -8)}dB,"
                     f"afade=t=in:d=0.3,afade=t=out:st={fade:.3f}:d=1.5,aresample=48000[a]")
        amap = "[a]"
    out = OUT / edl["output"]
    run(["ffmpeg", "-v", "error", "-y", *inputs, "-filter_complex", ";".join(parts), "-map", "[v]", "-map", amap,
         "-c:v", "libx264", "-preset", "slow", "-crf", "18", "-pix_fmt", "yuv420p", "-r", str(E.FPS),
         "-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-ac", "2", "-t", f"{total:.3f}",
         "-movflags", "+faststart", str(out)])
    print(f"{out.name}: {total:.2f} s")
    if gif:
        g = out.with_suffix(".gif")
        run(["ffmpeg", "-v", "error", "-y", "-i", str(out), "-filter_complex",
             "fps=12,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle",
             str(g)])
        print(f"{g.name}: {g.stat().st_size / 1e6:.1f} MB")
    if edl.get("thumbnail"):
        thumb(edl)


def thumb(edl):
    t = edl["thumbnail"]
    fmt = edl["format"]
    cw, ch = E.LAYOUTS[fmt]["canvas"]
    bx, by, bw, bh = E.LAYOUTS[fmt]["box"]
    name = pathlib.Path(edl["output"]).stem
    ass = WORK / f"{name}-thumb.ass"
    ass.write_text(styles(fmt) + dialogue(0, 10, "Cap", ass_text(t["caption"])), encoding="utf-8")
    x, y, w, h = t["crop"]
    run(["ffmpeg", "-v", "error", "-y", "-ss", f"{t['at']:.3f}", "-i", str(RAW / f"{t['take']}.mkv"), "-frames:v", "1",
         "-vf", f"crop={w}:{h}:{x}:{y},scale={bw}:{bh}:flags=lanczos,pad={cw}:{ch}:{bx}:{by}:color={E.BG},"
         f"subtitles=work/{ass.name}:fontsdir=../../assets/fonts", str(OUT / f"{name}.png")])
    print(f"{name}.png")


if __name__ == "__main__":
    render(sys.argv[1], gif="--gif" in sys.argv)
