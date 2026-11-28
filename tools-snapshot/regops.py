#!/usr/bin/env python3
# regops.py ADIS: summarise read-modify-write register ops in an adis listing
# (vendor ISP_DRV readReg/writeReg idiom: mov w1,#REG ... str wN,[x8,#REG]).
import re, sys
reg = None; ops = []
out = []
for line in open(sys.argv[1]):
    m = re.search(r'(?:mov w1, |add w1, w\d+, )#(0x[0-9a-f]+)$', line.split(';')[0].strip())
    if m:
        reg = int(m.group(1), 16); ops = []; continue
    if reg is None: continue
    m = re.search(r'(and|orr|bfi|bfxil|sub|ubfx|lsr|mov) (w9|w10|w8), (.*)', line)
    if m and 'str' not in line:
        ops.append(m.group(1) + ' ' + m.group(3).strip()); continue
    m = re.search(r'str w(\d+), \[x\d+, #(\d+)\]', line)
    if m and int(m.group(2)) == reg and ops:
        out.append('0x%04x: %s' % (reg, '; '.join(ops))); ops = []
    m = re.search(r'ldr w2, \[x\d+, #(\d+)\]', line)
    if m and int(m.group(1)) == reg:
        reg = None
seen = []
for o in out:
    if o not in seen: seen.append(o); print(o)
