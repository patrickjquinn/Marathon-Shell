#!/usr/bin/env python3
# aaoplanes.py AAO.bin RAW.raw W H BPL: AAO rows are planar (per row of 120
# windows: consecutive per-window planes, as the stock aaoSeparation reads
# them). Correlate every u8/u16/u32 plane starting on a 120-byte boundary with
# the R, G, B and luma means of the 32x24 windows at (128,72) of a RGGB frame.
import sys
import numpy as np
aao, rawf = sys.argv[1], sys.argv[2]
w, h, bpl = map(int, sys.argv[3:6])
NX, NY, STRIDE, OX, OY, WX, WY = 120, 90, 3840, 128, 72, 32, 24
raw = np.fromfile(rawf, dtype='<u2')[:bpl // 2 * h].reshape(h, bpl // 2)[:, :w].astype(np.float64)
R, G1, G2, B = raw[0::2, 0::2], raw[0::2, 1::2], raw[1::2, 0::2], raw[1::2, 1::2]
def grid(c):
    out = np.zeros((NY, NX))
    for j in range(NY):
        y = (OY + j * WY) // 2
        for i in range(NX):
            x = (OX + i * WX) // 2
            out[j, i] = c[y:y + WY // 2, x:x + WX // 2].mean()
    return out.ravel()
ref = {'R': grid(R), 'G': grid((G1 + G2) / 2), 'B': grid(B)}
ref['Y'] = (ref['R'] + 2 * ref['G'] + ref['B']) / 4
d = np.fromfile(aao, dtype=np.uint8)[:STRIDE * NY].reshape(NY, STRIDE)
print('nonzero bytes per 120-byte segment:', [int(np.count_nonzero(d[:, o:o + 120])) for o in range(0, STRIDE, 120)])
for size, dt in ((1, '<u1'), (2, '<u2'), (4, '<u4')):
    for o in range(0, STRIDE - NX * size + 1, 120):
        v = d[:, o:o + NX * size].copy().view(dt).astype(np.float64).ravel()
        if v.std() == 0:
            continue
        cs = {k: np.corrcoef(v, r)[0, 1] for k, r in ref.items()}
        best = max(cs, key=lambda k: abs(cs[k]))
        if abs(cs[best]) > 0.7:
            k = np.polyfit(ref[best], v, 1)
            print('off %4d u%-2d %s r=%.3f  v = %.3f*ref %+.1f  mean %.1f' % (o, size * 8, best, cs[best], k[0], k[1], v.mean()))
