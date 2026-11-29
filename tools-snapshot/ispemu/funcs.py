# addr -> containing function (dynsym + optional .dbg symtab), for annotating logs
import subprocess, bisect, os
SYMDIR = '/home/patrickquinn/q25-build/isp-scratch/syms'
class Funcs:
    def __init__(self, E):
        ents = []
        for L in E.libs:
            for nm, val, sz, info, shndx in L.syms:
                if shndx and val and (info & 0xf) == 2: ents.append((L.base + val, sz, nm))
            dbg = os.path.join(SYMDIR, L.name + '.dbg')
            if os.path.exists(dbg):
                out = subprocess.run(['readelf', '-Ws', dbg], capture_output=True, text=True).stdout
                for l in out.splitlines():
                    t = l.split()
                    if len(t) >= 8 and t[3] == 'FUNC' and t[1] != '0000000000000000':
                        ents.append((L.base + int(t[1], 16), int(t[2], 0), t[7]))
        ents.sort(); self.addrs = [e[0] for e in ents]; self.ents = ents; self.cache = {}
    def __call__(self, a):
        i = bisect.bisect_right(self.addrs, a) - 1
        if i < 0: return hex(a)
        s, sz, nm = self.ents[i]
        if a >= s + max(sz, 1): return hex(a)
        if nm not in self.cache:
            self.cache[nm] = subprocess.run(['c++filt', nm], capture_output=True, text=True).stdout.strip()
        d = self.cache[nm]
        if '(' in d: d = d[:d.index('(')]
        return '%s+0x%x' % (d.split(' ')[-1], a - s)
