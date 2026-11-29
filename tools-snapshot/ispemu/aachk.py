#!/usr/bin/env python3
# Run the stock PIPE_CHECK::AA_CHECK against a register image: the stock
# configPipe image (OUTS/STT as in scenario.py: phys writes, CQ page 0 on top)
# with overrides, so the stock driver's own checks say what AA/AAO lacks.
# usage: aachk.py VENDOR_LIB_DIR "off=val,..." [BARE=1: start from zeros]
import sys, os, runpy
here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
vd, over = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else ''
sys.argv = [os.path.join(here, 'scenario.py'), vd, '/dev/null']
os.environ['LOG'] = '1'
os.environ.setdefault('OUTS', 'imgo,yuvo'); os.environ.setdefault('STT', '0xc')
_out = sys.stdout; sys.stdout = open(os.devnull, 'w')
g = runpy.run_path(os.path.join(here, 'scenario.py'), run_name='__main__')
sys.stdout = _out
E, regimg, log = g['E'], g['regimg'], g['log']
from loader import override
drv = [L for L in E.libs if L.name.startswith('libimageio_plat_drv')][0]
E.uc.mem_write(E.r64(drv.base + 0x1c0000 + 3968), b'\x01')
vt = lambda c: E.gsym[c][0] + 16
cam = [o for o in regimg if E.r64(o) == vt('_ZTV11ISP_DRV_CAM')][0]

img = {}
if not os.environ.get('BARE'):
    page = {}
    for k, o, r, v, c in log:
        if k != 'w': continue
        if E.r64(o) == vt('_ZTV9IspDrvImp'): img[r] = v
        elif o == cam: page[r] = v
    img.update(page)
for kv in filter(None, over.split(',')):
    k, v = kv.split('=')
    img[int(k, 0)] = int(v, 0)
for m in ('readInnerReg', 'readReg'):
    n = '_ZN9IspDrvImp%d%sEji' % (len(m), m)
    override(E, E.gsym[n][0], lambda E: img.get(E.x(1) & 0xffffffff, 0))

from unicorn import UC_HOOK_CODE
for a in filter(None, os.environ.get('TRACE', '').split(',')):
    E.uc.hook_add(UC_HOOK_CODE, lambda uc, ad, sz, ud: print('  hit %x w8=%x w9=%x' % (ad - drv.base, E.x(8), E.x(9))),
                  None, drv.base + int(a, 16), drv.base + int(a, 16))
pc = E.malloc(0x100)
E.w64(pc + 8, cam)
print('AA_CHECK ->', E.call(E.gsym['_ZN10PIPE_CHECK8AA_CHECKEv'][0], pc))
