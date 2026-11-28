# Recover (slot offset -> register address) from ISP_MGR_* constructors by
# tracking mov/movk immediates stored into the object (x0).
import sys, re, subprocess
lib, symfile = sys.argv[1], sys.argv[2]
syms = subprocess.run(f"(readelf -Ws --dyn-syms {lib}; readelf -Ws {symfile}) | awk '$4==\"FUNC\" && $2!~/^0+$/ {{print $2, $3, $8}}' | sort -u | c++filt",
                      shell=True, capture_output=True, text=True).stdout.splitlines()
pat = re.compile(sys.argv[3] if len(sys.argv) > 3 else r'NSIspTuning::(ISP_MGR_\w+)::\1\(unsigned int\)$')
for line in syms:
    a, sz, name = line.split(' ', 2)
    m = pat.search(name)
    if not m: continue
    dis = subprocess.run(['objdump', '-d', '--no-show-raw-insn', f'--start-address=0x{a}',
                          f'--stop-address={int(a,16)+int(sz)}', lib], capture_output=True, text=True).stdout
    reg = {}; slots = {}; base = {'x0': 0}
    for l in dis.splitlines():
        t = l.split('\t')
        if len(t) < 3: continue
        op, args = t[1].strip(), t[2].split('//')[0].strip()
        mm = re.match(r'([wx]\d+), #0x([0-9a-f]+)$', args)
        if op == 'mov' and mm: reg[mm.group(1)[1:]] = int(mm.group(2), 16); continue
        mm = re.match(r'([wx]\d+), #0x([0-9a-f]+), lsl #(\d+)$', args)
        if op == 'movk' and mm:
            r = mm.group(1)[1:]; sh = int(mm.group(3))
            reg[r] = (reg.get(r, 0) & ~(0xffff << sh)) | (int(mm.group(2), 16) << sh); continue
        mm = re.match(r'x(\d+), x(\d+), #0x([0-9a-f]+)$', args)
        if op == 'add' and mm and ('x' + mm.group(2)) in base:
            base['x' + mm.group(1)] = base['x' + mm.group(2)] + int(mm.group(3), 16); continue
        mm = re.match(r'w(\d+), \[(x\d+), #(\d+)\](!?)$', args)
        if op == 'str' and mm and mm.group(2) in base and mm.group(1) in reg:
            off = base[mm.group(2)] + int(mm.group(3))
            slots[off] = reg[mm.group(1)]
            if mm.group(4): base[mm.group(2)] = off
            continue
        mm = re.match(r'w(\d+), w(\d+), \[(x\d+), #(\d+)\]$', args)
        if op == 'stp' and mm and mm.group(3) in base:
            off = base[mm.group(3)] + int(mm.group(4))
            for k, r in ((0, mm.group(1)), (4, mm.group(2))):
                if r in reg: slots[off + k] = reg[r]
    addrs = sorted(v for o, v in slots.items() if v % 4 == 0 and 0x100 <= v < 0x10000 and v not in (0x100,))
    print(m.group(1), ' '.join('%x' % v for v in addrs))
