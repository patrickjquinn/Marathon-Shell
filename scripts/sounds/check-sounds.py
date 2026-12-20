#!/usr/bin/env python3
"""Checks the Marathon sound set by analysis, and builds an audition page.

    python3 scripts/sounds/check-sounds.py [--preview DIR]

Per sound: true peak <= -1 dBTP, loudness within 1 LU of its category's
target, duration for its category, silent ends on one-shots, a continuous
seam on loops, and no isolated broadband clicks. --preview writes
DIR/index.html with a player, spectrogram and waveform for each sound.
"""

import argparse
import html
import importlib.util
import json
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from mastering import SR, decode, loudness, true_peak  # noqa: E402

spec = importlib.util.spec_from_file_location("marathon_sounds", HERE / "marathon-sounds.py")
gen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gen)

DURATION = {"ringtones": (15, 30), "notifications": (0.3, 1.5), "alarms": (10, 60), "timers": (1, 6)}


def clicks(x, order=24, block=4096):
    """Single-sample spikes in the linear-prediction residual: discontinuities.

    Notes and noise make residual that lasts; a click is one sample that
    nothing before it predicts.
    """
    mono = x.mean(axis=1)
    resid = np.zeros_like(mono)
    for s in range(order, len(mono), block):
        seg = mono[max(0, s - 2048):s + block]
        r = np.correlate(seg, seg, "full")[len(seg) - 1:len(seg) + order] * np.r_[1.0001, np.ones(order)]
        if r[0] < 1e-12:
            continue
        toeplitz = r[np.abs(np.subtract.outer(np.arange(order), np.arange(order)))]
        a = np.linalg.solve(toeplitz, r[1:order + 1])
        e = min(s + block, len(mono))
        past = np.lib.stride_tricks.sliding_window_view(mono[s - order:e - 1], order)[:, ::-1]
        resid[s:e] = mono[s:e] - past @ a
    mag = np.abs(resid)
    w = int(0.01 * SR) | 1
    local = np.sqrt(np.convolve(mag ** 2, np.ones(w) / w, mode="same"))
    spikes = (mag > 10 * np.maximum(local, 1e-9)) & (mag > 10 ** (-50 / 20))
    return int(np.sum(np.diff(np.r_[0, spikes.astype(int)]) == 1))


