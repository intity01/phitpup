"""Shared by render.py and tasks/TC-PREVIEW-trace.py: the edit list, where
each format puts the picture, and how a take's log clock maps to its video.

An edit list (promo/preview/edl/NAME.json):

    {
      "output": "store-th.mp4",
      "format": "store" | "square" | "short",
      "lang": "th" | "en",
      "audio": "silent" | {"music": "music/FILE", "gain_db": -8, "from": 0.0 (seconds into the track)},
      "title": "top line, shorts only",
      "clips": [
        {"take": "notepad-th-1797420887", "from": 6.2, "to": 14.0,
         "crop": [x, y, w, h], "speed": 1.0, "label": "", "caption": "...",
         "keys": true, "caption_at": "bottom" | "top"},
        {"card": "plain text", "sub": "smaller line", "logo": "assets/icon/phitpup-256.png",
         "badge": "promo/preview/badge/th-dark.png", "seconds": 2.0}
      ],
      "thumbnail": {"take": "...", "at": 9.1, "crop": [x, y, w, h], "caption": "..."},
      "fixes": [{"take": "...", "word": "..."}]
    }

`from` and `to` are seconds in the raw video. `crop` is in raw pixels and
keeps the aspect of the format's picture box. Text in *stars* is drawn in
the red pen colour.
"""

import json
import pathlib
import subprocess

FPS = 30
BG = "#fbf7f0"
TEXT = "#221f1c"
ACCENT = "#d93a12"
SURFACE = "#fffdf8"

# canvas (w, h), picture box (x, y, w, h), and bands inside the box where text
# may be drawn over the picture (the trace does not compare them).
LAYOUTS = {
    "store": {"canvas": (1920, 1080), "box": (0, 0, 1920, 1080), "over": [(0, 0, 1920, 160), (0, 920, 1920, 160)]},
    "square": {"canvas": (1080, 1080), "box": (0, 0, 1080, 1080), "over": [(0, 0, 1080, 150), (0, 900, 1080, 180)]},
    "short": {"canvas": (1080, 1920), "box": (0, 420, 1080, 1080), "over": []},
}

# the trace compares pictures at a tenth of the size, in grey
GRID = 10


def load(path):
    edl = json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
    edl["_path"] = str(path)
    return edl


def clip_seconds(clip):
    if "card" in clip:
        return float(clip["seconds"])
    return (clip["to"] - clip["from"]) / clip.get("speed", 1.0)


def timeline(edl):
    """[(start, end, clip)] in output seconds, cut to whole frames."""
    out, t = [], 0
    for clip in edl["clips"]:
        frames = round(clip_seconds(clip) * FPS)
        out.append((t / FPS, (t + frames) / FPS, clip))
        t += frames
    return out


def events(raw, take):
    path = pathlib.Path(raw) / f"{take}.jsonl"
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def offset(raw, take):
    """Seconds to add to a log time to get the video time, found from the
    black flash at the start (its first dark frame against clap_start).
    Cached next to the take as NAME.offset.json."""
    raw = pathlib.Path(raw)
    cache = raw / f"{take}.offset.json"
    mkv = raw / f"{take}.mkv"
    if cache.exists():
        c = json.loads(cache.read_text(encoding="utf-8"))
        if c.get("size") == mkv.stat().st_size:
            return c["offset"]
    p = subprocess.run(
        ["ffprobe", "-v", "error", "-f", "lavfi", "-i", f"movie={mkv.name},scale=64:36,signalstats",
         "-show_entries", "frame=pts_time:frame_tags=lavfi.signalstats.YAVG", "-of", "csv=p=0"],
        capture_output=True, text=True, cwd=raw, check=True)
    rows = [r.split(",") for r in p.stdout.split() if r.count(",") == 1]
    dark = [float(a) for a, b in rows if float(b) < 150]
    clap = next(e["t"] for e in events(raw, take) if e["ev"] == "clap_start" and e.get("on") is True)
    if not dark:
        raise SystemExit(f"{take}: no flash in the video")
    off = dark[0] - clap
    cache.write_text(json.dumps({"offset": off, "size": mkv.stat().st_size}), encoding="utf-8")
    return off


def moments(raw, take):
    """Video-time spans that must play whole at 1.0x: from the last key
    before a bubble or stamp shows until it hides (the fix has landed)."""
    ev = events(raw, take)
    off = offset(raw, take)
    spans = []
    for i, e in enumerate(ev):
        if e["ev"] != "shown" or e.get("window") not in ("PhitPupBubble", "PhitPupStamp"):
            continue
        keys = [k["t"] for k in ev[:i] if k["ev"] == "key"]
        if not keys:
            continue  # the layout stamp before any typing
        hide = next((h["t"] for h in ev[i:] if h["ev"] == "hidden" and h.get("window") == e["window"]), e["t"] + 1.0)
        spans.append((keys[-1] + off, hide + off, e["window"]))
    return spans


def flashes(raw, take):
    """Video-time spans of the black flashes, which must not be shown."""
    ev = events(raw, take)
    off = offset(raw, take)
    out = []
    for name in ("clap_start", "clap_end"):
        on = [e["t"] for e in ev if e["ev"] == name and e.get("on") is True]
        offs = [e["t"] for e in ev if e["ev"] == name and e.get("on") is False]
        if on and offs:
            out.append((on[0] + off - 0.05, offs[0] + off + 0.1))
    return out
