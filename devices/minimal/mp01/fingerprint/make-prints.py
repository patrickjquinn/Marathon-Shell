#!/usr/bin/env python3
"""Synthetic strip-sensor touches from public fingerprint images, for the
offline matcher bench. Nothing here is collected from a person: the input
is a public research database (FVC2002 DB1/DB3 set B, SOCOFing, or
generated prints), named <finger>_<impression>.<ext>.

Each touch is a crop of one impression, turned, scaled and placed at
random, as a side key sees a thumb. Two outputs:

  raw    FT9392 frames: the sensor's 196 rows x 40 columns as it reads
         out, a real no-finger frame less the finger's signal, each with
         another real no-finger frame as its background
  image  ridge images (w x h, then a full skin mask), for the GF3956 size

Usage:
  make-prints.py raw   DB_DIR BACKGROUND_DIR OUT_PREFIX [options]
  make-prints.py image DB_DIR OUT_PREFIX --size 132x33 [options]

Writes OUT_PREFIX.bin and OUT_PREFIX.labels ("finger role" per record,
role e for enrolment, p for probe).
"""
import argparse
import glob
import os
import sys

import numpy as np
from PIL import Image

ROWS, COLS = 196, 40
FIRST_COL, IMAGE_H = 2, 36
FULL_SCALE = 4092


def box(a, r):
    """Mean over a (2r+1)^2 window, clipped at the edges."""
    h, w = a.shape
    s = np.zeros((h + 1, w + 1))
    s[1:, 1:] = a.cumsum(0).cumsum(1)
    y0 = np.clip(np.arange(h) - r, 0, h)
    y1 = np.clip(np.arange(h) + r + 1, 0, h)
    x0 = np.clip(np.arange(w) - r, 0, w)
    x1 = np.clip(np.arange(w) + r + 1, 0, w)
    tot = s[y1][:, x1] - s[y0][:, x1] - s[y1][:, x0] + s[y0][:, x0]
    return tot / ((y1 - y0)[:, None] * (x1 - x0)[None, :])


def sample(img, xs, ys):
    """Bilinear sample; outside the image reads as no finger (white)."""
    h, w = img.shape
    x0 = np.floor(xs).astype(int)
    y0 = np.floor(ys).astype(int)
    fx, fy = xs - x0, ys - y0
    out = np.zeros(xs.shape)
    for dy in (0, 1):
        for dx in (0, 1):
            xx, yy = x0 + dx, y0 + dy
            ok = (xx >= 0) & (xx < w) & (yy >= 0) & (yy < h)
            v = np.full(xs.shape, 255.0)
            v[ok] = img[yy[ok], xx[ok]]
            out += v * (fx if dx else 1 - fx) * (fy if dy else 1 - fy)
    return out


def fingers(db):
    out = {}
    for p in sorted(glob.glob(os.path.join(db, '*'))):
        stem = os.path.splitext(os.path.basename(p))[0]
        if '_' not in stem:
            continue
        f, imp = stem.rsplit('_', 1)
        out.setdefault(f, []).append(p)
    return out


def crop(img, fg, w, h, angle, spread, rng):
    """A w x h touch of the impression, its long side across, turned by
    angle degrees, scaled by a few percent, and placed about the middle of
    the finger, spread pixels either way; None when no place shows enough
    finger."""
    ih, iw = img.shape
    c, s = np.cos(np.radians(angle)), np.sin(np.radians(angle))
    scale = rng.uniform(0.95, 1.05)
    yy, xx = np.mgrid[0:h, 0:w].astype(float)
    dx, dy = (xx - w / 2) * scale, (yy - h / 2) * scale
    fy, fx = np.nonzero(fg)
    mx, my = (fx.mean(), fy.mean()) if len(fx) else (iw / 2, ih / 2)
    for _ in range(200):
        cx, cy = mx + rng.normal(0, spread), my + rng.normal(0, spread)
        xs, ys = cx + c * dx - s * dy, cy + s * dx + c * dy
        skin = sample(fg, xs, ys) > 0.5
        if skin.mean() >= 0.7:
            return sample(img, xs, ys), skin
    return None