def seam(x):
    """Clicks across a loop's seam: the end then the start, half a second each."""
    k = min(len(x) // 2, SR // 2)
    return clicks(np.concatenate([x[-k:], x[:k]]))


def loop_points(path):
    """LOOPSTART and LOOPEND, in samples: what repeats; the whole file without them."""
    probe = subprocess.run(
        ["ffprobe", "-v", "error", "-show_entries", "stream_tags", "-of", "json", str(path)],
        check=True, capture_output=True, text=True,
    ).stdout
    tags = {k.upper(): v for s in json.loads(probe)["streams"] for k, v in s.get("tags", {}).items()}
    end = tags.get("LOOPEND")
    return int(tags.get("LOOPSTART", 0)), None if end is None else int(end)


def check(path, category, name):
    x = decode(path)
    loop = category in gen.LOOPS
    r = {"seconds": len(x) / SR, "lufs": loudness(x), "peak": true_peak(x), "clicks": clicks(x), "problems": []}
    target = gen.LOUD if name == "reveille" else gen.TARGET[category]
    lo, hi = DURATION[category]
    if r["peak"] > -1.0:
        r["problems"].append(f"true peak {r['peak']:+.2f} dBTP")
    if abs(r["lufs"] - target) > 1.0:
        r["problems"].append(f"loudness {r['lufs']:.1f} LUFS, target {target}")
    if not lo <= r["seconds"] <= hi:
        r["problems"].append(f"{r['seconds']:.2f} s outside {lo}-{hi} s")
    if loop:
        start, end = loop_points(path)
        r["seam"] = seam(x[start:end])
        if category == "alarms" and not start:
            r["problems"].append("no LOOPSTART: each loop would start quiet again")
        if r["seam"]:
            r["problems"].append("click at the loop seam")
    else:
        edge = 20 * np.log10(np.abs(np.r_[x[:1], x[-1:]]).max() + 1e-12)
        if edge > -60:
            r["problems"].append(f"edge sample at {edge:.0f} dBFS")
    if r["clicks"]:
        r["problems"].append(f"{r['clicks']} possible clicks")
    return x, r


# ---- pictures ----------------------------------------------------------------

def png(path, rgb):
    h, w, _ = rgb.shape
    raw = b"".join(b"\x00" + rgb[y].tobytes() for y in range(h))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def palette(v):
    """0..1 to ink, teal, then paper."""
    stops = np.array([[4, 4, 4], [0, 60, 54], [0, 137, 123], [29, 233, 182], [245, 245, 245]], float)
    pos = np.clip(v, 0, 1) * (len(stops) - 1)
    i = np.minimum(pos.astype(int), len(stops) - 2)
    f = (pos - i)[..., None]
    return (stops[i] * (1 - f) + stops[i + 1] * f).astype(np.uint8)


def picture(x, path, width=960, wave_h=70, spec_h=220):
    mono = x.mean(axis=1)
    n_fft, hop = 2048, 256
    pad = np.pad(mono, (n_fft // 2, n_fft // 2))
    frames = np.lib.stride_tricks.sliding_window_view(pad, n_fft)[::hop] * np.hanning(n_fft)
    mag = 20 * np.log10(np.abs(np.fft.rfft(frames, axis=1)) + 1e-9)
    freqs = np.fft.rfftfreq(n_fft, 1 / SR)
    rows = np.geomspace(60, 20000, spec_h)[::-1]
    idx = np.searchsorted(freqs, rows).clip(0, len(freqs) - 1)
    cols = np.linspace(0, len(mag) - 1, width).astype(int)
    img = mag[cols][:, idx].T
    top = img.max()
    spec_rgb = palette((img - (top - 90)) / 90)
    wave = np.full((wave_h, width, 3), 4, np.uint8)
    edges = np.linspace(0, len(mono), width + 1).astype(int)
    for c in range(width):
        seg = x[edges[c]:max(edges[c] + 1, edges[c + 1])]
        lo, hi = seg.min(), seg.max()
        a = int((1 - (hi + 1) / 2) * (wave_h - 1))
        b = int((1 - (lo + 1) / 2) * (wave_h - 1))
        wave[a:b + 1, c] = (29, 233, 182)
    wave[wave_h // 2, :] = np.maximum(wave[wave_h // 2, :], 40)
    png(path, np.concatenate([wave, np.full((4, width, 3), 18, np.uint8), spec_rgb]))


PAGE = """<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Marathon sounds: audition</title>
<style>
body{{background:#040404;color:#f5f5f5;font:15px/1.45 system-ui,sans-serif;margin:0;padding:32px;max-width:1100px;margin:auto}}
h1{{font-weight:600;margin:0 0 4px}} h2{{margin:40px 0 12px;color:#1de9b6;font-weight:600}}
p.lede{{color:#9a9a9a;margin:0 0 8px}}
.card{{background:#121213;border-radius:14px;padding:16px 18px;margin:0 0 14px}}
.head{{display:flex;gap:12px;align-items:baseline;flex-wrap:wrap}}
.name{{font-size:18px;font-weight:600}} .meta{{color:#9a9a9a;font-size:13px}}
.default{{background:#1de9b6;color:#040404;border-radius:8px;padding:1px 8px;font-size:12px;font-weight:600}}
.feel{{margin:6px 0 10px}} audio{{width:100%;margin:4px 0 10px}} img{{width:100%;border-radius:8px;display:block}}
.bad{{color:#ff8a80}}
</style></head><body>
<h1>Marathon sounds</h1>
<p class="lede">{count} original sounds, synthesised by <code>scripts/sounds/marathon-sounds.py</code>. Loops (ringtones, alarms, timers)
are made to repeat without a seam; press loop on the player to hear the seam. Picture: waveform, then spectrogram (60 Hz to 20 kHz, log).</p>
{sections}
</body></html>
"""


def preview(results, out):
    out.mkdir(parents=True, exist_ok=True)
    defaults = {"ridgeline", "crest", "first-light"}
    sections = []
    for category in ("ringtones", "notifications", "alarms", "timers"):
        cards = []
        for name, cat, title, feel, _ in gen.SOUNDS:
            if cat != category:
                continue
            x, r, path = results[name]
            dest = out / "sounds" / cat
            dest.mkdir(parents=True, exist_ok=True)
            shutil.copy(path, dest / path.name)
            (out / "pictures").mkdir(exist_ok=True)
            picture(x, out / "pictures" / f"{name}.png")
            loop = " loop" if cat in gen.LOOPS else ""
            badge = '<span class="default">default</span>' if name in defaults else ""
            problems = "".join(f'<div class="bad">{html.escape(p)}</div>' for p in r["problems"])
            cards.append(
                f'<div class="card"><div class="head"><span class="name">{html.escape(title)}</span>{badge}'
                f'<span class="meta">{cat[:-1]} · {r["seconds"]:.1f} s · {r["lufs"]:.1f} LUFS · {r["peak"]:+.1f} dBTP'
                f'{" · loops" if loop else ""}</span></div>'
                f'<div class="feel">{html.escape(feel)}</div>{problems}'
                f'<audio controls preload="none"{loop} src="sounds/{cat}/{path.name}"></audio>'
                f'<img loading="lazy" alt="{html.escape(title)} waveform and spectrogram" src="pictures/{name}.png"></div>')
        sections.append(f"<h2>{category.capitalize()}</h2>\n" + "\n".join(cards))
    (out / "index.html").write_text(PAGE.format(count=len(results), sections="\n".join(sections)))


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dir", type=Path, default=gen.OUT)
    ap.add_argument("--preview", type=Path)
    args = ap.parse_args()
    results, failed = {}, 0
    for name, category, *_ in gen.SOUNDS:
        path = args.dir / category / f"{name}.ogg"
        x, r = check(path, category, name)
        results[name] = (x, r, path)
        extra = "  seamless" if r.get("seam") == 0 else ""
        status = "; ".join(r["problems"]) or "ok"
        failed += bool(r["problems"])
        print(f"{category:13} {name:12} {r['seconds']:6.2f} s {r['lufs']:6.1f} LUFS {r['peak']:+6.2f} dBTP{extra}  {status}")
    stray = sorted(p.relative_to(args.dir) for p in args.dir.rglob("*") if p.is_file() and p.suffix != ".ogg" and p.name != "README.md")
    stray += sorted(p.relative_to(args.dir) for p in args.dir.rglob("*.ogg") if p.stem not in results)
    for p in stray:
        print(f"unexpected file: {p}")
    if args.preview:
        preview(results, args.preview)
        print(f"preview: {args.preview / 'index.html'}")
    sys.exit(1 if failed or stray else 0)


if __name__ == "__main__":
    main()
