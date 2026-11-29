#!/usr/bin/env python3
# Run the stock 3A stat-config converters on a patterned input to map input
# fields to AA register fields: ISP_AWB_CONFIG::AWBConfig(in, out) and
# ISP_AE_CONFIG::AEConfig(param, info, out). Prints the HAL's own field logs
# and the {addr, val} pairs. usage: statcfg.py VENDOR_LIB_DIR awb|ae [FILL]
import sys, os, struct
sys.path.insert(0, os.path.dirname(__file__))
from loader import Emu
import libc
VD, which = sys.argv[1], sys.argv[2]
fill = sys.argv[3] if len(sys.argv) > 3 else 'pattern'
E = Emu(); libc.install(E); libc.install_string(E); libc.install_logging(E)
E.impl['mtkcam_testLog'] = lambda E: 1
lib = {'awb': 'libcam.hal3a.v3.awb.so', 'ae': 'libcam.hal3a.v3.ae.so'}[which]
M2I = lambda E: {1: 0, 2: 1, 4: 2, 8: 3}.get(E.x(0) & 0xffffffff, 0)
E.impl['_ZN6NS3Av317mapSensorDevToIdxEi'] = M2I
E.load(os.path.join(VD, lib), 0x10000000); E.relocate()
if '_ZN6NS3Av317mapSensorDevToIdxEi' in E.gsym:
    from loader import override
    override(E, E.gsym['_ZN6NS3Av317mapSensorDevToIdxEi'][0], M2I)
def inbuf(n):
    b = E.malloc(n)
    for i in range(n // 4):
        E.w32(b + 4 * i, (0x100 + i) if fill == 'pattern' else int(fill, 0))
    return b
out = E.malloc(0x4000)
if which == 'awb':
    me = E.call(E.gsym['_ZN14ISP_AWB_CONFIG11getInstanceEi'][0], 1)
    E.call(E.gsym['_ZN14ISP_AWB_CONFIG9AWBConfigEP14AWB_STAT_CFG_TP17AWBResultConfig_t'][0], me, inbuf(0x800), out)
else:
    me = E.call(E.gsym['_ZN13ISP_AE_CONFIG11getInstanceEi'][0], 1)
    E.call(E.gsym['_ZN13ISP_AE_CONFIG8AEConfigEP15AE_STAT_PARAM_TP16AE_CONFIG_INFO_TP16AEResultConfig_t'][0],
           me, inbuf(0x800), inbuf(0x800), out)
for i in range(0, 0x800, 8):
    a, v = E.r32(out + i), E.r32(out + i + 4)
    if a and a < 0x10000: print('pair +%03x: %05x = %08x' % (i, a, v))
