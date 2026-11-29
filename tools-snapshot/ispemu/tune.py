#!/usr/bin/env python3
# Dump the stock P1 tuning register images: ISP_MGR_<mod>::getInstance(dev),
# optional put<NVRAM>, then apply_P1(sub, caminfo, TuningMgr, 0) against a
# fake TuningMgr that records updateEngine and the written {addr, val} pairs.
# usage: tune.py VENDOR_LIB_DIR MOD[,MOD..] [SUBS=0,1,2] [DEV=1]
import sys, os
sys.path.insert(0, os.path.dirname(__file__))
from loader import Emu
import libc
from unicorn import UcError
from unicorn.arm64_const import *

VD = sys.argv[1]
E = Emu(); libc.install(E); libc.install_string(E)
if os.environ.get('LOG'): libc.install_logging(E)
E.impl['__android_log_assert'] = lambda E: print('  ASSERT from %#x: %s | %s' % (E.x(30) - 0x10000000, E.cstr(E.x(0)) if E.x(0) else '', E.cstr(E.x(2)) if E.x(2) else ''))
E.load(os.path.join(VD, 'libcam.isptuning.so'), 0x10000000)
E.relocate()
from loader import override
override(E, E.gsym['_ZN6NS3Av317mapSensorDevToIdxEi'][0], lambda E: {1: 0, 2: 1, 4: 2, 8: 3}.get(E.x(0) & 0xffffffff, 0))
L = E.libs[0]
if 25 in L.dyn:
    for j in range(L.dyn[27] // 8):
        f = E.r64(L.base + L.dyn[25] + j * 8)
        if f in (0, 2**64 - 1): continue
        try: E.call(f)
        except UcError as e: print('init_array fail', j, hex(f), e)

writes = []
def fake_obj(cls, nslots=40):
    vt = E.malloc(8 * nslots)
    for i in range(nslots):
        nm = '%s::v%d' % (cls, i * 8); E.w64(vt + 8 * i, E.stub_for(nm))
        def f(E, i=i):
            if i * 8 == 96:     # tuningMgrWriteRegs(pairs, n, subsample)
                p, n = E.x(1), E.x(2)
                for k in range(n): writes.append((E.r32(p + 8 * k), E.r32(p + 8 * k + 4)))
            elif i * 8 == 40:   # updateEngine(module, enable, subsample)
                writes.append(('engine', E.x(1) & 0xff, E.x(2) & 0xffffffff))
            else:
                writes.append(('v%d' % (i * 8), E.x(1), E.x(2)))
            return 1
        E.impl[nm] = f
    o = E.malloc(0x400); E.w64(o, vt); return o

tm = fake_obj('TuningMgr')
cam = E.malloc(0x4000)
dev = int(os.environ.get('DEV', '1'), 0)
subs = [int(x) for x in os.environ.get('SUBS', '0,1,2').split(',')]
for mod in sys.argv[2].split(','):
    gi = [n for n in E.gsym if n.startswith('_ZN11NSIspTuning') and ('ISP_MGR_%s11getInstanceEj' % mod) in n
          and n.endswith('%dISP_MGR_%s11getInstanceEj' % (len('ISP_MGR_' + mod), mod))]
    ap = [n for n in E.gsym if ('%dISP_MGR_%s8apply_P1' % (len('ISP_MGR_' + mod), mod)) in n]
    if not gi or not ap:
        print(mod, 'missing', gi, ap); continue
    obj = E.call(E.gsym[gi[0]][0], dev)
    # PUT_<MOD>=file[@offset]: raw NVRAM struct fed to put<ISP_NVRAM_<MOD>_T>(sub, nv) for every sub
    pf = os.environ.get('PUT_' + mod)
    pt = [n for n in E.gsym if ('%dISP_MGR_%s3putINS_' % (len('ISP_MGR_' + mod), mod)) in n]
    if pf and pt:
        fn, _, o = pf.partition('@'); blob = open(fn, 'rb').read()[int(o or '0', 0):]
        nv = E.malloc(len(blob) + 0x1000); E.uc.mem_write(nv, blob)
        for s in subs: E.call(E.gsym[pt[0]][0], obj, s, nv)
    for s in subs:
        del writes[:]
        try:
            r = E.call(E.gsym[ap[0]][0], obj, s, cam, tm, 0)
        except UcError as e:
            print(mod, s, 'FAULT', e, hex(E.uc.reg_read(UC_ARM64_REG_PC))); continue
        print('%s sub%d -> %d' % (mod, s, r))
        for w in writes:
            if isinstance(w[0], str): print('   ', w[0], hex(w[1]), hex(w[2]))
            else: print('    %05x = %08x' % w)
