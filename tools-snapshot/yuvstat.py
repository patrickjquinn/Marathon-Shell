#!/usr/bin/env python3
# yuvstat.py FILE W H [ROW]: mean Y, first and second chroma byte of each
# 512-pixel band on one row of an NV12/NV21 frame (colour bars are 512 wide).
import sys
f, w, h = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
row = int(sys.argv[4]) if len(sys.argv) > 4 else 1000
d = open(f, 'rb').read()
y = d[row * w:(row + 1) * w]
c = d[w * h + (row // 2) * w:w * h + (row // 2 + 1) * w]
out = []
for b in range(0, w, 512):
    ys = y[b:b + 512]; cs = c[b:b + 512]
    out.append('%3d/%3d/%3d' % (sum(ys) // len(ys), sum(cs[0::2]) // len(cs[0::2]), sum(cs[1::2]) // len(cs[1::2])))
print('Y/C0/C1 per band:', ' '.join(out), '| min/max Y', min(y), max(y))
