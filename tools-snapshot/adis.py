# Annotated disassembly of one function: resolves adrp+add/ldr string refs and
# PLT calls, demangles. usage: adis.py lib funcname-substring [maxlines]
import sys, re, subprocess, struct
lib, want = sys.argv[1], sys.argv[2]
d = open(lib, 'rb').read()
phoff = struct.unpack_from('<Q', d, 0x20)[0]; phnum = struct.unpack_from('<H', d, 0x38)[0]
segs = []
for i in range(phnum):
    t, f, off, va, pa, fsz, msz, al = struct.unpack_from('<IIQQQQQQ', d, phoff + i * 56)
    if t == 1: segs.append((va, fsz, off))
def rd(va, n):
    for s, sz, off in segs:
        if s <= va < s + sz: return d[off + va - s: off + va - s + n]
    return b''
def cstr(va):
    b = rd(va, 600); e = b.find(b'\0')
    if e <= 0: return None
    try: t = b[:e].decode()
    except: return None
    return t.replace('\n','\\n') if all(32 <= ord(c) < 127 or c == '\n' for c in t) else None
dbg = sys.argv[4] if len(sys.argv) > 4 else None
cmd = f"(readelf -Ws --dyn-syms {lib}" + (f"; readelf -Ws {dbg}" if dbg else "") + ") | awk '$4==\"FUNC\" && $2!~/^0+$/ {print $2, $3, $8}' | sort -u | c++filt"
for line in subprocess.run(cmd, shell=True, capture_output=True, text=True).stdout.splitlines():
    a, sz, name = line.split(' ', 2)
    if want in name: break
else: sys.exit('no such function')
print('##', name, a, sz)
dis = subprocess.run(['objdump', '-d', '--no-show-raw-insn', f'--start-address=0x{a}', f'--stop-address={int(a,16)+int(sz,0)}', lib], capture_output=True, text=True).stdout
pg = {}
out = []
for l in dis.splitlines():
    t = l.split('\t')
    if len(t) < 3 or not t[0].strip().endswith(':'): continue
    addr, op, args = t[0].strip()[:-1], t[1].strip(), t[2]
    note = ''
    m = re.match(r'(x\d+), ([0-9a-f]+) <', args)
    if op == 'adrp' and m: pg[m.group(1)] = int(m.group(2), 16)
    m = re.match(r'(x\d+), (x\d+), #0x([0-9a-f]+)$', args)
    if op == 'add' and m and m.group(2) in pg:
        s = cstr(pg[m.group(2)] + int(m.group(3), 16))
        if s: note = '  ; "%s"' % s[:300]
    m = re.match(r'(x\d+), ([0-9a-f]+) <', args)
    if op == 'adr' and m:
        s = cstr(int(m.group(2), 16))
        if s: note = '  ; "%s"' % s[:300]
    args = re.sub(r'<[^>]*@@Base[^>]*>', '', args)
    out.append(f'{addr}: {op} {args}{note}')
n = int(sys.argv[3]) if len(sys.argv) > 3 else 100000
print('\n'.join(out[:n]))
