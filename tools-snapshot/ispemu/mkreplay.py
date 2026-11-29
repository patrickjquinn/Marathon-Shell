#!/usr/bin/env python3
# mkreplay.py LOG [skip-regs...]: stock register image (physical writes, then CQ page 0 on top)
# as a dbg_regs string for vtest.sh. Leaves out what the driver owns or what needs CQ/FH.
import sys, re
SKIP = {0x14, 0x18, 0x60, 0x74, 0x100, 0x110, 0x1f04, 0x40bc, 0x4820, 0x4824, 0x40a0}
SKIP |= set(range(0x200, 0x230, 4)) | set(range(0xe00, 0xea0, 4)) | set(range(0x4890, 0x4900, 4))
for a in sys.argv[2:]: SKIP.add(int(a, 16))
phys, page = {}, {}
for l in open(sys.argv[1]):
    m = re.match(r'W (phys|cam\[m0 cq0 p0\])\s+([0-9a-f]{5}) = ([0-9a-f]{8})', l)
    if m: (phys if m.group(1) == 'phys' else page)[int(m.group(2), 16)] = int(m.group(3), 16)
img = dict(phys); img.update(page)
print(','.join('0x%04x=0x%08x' % (r, v) for r, v in sorted(img.items()) if r not in SKIP))
