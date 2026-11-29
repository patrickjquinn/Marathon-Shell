#!/usr/bin/env python3
# Drive CamIOPipe (stock libimageio_plat_pipe) through create/init/configPipe/
# start for one RAW10 TG_A sensor and log every ISP register write.
# usage: scenario.py VENDOR_LIB_DIR [out.txt]
import sys, os, struct
sys.path.insert(0, os.path.dirname(__file__))
from run import boot
from loader import override
from symtool import build_rev, name
from unicorn import UcError, UC_HOOK_MEM_WRITE, UC_HOOK_MEM_UNMAPPED, UC_HOOK_MEM_READ
from unicorn.arm64_const import *

VD = sys.argv[1] if len(sys.argv) > 1 else '/home/patrickquinn/q25-build/isp-scratch/vendor/mt6858'
E = boot(VD); rev = build_rev(E)
import libc
if os.environ.get('LOG'): libc.install_logging(E)
log = []            # (kind, obj, reg, val, caller)
regimg = {}         # obj -> {reg: val}
fds = {}; maps = []


def sym(n): return E.gsym[n][0]


from funcs import Funcs
FN = Funcs(E)
def caller(): return FN(E.x(30) - 4)


# --- kernel interface -------------------------------------------------------
def k_open(E):
    p = E.cstr(E.x(0)); fd = 10 + len(fds); fds[fd] = p
    print('  open(%s) = %d' % (p, fd)); return fd
IOC = ['RESET_BY_HWMODULE', 'READ_REG', 'WRITE_REG', 'WAIT_IRQ', 'CLEAR_IRQ', 'RT_BUF_CTRL', 'REF_CNT',
       'DEBUG_FLAG', 'DUMP_ISR_LOG', 'GET_CUR_SOF', 'GET_DMA_ERR', 'GET_INT_ERR', 'GET_DROP_FRAME', 'WAKELOCK_CTRL',
       'REGISTER_IRQ_USER_KEY', 'MARK_IRQ_REQUEST', 'GET_MARK2QUERY_TIME', 'FLUSH_IRQ_REQUEST', 'GET_START_TIME',
       'DFS_CTRL', 'DFS_UPDATE', 'GET_SUPPORTED_ISP_CLOCKS', 'GET_CUR_ISP_CLOCK', 'GET_GLOBAL_TIME', 'VF_LOG',
       'GET_VSYNC_CNT', 'RESET_VSYNC_CNT', 'ION_IMPORT', 'ION_FREE', 'CQ_SW_PATCH', 'ION_FREE_BY_HWMODULE',
       'LARB_MMU_CTL', 'DUMP_BUFFER', 'GET_DUMP_INFO', 'SET_MEM_INFO', 'SET_PM_QOS', 'SV_SET_PM_QOS',
       'SET_PM_QOS_INFO', 'SV_SET_PM_QOS_INFO', 'SV_DFS_UPDATE', 'SV_GET_CUR_ISP_CLOCK', 'SV_GET_SUPPORTED_ISP_CLOCKS',
       'SET_SEC_DAPC_REG', 'GET_CUR_HWP1DONE', 'NOTE_CQTHR0_BASE', 'ION_MAP_PA', 'ION_UNMAP_PA',
       'ION_UNMAP_PA_BY_MODULE', 'ION_GET_PA', 'SET_VIR_CQCNT', 'POWER_CTRL']
phys = {}   # (module, addr) -> val, registers written through ISP_WRITE_REGISTER
CLKS = [624, 546, 416, 312]
def k_ioctl(E):
    fd, cmd, arg = E.x(0), E.x(1) & 0xffffffff, E.x(2)
    nr = cmd & 0xff; n = IOC[nr] if nr < len(IOC) and (cmd >> 8) & 0xff == 0x6b else 'cmd%#x' % cmd
    if n == 'WRITE_REG':
        pd, cnt = E.r64(arg), E.r32(arg + 8)
        for i in range(cnt):
            m, ad, v = E.r32(pd + 12 * i), E.r32(pd + 12 * i + 4), E.r32(pd + 12 * i + 8)
            phys[(m, ad)] = v; log.append(('ioctl_w', m, ad, v, caller()))
        return 0
    if n == 'READ_REG':
        pd, cnt = E.r64(arg), E.r32(arg + 8)
        for i in range(cnt):
            m, ad = E.r32(pd + 12 * i), E.r32(pd + 12 * i + 4)
            E.w32(pd + 12 * i + 8, phys.get((m, ad), 0))
        return 0
    if n in ('GET_SUPPORTED_ISP_CLOCKS', 'SV_GET_SUPPORTED_ISP_CLOCKS'):
        E.uc.mem_write(arg, bytes([len(CLKS)]))
        for i, c in enumerate(CLKS): E.w32(arg + 4 + 4 * i, c)
        return 0
    if n in ('GET_CUR_ISP_CLOCK', 'SV_GET_CUR_ISP_CLOCK'):
        E.w32(arg, CLKS[0]); E.w32(arg + 4, CLKS[0]); return 0
    log.append(('ioctl', n, cmd, arg, caller()))
    if os.environ.get('LOG'): print('  ioctl %s arg=%#x from %s' % (n, arg, caller()))
    return 0
