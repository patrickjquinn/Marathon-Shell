#!/usr/bin/env python3
# aaoview.py AAO.bin RAW W H BPL NX NY RECBYTES [ORDER]: compare an AAO buffer
# against per-window channel means computed from a raw frame (16-bit RGGB).
# Prints, for every byte/halfword/word field of the per-window record, its
# correlation with the R, G, B and luma window means, to find the layout.
# Optional 10th arg: window org and size ORGX,ORGY,W,H (default 128,72,32,24).
import sys
import numpy as np

aao, rawf = sys.argv[1], sys.argv[2]
w, h, bpl, nx, ny, rec = map(int, sys.argv[3:9])
order = sys.argv[9] if len(sys.argv) > 9 else 'RGGB'
raw = np.fromfile(rawf, dtype='<u2')[:bpl // 2 * h].reshape(h, bpl // 2)[:, :w].astype(np.float64)
pos = {'RGGB': ((0, 0), (0, 1), (1, 0), (1, 1))}[order]
R, G1, G2, B = [raw[a::2, b::2] for a, b in pos]
G = (G1 + G2) / 2
ox, oy, wx, wy = map(int, (sys.argv[10] if len(sys.argv) > 10 else '128,72,32,24').split(','))
def grid(c):   # c is a half-resolution Bayer plane; windows are in full-resolution pixels
    out = np.zeros((ny, nx))
    for j in range(ny):
        for i in range(nx):
            y, x = (oy + j * wy) // 2, (ox + i * wx) // 2
            out[j, i] = c[y:y + wy // 2, x:x + wx // 2].mean()
    return out.ravel()
ref = {'R': grid(R), 'G': grid(G), 'B': grid(B)}
ref['Y'] = (ref['R'] + 2 * ref['G'] + ref['B']) / 4
d = np.fromfile(aao, dtype=np.uint8)
stride = nx * rec
print('aao bytes %d, expect %d; nonzero %d' % (len(d), stride * ny, np.count_nonzero(d)))
recs = d[:stride * ny].reshape(ny, nx, rec).reshape(-1, rec)
for size, dt in ((1, '<u1'), (2, '<u2'), (4, '<u4')):
    for off in range(0, rec - size + 1, size):
        v = recs[:, off:off + size].copy().view(dt).ravel().astype(np.float64)
        if v.std() == 0:
            continue
        cs = {k: np.corrcoef(v, r)[0, 1] for k, r in ref.items()}
        best = max(cs, key=lambda k: abs(cs[k]))
        if abs(cs[best]) > 0.5:
            print('off %2d u%d: best %s r=%.3f  mean %.1f  (ref mean %.1f)' %
                  (off, size * 8, best, cs[best], v.mean(), ref[best].mean()))
