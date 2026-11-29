#!/usr/bin/env python3
# Emulate the stock MT6858 P1 config path (libimageio_plat_*) and record
# every ISP register write. usage: run.py VENDOR_LIB_DIR
import sys, struct, os
sys.path.insert(0, os.path.dirname(__file__))
from loader import Emu
import libc
from unicorn import UcError
from unicorn.arm64_const import *

LIBS = ['libimageio_plat_pipe.so', 'libimageio_plat_drv.so', 'libcamdrv_isp.so', 'libcamdrv_twin.so',
        'libcamdrv_tuning_mgr.so']


def boot(vdir):
    E = Emu(); libc.install(E); libc.install_string(E)
    for i, n in enumerate(LIBS):
        E.load(os.path.join(vdir, n), 0x10000000 * (i + 1))
    E.relocate()
    for L in E.libs:
        if 25 in L.dyn:
            for j in range(L.dyn[27] // 8):
                f = E.r64(L.base + L.dyn[25] + j * 8)
                if f in (0, 2**64 - 1): continue
                try:
                    E.call(f)
                except UcError as e:
                    print('init_array fail', L.name, j, hex(f), e, hex(E.uc.reg_read(UC_ARM64_REG_PC)))
    return E


if __name__ == '__main__':
    E = boot(sys.argv[1])
    print('booted; stubs', E.nstub, 'missing so far', len(E.missing))