def k_mmap(E):
    ln, fd, off = E.x(1), E.x(4), E.x(5)
    a = E.malloc(ln, 0x1000); maps.append((a, ln, fds.get(fd), off))
    print('  mmap(len=0x%x fd=%s off=0x%x) = 0x%x' % (ln, fds.get(fd), off, a)); return a
E.impl.update(open=k_open, open64=k_open, __open_2=k_open, ioctl=k_ioctl, mmap=k_mmap, mmap64=k_mmap,
              close=lambda E: 0, munmap=lambda E: 0)


# --- register access: hook the ISP_DRV write/read entry points --------------
def hook_rw(mangled, kind):
    for nm, (a, b) in list(E.gsym.items()):
        if nm == mangled:
            if kind == 'w':
                def f(E, nm=nm):
                    o, r, v = E.x(0), E.x(1) & 0xffffffff, E.x(2) & 0xffffffff
                    regimg.setdefault(o, {})[r] = v; log.append(('w', o, r, v, caller())); return 1
            elif kind == 'r':
                def f(E, nm=nm):
                    o, r = E.x(0), E.x(1) & 0xffffffff
                    return regimg.get(o, {}).get(r, 0)
            elif kind == 'ws':
                def f(E, nm=nm):
                    o, p, n = E.x(0), E.x(1), E.x(2)
                    for i in range(n):
                        r, v = E.r32(p + i * 8), E.r32(p + i * 8 + 4)
                        regimg.setdefault(o, {})[r] = v; log.append(('w', o, r, v, caller()))
                    return 1
            elif kind == 'rs':
                def f(E, nm=nm):
                    o, p, n = E.x(0), E.x(1), E.x(2)
                    for i in range(n):
                        E.w32(p + i * 8 + 4, regimg.get(o, {}).get(E.r32(p + i * 8), 0))
                    return 1
            override(E, a, f)


for cls in ('11ISP_DRV_CAM', '9IspDrvImp', '11IspDrvCamsv'):
    hook_rw('_ZN%s8writeRegEjmi' % cls, 'w'); hook_rw('_ZN%s7readRegEji' % cls, 'r')
    hook_rw('_ZN%s9writeRegsEP21ISP_DRV_REG_IO_STRUCTji' % cls, 'ws')
    hook_rw('_ZN%s8readRegsEP21ISP_DRV_REG_IO_STRUCTji' % cls, 'rs')


fake_impl = {}   # (cls, slot) -> fn
fake_default = {}
def fake_obj(cls, nslots=80):
    vt = E.malloc(8 * nslots)
    for i in range(nslots):
        a = E.stub_for('%s::v%d' % (cls, i * 8)); E.w64(vt + 8 * i, a)
        def f(E, cls=cls, i=i):
            g = fake_impl.get((cls, i * 8))
            if g: return g(E)
            print('  [%s::v%d] x1=%x x2=%x x3=%x from %s' % (cls, i * 8, E.x(1), E.x(2), E.x(3), caller()))
            return fake_default.get(cls, 0)
        E.impl['%s::v%d' % (cls, i * 8)] = f
    o = E.malloc(0x400); E.w64(o, vt); return o


imem = fake_obj('IMemDrv')
E.impl['_ZN7IMemDrv14createInstanceEv'] = lambda E: imem
def imem_alloc(E):

    b = E.x(1); n = E.r32(b)
    a = E.malloc(max(n, 16), 0x1000); E.w64(b + 8, a); E.w64(b + 16, a)
    E.w32(b + 4, 0x100 + len(imem_bufs)); imem_bufs.append((a, n)); return 0
imem_bufs = []
fake_impl[('IMemDrv', 48)] = imem_alloc
fake_impl[('IMemDrv', 24)] = lambda E: 1
fake_impl[('IMemDrv', 120)] = lambda E: (E.w64(E.x(1) + 16, E.r64(E.x(1) + 8)), 0)[1]


def bad(uc, access, addr, size, value, ud):
    print('UNMAPPED access 0x%x at pc %s lr %s' % (addr, name(E, rev, uc.reg_read(UC_ARM64_REG_PC)),
                                                     name(E, rev, uc.reg_read(UC_ARM64_REG_X30))))
    return False
E.uc.hook_add(UC_HOOK_MEM_UNMAPPED, bad)


def run(label, addr, *args):
    print('== %s' % label)
    try:
        r = E.call(addr, *args)
    except UcError as e:
        print('  FAULT', e, 'pc', name(E, rev, E.uc.reg_read(UC_ARM64_REG_PC)), 'lr',
              name(E, rev, E.uc.reg_read(UC_ARM64_REG_X30)))
        raise
    print('  ->', hex(r)); return r


def vcall(obj, off, *args):
    return E.r64(E.r64(obj) + off), (obj,) + args


