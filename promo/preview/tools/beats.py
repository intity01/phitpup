"""Tempo and beat grid of a music file, with numpy only.

beats(path) -> {"bpm": float, "period": seconds, "first": seconds of the first beat
of the strongest bar phase}. Cached next to the work files, keyed by the file's size.

How: mono 11025 Hz, spectral flux as the onset strength, tempo from its
autocorrelation (70-200 BPM, folded into 90-180), beat phase from the grid that
collects the most onset strength, bar phase (every 4th beat) the same way.
"""

import json
import pathlib
import subprocess
import sys

import numpy as np

SR = 11025
HOP = 128
WORK = pathlib.Path(__file__).resolve().parents[1] / "work"


def onsets(path):
    pcm = subprocess.run(["ffmpeg", "-v", "error", "-i", str(path), "-ac", "1", "-ar", str(SR), "-f", "f32le", "-"],
                         capture_output=True, check=True).stdout
    x = np.frombuffer(pcm, np.float32)
    n = 1024
    frames = np.lib.stride_tricks.sliding_window_view(x, n)[::HOP] * np.hanning(n)
    mag = np.log1p(np.abs(np.fft.rfft(frames, axis=1)) * 10)
    flux = np.maximum(np.diff(mag, axis=0), 0).sum(axis=1)
    flux -= np.convolve(flux, np.ones(16) / 16, "same")
    return np.maximum(flux, 0)


def grid_strength(env, period, phase, count=None):
    """Onset strength summed on the grid phase, phase+period, ... (frame units)."""
    idx = np.arange(phase, len(env) - 1, period)[:count]
    lo = np.floor(idx).astype(int)
    w = idx - lo
    return float(((1 - w) * env[lo] + w * env[lo + 1]).sum())


def analyse(path):
    env = onsets(path)
    rate = SR / HOP
    ac = np.correlate(env, env, "full")[len(env) - 1:]
    lags = np.arange(len(ac))
    ok = (lags >= rate * 60 / 200) & (lags <= rate * 60 / 70)
    lag = lags[ok][np.argmax(ac[ok])]
    bpm = 60 * rate / lag
    while bpm < 90:
        bpm *= 2
    while bpm > 180:
        bpm /= 2
    # refine the period around the estimate, then the phase
    best = max(((grid_strength(env, p, ph), p, ph)
                for p in np.linspace(rate * 60 / bpm * 0.99, rate * 60 / bpm * 1.01, 41)
                for ph in np.arange(0, rate * 60 / bpm, 0.5)), key=lambda t: t[0])
    _, period, phase = best
    bar = max(range(4), key=lambda k: grid_strength(env, period * 4, phase + k * period))
    first = (phase + bar * period) / rate
    return {"bpm": round(60 * rate / period, 2), "period": period / rate, "first": first}


def beats(path):
    path = pathlib.Path(path)
    cache = WORK / f"{path.stem}.beats.json"
    size = path.stat().st_size
    if cache.exists():
        got = json.loads(cache.read_text(encoding="utf-8"))
        if got.get("size") == size:
            return got
    got = analyse(path) | {"size": size}
    WORK.mkdir(exist_ok=True)
    cache.write_text(json.dumps(got), encoding="utf-8")
    return got


if __name__ == "__main__":
    print(beats(sys.argv[1]))
