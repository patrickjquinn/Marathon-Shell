#!/usr/bin/env python3
# nv12png.py IN.nv12 W H OUT.png [SCALE]: NV12 (BT.601 full range) to a downscaled PNG.
import sys
import numpy as np
from PIL import Image
f, w, h, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
s = int(sys.argv[5]) if len(sys.argv) > 5 else 4
d = np.fromfile(f, dtype=np.uint8)
y = d[:w * h].reshape(h, w).astype(np.float32)
uv = d[w * h:w * h * 3 // 2].reshape(h // 2, w // 2, 2).astype(np.float32) - 128
u = uv[:, :, 0].repeat(2, 0).repeat(2, 1); v = uv[:, :, 1].repeat(2, 0).repeat(2, 1)
rgb = np.stack([y + 1.402 * v, y - 0.344 * u - 0.714 * v, y + 1.772 * u], -1)
Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8)[::s, ::s]).save(out)
