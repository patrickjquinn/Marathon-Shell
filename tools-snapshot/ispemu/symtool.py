# helpers: address -> symbol name for the loaded emulator image
import subprocess
def build_rev(E):
    rev = {}
    for L in E.libs:
        for nm, val, sz, info, shndx in L.syms:
            if shndx and val and (info & 0xf) == 2: rev.setdefault(L.base + val, nm)
    for a, n in E.stubs.items(): rev[a] = 'STUB:' + n
    return rev
def demangle(n):
    return subprocess.run(['c++filt', n], capture_output=True, text=True).stdout.strip()
def name(E, rev, a):
    if a in rev: return demangle(rev[a].replace('STUB:', '')) + ('  [stub]' if rev[a].startswith('STUB:') else '')
    for L in E.libs:
        if L.base <= a < L.base + L.size: return '%s+0x%x' % (L.name, a - L.base)
    return hex(a)
