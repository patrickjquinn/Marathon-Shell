#!/usr/bin/env python3
# rawview.py IN W H BPL ORDER SHIFT OUT.png: unpacked 16-bit Bayer to a quick
# half-resolution sRGB preview (grey-world white balance), plus channel stats.
# YUV mode: rawview.py IN W H BPL nv12|nv21|yuyv - OUT.png
import sys
import numpy as np
from PIL import Image

f, w, h, bpl, order = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
out = sys.argv[7]
d = np.fromfile(f, dtype=np.uint8)
if order in ('nv12', 'nv21'):
    y = d[:bpl * h].reshape(h, bpl)[:, :w].astype(np.float32)
    uv = d[bpl * h:bpl * h + bpl * h // 2].reshape(h // 2, bpl)[:, :w].astype(np.float32) - 128
    u, v = (uv[:, 0::2], uv[:, 1::2]) if order == 'nv12' else (uv[:, 1::2], uv[:, 0::2])
    u = u.repeat(2, 0).repeat(2, 1); v = v.repeat(2, 0).repeat(2, 1)
    rgb = np.stack([y + 1.402 * v, y - 0.344 * u - 0.714 * v, y + 1.772 * u], -1)
    print('Y mean %.1f min %d max %d' % (y.mean(), y.min(), y.max()))
    Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8)).save(out)
    sys.exit()
shift = int(sys.argv[6])
r = d[:bpl * h].view('<u2').reshape(h, bpl // 2)[:, :w].astype(np.float32) / (1 << shift)
pos = {'RGGB': ((0, 0), (0, 1), (1, 0), (1, 1)), 'BGGR': ((1, 1), (0, 1), (1, 0), (0, 0)),
       'GRBG': ((0, 1), (0, 0), (1, 1), (1, 0)), 'GBRG': ((1, 0), (0, 0), (1, 1), (0, 1))}[order]
R, G1, G2, B = [r[a::2, b::2] for a, b in pos]
for n, c in zip('R G1 G2 B'.split(), (R, G1, G2, B)):
    print('%-2s mean %8.2f min %6d max %6d' % (n, c.mean(), c.min(), c.max()))
blk = min(R.min(), G1.min(), B.min())
G = (G1 + G2) / 2
rgb = np.stack([R, G, B], -1) - blk
rgb *= np.array([G.mean() / max(R.mean() - blk, 1e-3), 1, G.mean() / max(B.mean() - blk, 1e-3)])
rgb = np.clip(rgb / np.percentile(rgb, 99.5), 0, 1) ** (1 / 2.2)
Image.fromarray((rgb * 255).astype(np.uint8)).save(out)