def foreground(img):
    """Where the impression shows finger: ridge texture, not paper."""
    sd = np.sqrt(np.maximum(box(img * img, 6) - box(img, 6) ** 2, 0))
    return ((sd > 18) & (box(img, 6) < 215)).astype(float)


def frame(patch, skin, bg, rng, level, contrast):
    """A raw frame: the background less the finger's signal under skin.
    Skin lowers the level by about level, ridges by up to contrast more;
    the array's gain varies by about 10% between columns and rows."""
    ridge = 1 - patch / 255.0
    sig = skin * (level + contrast * ridge)
    col_gain = 1 + 0.1 * rng.standard_normal(IMAGE_H)
    row_gain = np.repeat(1 + 0.1 * rng.standard_normal(ROWS // 4 + 1), 4)[:ROWS]
    sig = sig * col_gain[:, None] * row_gain[None, :]
    raw = bg.astype(float).copy()
    # image (y, x) is sensor (column FIRST_COL + y, row x)
    raw[:, FIRST_COL:FIRST_COL + IMAGE_H] -= sig.T
    live = bg > 0
    return np.where(live, np.clip(np.rint(raw), 0, FULL_SCALE), bg).astype(np.uint16)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('mode', choices=('raw', 'image'))
    ap.add_argument('db')
    ap.add_argument('rest', nargs='+')
    ap.add_argument('--size', default='132x33')
    ap.add_argument('--enrol', type=int, default=4, help='impressions enrolled, the rest probe')
    ap.add_argument('--enrol-touches', type=int, default=6, help='touches per enrolled impression')
    ap.add_argument('--probe-touches', type=int, default=5, help='touches per probe impression')
    ap.add_argument('--fingers', type=int, default=0, help='first N fingers only')
    ap.add_argument('--level', type=float, default=400, help='skin signal, counts')
    ap.add_argument('--contrast', type=float, default=400, help='ridge signal, counts')
    ap.add_argument('--turn', type=float, default=15, help='touches turn up to this either way, degrees')
    ap.add_argument('--spread', type=float, default=30, help='touches land this far about the middle, pixels')
    ap.add_argument('--seed', type=int, default=1)
    a = ap.parse_args()
    rng = np.random.default_rng(a.seed)

    if a.mode == 'raw':
        bgdir, prefix = a.rest
        bgs = [np.fromfile(p, np.uint16).reshape(ROWS, COLS)
               for p in sorted(glob.glob(os.path.join(bgdir, '*.u16')))]
        if len(bgs) < 2:
            sys.exit('need two no-finger frames or more')
        w, h = ROWS, IMAGE_H
    else:
        (prefix,) = a.rest
        w, h = (int(v) for v in a.size.split('x'))

    fs = fingers(a.db)
    names = sorted(fs)[:a.fingers or None]
    out = open(prefix + '.bin', 'wb')
    labels = open(prefix + '.labels', 'w')
    for f in names:
        base = rng.uniform(0, 180)
        for k, path in enumerate(sorted(fs[f])):
            role = 'e' if k < a.enrol else 'p'
            img = np.asarray(Image.open(path).convert('L'), float)
            fg = foreground(img)
            for _ in range(a.enrol_touches if role == 'e' else a.probe_touches):
                c = crop(img, fg, w, h, base + rng.uniform(-a.turn, a.turn), a.spread, rng)
                if c is None:
                    continue
                patch, skin = c
                if a.mode == 'raw':
                    i, j = rng.choice(len(bgs), 2, replace=False)
                    out.write(frame(patch, skin, bgs[i], rng, a.level, a.contrast).tobytes())
                    out.write(bgs[j].tobytes())
                else:
                    p = patch - box(patch, 4)
                    sd = np.sqrt(np.maximum(box(p * p, 4), 1e-6))
                    im = np.clip(128 - 48 * p / sd, 0, 255).astype(np.uint8)
                    out.write(im.tobytes())
                    out.write((skin * 255).astype(np.uint8).tobytes())
                labels.write('%s %s\n' % (f, role))
    out.close()
    labels.close()


if __name__ == '__main__':
    main()
