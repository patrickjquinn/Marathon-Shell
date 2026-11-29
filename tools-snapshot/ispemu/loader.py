# Minimal Android aarch64 shared-library loader for Unicorn: maps PT_LOAD
# segments, applies APS2 packed RELA, RELR and JMPREL relocations, and binds
# undefined symbols to Python stubs.
import struct
from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_PROT_ALL, UC_HOOK_CODE
from unicorn.arm64_const import *

PAGE = 0x4000


def sleb(d, i):
    r = s = 0
    while True:
        b = d[i]; i += 1
        r |= (b & 0x7f) << s; s += 7
        if not b & 0x80:
            if b & 0x40: r -= 1 << s
            return r, i


class Lib:
    def __init__(self, path, base):
        self.path, self.base = path, base
        self.name = path.rsplit('/', 1)[-1]
        d = self.d = open(path, 'rb').read()
        phoff = struct.unpack_from('<Q', d, 0x20)[0]
        phnum = struct.unpack_from('<H', d, 0x38)[0]
        self.loads = []; dyn = None; top = 0
        for i in range(phnum):
            t, f, off, va, pa, fsz, msz, al = struct.unpack_from('<IIQQQQQQ', d, phoff + i * 56)
            if t == 1:
                self.loads.append((va, off, fsz, msz)); top = max(top, va + msz)
            if t == 2: dyn = (va, fsz)
        self.size = (top + PAGE - 1) & ~(PAGE - 1)
        self.dyn = {}
        for j in range(0, dyn[1], 16):
            tag, val = struct.unpack_from('<qQ', d, self.off(dyn[0] + j))
            if tag == 0: break
            self.dyn.setdefault(tag, val)
        # symbol count from section headers (.dynsym)
        shoff = struct.unpack_from('<Q', d, 0x28)[0]
        shnum = struct.unpack_from('<H', d, 0x3c)[0]
        nsym = 0
        for i in range(shnum):
            sh = struct.unpack_from('<IIQQQQIIQQ', d, shoff + i * 64)
            if sh[1] == 11: nsym = sh[5] // 24
        strtab = self.off(self.dyn[5]); symtab = self.off(self.dyn[6])
        self.syms = []   # (name, value, size, info, shndx)
        for i in range(nsym):
            nm, info, other, shndx, val, sz = struct.unpack_from('<IBBHQQ', d, symtab + i * 24)
            e = d.index(b'\0', strtab + nm)
            self.syms.append((d[strtab + nm:e].decode(), val, sz, info, shndx))

    def off(self, va):
        for v, o, fsz, msz in self.loads:
            if v <= va < v + fsz: return o + va - v
        raise KeyError(hex(va))

    def relocs(self):
        out = []
        d = self.d
        if 0x60000011 in self.dyn:
            i = self.off(self.dyn[0x60000011]); assert d[i:i + 4] == b'APS2'; i += 4
            n, i = sleb(d, i); off, i = sleb(d, i); addend = 0
            while n > 0:
                gs, i = sleb(d, i); gf, i = sleb(d, i)
                if gf & 2: god, i = sleb(d, i)
                if gf & 1: gi, i = sleb(d, i)
                if gf & 8 and gf & 4:
                    ad, i = sleb(d, i); addend += ad
                elif not gf & 8: addend = 0
                for _ in range(gs):
                    if gf & 2: off += god
                    else:
                        x, i = sleb(d, i); off += x
                    if gf & 1: info = gi
                    else: info, i = sleb(d, i)
                    if gf & 8 and not gf & 4:
                        ad, i = sleb(d, i); addend += ad
                    out.append((off, info & 0xffffffff, info >> 32, addend))
                n -= gs
        if 0x17 in self.dyn:
            i = self.off(self.dyn[0x17])
            for j in range(self.dyn[2] // 24):
                o, info, a = struct.unpack_from('<QQq', d, i + j * 24)
                out.append((o, info & 0xffffffff, info >> 32, a))
        relr = []
        if 0x6fffe000 in self.dyn:
            i = self.off(self.dyn[0x6fffe000]); base = 0
            for j in range(self.dyn[0x6fffe001] // 8):
                w = struct.unpack_from('<Q', d, i + j * 8)[0]
                if not w & 1:
                    relr.append(w); base = w + 8
                else:
                    for b in range(1, 64):
                        if (w >> b) & 1: relr.append(base + (b - 1) * 8)
                    base += 63 * 8
        return out, relr


class Emu:
    STUB = 0x70000000; HEAP = 0x80000000; HEAPSZ = 0x20000000
    STACK = 0x7f000000; STACKSZ = 0x200000; TLS = 0x7e000000; RET = 0x6ffff000

    def __init__(self):
        self.uc = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
        self.uc.ctl_set_cpu_model(UC_CPU_ARM64_MAX)   # LSE atomics
        self.libs = []; self.gsym = {}; self.stubs = {}; self.stubaddr = {}
        self.impl = {}; self.hp = self.HEAP; self.missing = set()
        uc = self.uc
        uc.mem_map(self.STUB, 0x400000); uc.mem_map(self.HEAP, self.HEAPSZ)
        uc.mem_map(self.STACK, self.STACKSZ); uc.mem_map(self.TLS, 0x10000)
        uc.mem_map(self.RET & ~0xfff, 0x1000)
        uc.mem_write(self.RET, struct.pack('<I', 0xd65f03c0))
        uc.reg_write(UC_ARM64_REG_TPIDR_EL0, self.TLS + 0x1000)
        uc.mem_write(self.TLS + 0x1000 + 40, struct.pack('<Q', 0x1234567887654321))
        # enable FP/SIMD
        uc.reg_write(UC_ARM64_REG_CPACR_EL1, 0x300000)
        uc.hook_add(UC_HOOK_CODE, self._stubhook, begin=self.STUB, end=self.STUB + 0x400000)
        self.nstub = 0

    # memory helpers
    def r64(self, a): return struct.unpack('<Q', self.uc.mem_read(a, 8))[0]
    def r32(self, a): return struct.unpack('<I', self.uc.mem_read(a, 4))[0]
    def w64(self, a, v): self.uc.mem_write(a, struct.pack('<Q', v & (2**64 - 1)))
    def w32(self, a, v): self.uc.mem_write(a, struct.pack('<I', v & 0xffffffff))
    def cstr(self, a, n=512):
        b = bytes(self.uc.mem_read(a, n)); return b[:b.find(b'\0')].decode(errors='replace')
    def x(self, n): return self.uc.reg_read(UC_ARM64_REG_X0 + n) if n < 29 else self.uc.reg_read([UC_ARM64_REG_X29, UC_ARM64_REG_X30][n - 29])

    def malloc(self, n, align=16):
        self.hp = (self.hp + align - 1) & ~(align - 1)
        a = self.hp; self.hp += max(n, 1)
        assert self.hp < self.HEAP + self.HEAPSZ
        self.uc.mem_write(a, b'\0' * max(n, 1))
        return a

    def load(self, path, base):
        L = Lib(path, base); uc = self.uc
        uc.mem_map(base, L.size)
        for va, off, fsz, msz in L.loads:
            uc.mem_write(base + va, L.d[off:off + fsz])
        for nm, val, sz, info, shndx in L.syms:
            if shndx and val and nm:
                bind = info >> 4
                if nm not in self.gsym or (bind == 1 and self.gsym[nm][1] != 1):
                    self.gsym[nm] = (base + val, bind)
        self.libs.append(L)
        return L

    def stub_for(self, name):
        if name in self.stubaddr: return self.stubaddr[name]
        a = self.STUB + self.nstub * 16; self.nstub += 1
        self.uc.mem_write(a, struct.pack('<I', 0xd65f03c0))
        self.stubs[a] = name; self.stubaddr[name] = a
        return a

    def resolve(self, name, data=False):
        if name in self.gsym: return self.gsym[name][0]
        if data:   # undefined data object: give it zeroed memory
            a = self.malloc(0x400); self.gsym[name] = (a, 1); return a
        return self.stub_for(name)

    def relocate(self):
        for L in self.libs:
            rels, relr = L.relocs()
            for o in relr:
                a = L.base + o; self.w64(a, self.r64(a) + L.base)
            for off, typ, si, add in rels:
                a = L.base + off
                nm, val, sz, info, shndx = L.syms[si] if si else ('', 0, 0, 0, 0)
                if typ == 1027:
                    self.w64(a, L.base + add)
                elif typ in (257, 1025, 1026):
                    isdata = (info & 0xf) == 1
                    if shndx and val:
                        s = self.gsym.get(nm, (L.base + val, 0))[0]
                    else:
                        s = self.resolve(nm, isdata)
                    self.w64(a, s + (add if typ != 1026 else 0))
                else:
                    print('unhandled reloc', typ, L.name, hex(off), nm)

    def _stubhook(self, uc, addr, size, ud):
        name = self.stubs.get(addr)
        if name is None: return
        f = self.impl.get(name)
        if f is None:
            for pfx, g in self.prefix_impl:
                if name.startswith(pfx): f = g; break
        if f is None:
            if name not in self.missing:
                self.missing.add(name); print('  [stub] %s -> 0' % name)
            uc.reg_write(UC_ARM64_REG_X0, 0); return
        r = f(self)
        if r is not None: uc.reg_write(UC_ARM64_REG_X0, r & (2**64 - 1))

    prefix_impl = []

    def call(self, addr, *args, count=0):
        uc = self.uc
        for i, v in enumerate(args): uc.reg_write(UC_ARM64_REG_X0 + i, v & (2**64 - 1))
        sp = getattr(self, '_sp', self.STACK + self.STACKSZ - 0x1000)
        uc.reg_write(UC_ARM64_REG_SP, sp)
        uc.reg_write(UC_ARM64_REG_X30, self.RET)
        uc.emu_start(addr, self.RET, count=count)
        return uc.reg_read(UC_ARM64_REG_X0)


def override(E, addr, fn):
    """Replace the function at addr with a Python implementation."""
    def cb(uc, a, size, ud):
        r = fn(E)
        if r is not None: uc.reg_write(UC_ARM64_REG_X0, r & (2**64 - 1))
        uc.reg_write(UC_ARM64_REG_PC, uc.reg_read(UC_ARM64_REG_X30))
    E.uc.hook_add(UC_HOOK_CODE, cb, begin=addr, end=addr)
