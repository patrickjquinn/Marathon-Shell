#!/usr/bin/env python3
# image.py LOG [label-substring] : final register image per driver object from a scenario.py log
import sys, re
names = {}
for l in open('/home/patrickquinn/q25-build/isp-scratch/regnames.txt'):
    a, n = l.split()[:2]; names[int(a, 16)] = n
img = {}; order = []
for l in open(sys.argv[1]):
    m = re.match(r'([WP]) (.+?)\s+([0-9a-f]{5}) = ([0-9a-f]{8})  (.*)', l)
    if not m: continue
    lab = m.group(2).strip(); r = int(m.group(3), 16); v = int(m.group(4), 16)
    if lab not in img: img[lab] = {}; order.append(lab)
    img[lab][r] = (v, m.group(5))
want = sys.argv[2] if len(sys.argv) > 2 else ''
for lab in order:
    if want not in lab: continue
    print('==', lab, len(img[lab]))
    for r in sorted(img[lab]):
        v, c = img[lab][r]
        print('  %05x %-40s %08x  %s' % (r, names.get(r & 0x7fff, ''), v, c))