# --- objects ----------------------------------------------------------------
W, H = 4096, 2304
def portinfo(fmt, w, h, idx, out, pxid=0, pm=2, stride=0, pure=0, fps=300, pak=0):
    p = E.malloc(0x200)
    E.w32(p + 0, fmt); E.w32(p + 12, pxid); E.w32(p + 16, pm)
    E.w32(p + 44, w); E.w32(p + 48, h); E.w32(p + 56, stride); E.w32(p + 36, pure); E.w32(p + 40, pak)
    E.w32(p + 68, 0); E.w32(p + 72, 0); E.w32(p + 84, w); E.w32(p + 88, h)
    E.w32(p + 284, (out << 16) | (idx << 8) | (1 if out else 0))
    E.w32(p + 296, fps); E.w32(p + 300, 1000); E.w32(p + 304, 360000000)
    return p


def vec(ptrs):
    arr = E.malloc(8 * max(1, len(ptrs)))
    for i, q in enumerate(ptrs): E.w64(arr + 8 * i, q)
    v = E.malloc(24); E.w64(v, arr); E.w64(v + 8, arr + 8 * len(ptrs)); E.w64(v + 16, arr + 8 * len(ptrs))
    return v


if __name__ == '__main__':
    nm = E.malloc(32); E.uc.mem_write(nm, b'emu\0')
    einput = E.malloc(8); E.w32(einput, 0)       # TG_A
    tg = portinfo(0x2201, W, H, 0, 0)
    if os.environ.get('UNPAK'):
        imgo = portinfo(0x2213, W, H, 6, 1, stride=W * 2, pure=1, pak=0)
    else:
        imgo = portinfo(0x2201, W, H, 6, 1, stride=W * 10 // 8, pure=1, pak=1)
    outs = []
    for o in os.environ.get('OUTS', 'imgo').split(','):
        if o == 'imgo': outs.append(imgo)
        elif o == 'yuvo':   # NV12 full size; 0x3a = YUVO
            outs.append(portinfo(int(os.environ.get('YFMT', '0x11'), 0), W, H, 0x3a, 1, stride=W))
        elif o.startswith('crzo'):   # crzo:WxH, 0x3d = CRZO_R1 (scale down only)
            cw, ch = map(int, o.split(':')[1].split('x'))
            q = portinfo(0x10, cw, ch, 0x3d, 1, stride=cw)
            E.w32(q + 84, W); E.w32(q + 88, H); outs.append(q)
        elif o.startswith('rrzo'):
            cw, ch = map(int, o.split(':')[1].split('x'))
            q = portinfo(0x2201, cw, ch, 8, 1, stride=cw * 10 // 8, pak=1)
            E.w32(q + 84, W); E.w32(q + 88, H); outs.append(q)
    pipe = run('create', sym('_ZN9NSImageio7NSIspio9CamIOPipe6CreateEPKaR7E_INPUTPKNS0_8PortInfoENS0_10ICamIOPipe9E_CQ_MODEE'),
               nm, einput, tg, 0)
    f, a = vcall(pipe, 24); run('init', f, *a)
    infunc = E.malloc(16); E.w64(infunc, 1 | (1 << 26) | (100 << 32))
    outfunc = E.malloc(16)
    f, a = vcall(pipe, 128, vec([tg]), vec(outs), infunc, outfunc, 1, 1); run('configPipe', f, *a)
    stt = None
    if os.environ.get('STT'):   # statistics pipe: comma list of port indices (AAO etc.)
        sp = [portinfo(0x2201, W, H, int(x, 0), 1) for x in os.environ['STT'].split(',')]
        stt = run('stt create', sym('_ZN9NSImageio7NSIspio9STTIOPipe6CreateEPKaRK7E_INPUT'), nm, einput)
        f, a = vcall(stt, 24); run('stt init', f, *a)
        f, a = vcall(stt, 128, vec([]), vec(sp), infunc, outfunc, 1, 1); run('stt configPipe', f, *a)
    f, a = vcall(pipe, 40); run('start', f, *a)
    if stt:
        f, a = vcall(stt, 40); run('stt start', f, *a)

    # ---- dump
    def label(o):
        for L in E.libs:
            pass
        try:
            vt = name(E, rev, E.r64(o))
        except Exception:
            vt = '?'
        if E.r64(o) == E.gsym['_ZTV11ISP_DRV_CAM'][0] + 16:
            return 'cam[m%d cq%d p%d]' % (E.r32(o + 432), E.r32(o + 424), E.r32(o + 436))
        if E.r64(o) == E.gsym['_ZTV9IspDrvImp'][0] + 16: return 'phys'
        return vt + '@%x' % o
    out = open(sys.argv[2] if len(sys.argv) > 2 else '/dev/stdout', 'w')
    for k, o, r, v, c in log:
        if k == 'w': out.write('W %-18s %05x = %08x  %s\n' % (label(o), r, v, c))
        elif k == 'ioctl_w': out.write('P m%-17d %05x = %08x  %s\n' % (o, r, v, c))
        else: out.write('I %s %s\n' % (o, c))
