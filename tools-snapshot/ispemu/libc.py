import os
# Python implementations of the libc/libc++/Android imports the camera HAL needs.
import struct, time
from unicorn.arm64_const import *


def install(E):
    I = E.impl
    def a(n): return E.x(n)

    def malloc(E): return E.malloc(a(0))
    def calloc(E): return E.malloc(a(0) * a(1))
    def realloc(E):
        old, n = a(0), a(1); p = E.malloc(n)
        if old: E.uc.mem_write(p, bytes(E.uc.mem_read(old, n)))   # over-copy is harmless in the bump heap
        return p
    def memalign(E): return E.malloc(a(1), max(16, a(0)))
    def posix_memalign(E):
        p = E.malloc(a(2), max(16, a(1))); E.w64(a(0), p); return 0
    for n in ('malloc', '_Znwm', '_Znam', '_ZnwmRKSt9nothrow_t', '_ZnamRKSt9nothrow_t'): I[n] = malloc
    I['calloc'] = calloc; I['realloc'] = realloc; I['memalign'] = memalign; I['posix_memalign'] = posix_memalign
    for n in ('free', '_ZdlPv', '_ZdaPv', '_ZdlPvm', '_ZdaPvm'): I[n] = lambda E: 0

    def memset(E):
        if os.environ.get('DBGMEMSET'): print('  memset', hex(a(0)), hex(a(2)))
        if a(2): E.uc.mem_write(a(0), bytes([a(1) & 0xff]) * a(2))
        return a(0)
    def memcpy(E):
        if a(2): E.uc.mem_write(a(0), bytes(E.uc.mem_read(a(1), a(2))))
        return a(0)
    def memcmp(E):
        x, y = bytes(E.uc.mem_read(a(0), a(2))), bytes(E.uc.mem_read(a(1), a(2)))
        return 0 if x == y else (-1 if x < y else 1)
    I['memset'] = I['__memset_chk'] = memset
    I['memcpy'] = I['memmove'] = I['__memcpy_chk'] = I['__memmove_chk'] = memcpy
    I['memcmp'] = memcmp
    I['strlen'] = lambda E: len(E.cstr(a(0), 4096).encode())
    def strcmp(E):
        x, y = E.cstr(a(0)), E.cstr(a(1)); return 0 if x == y else (-1 if x < y else 1)
    def strncmp(E):
        x, y = E.cstr(a(0))[:a(2)], E.cstr(a(1))[:a(2)]; return 0 if x == y else (-1 if x < y else 1)
    I['strcmp'] = strcmp; I['strncmp'] = strncmp
    def strncpy(E):
        s = E.cstr(a(1)).encode()[:a(2) - 1] if a(2) else b''
        E.uc.mem_write(a(0), s + b'\0'); return a(0)
    I['strncpy'] = I['strcpy'] = I['strlcpy'] = I['__strncpy_chk'] = I['__strncpy_chk2'] = I['__strcpy_chk'] = I['__strlcpy_chk'] = strncpy
    def strcat(E):
        s = E.cstr(a(0)) + E.cstr(a(1)); E.uc.mem_write(a(0), s.encode() + b'\0'); return a(0)
    I['strcat'] = I['strncat'] = I['__strcat_chk'] = I['__strncat_chk'] = I['strlcat'] = strcat
    I['strstr'] = lambda E: 0
    I['strchr'] = I['strrchr'] = lambda E: 0
    def mk(fmt_reg, size_reg):
        def f(E):
            t = vformat(E, E.cstr(a(fmt_reg), 2048), fmt_reg + 1).encode()
            n = a(size_reg) if size_reg is not None else 1 << 20
            if n: E.uc.mem_write(a(0), t[:n - 1] + b'\0')
            return len(t)
        return f
    def mkv(fmt_reg, size_reg):
        def f(E):
            t = vformat_va(E, E.cstr(a(fmt_reg), 2048), a(fmt_reg + 1)).encode()
            n = a(size_reg) if size_reg is not None else 1 << 20
            if n: E.uc.mem_write(a(0), t[:n - 1] + b'\0')
            return len(t)
        return f
    I['snprintf'] = mk(2, 1); I['sprintf'] = mk(1, None)
    I['__snprintf_chk'] = mk(4, 1); I['__sprintf_chk'] = mk(3, None)
    I['vsnprintf'] = mkv(2, 1); I['vsprintf'] = mkv(1, None); I['__vsnprintf_chk'] = mkv(4, 1)
    I['atoi'] = I['atol'] = lambda E: 0
    I['strtol'] = I['strtoul'] = lambda E: 0
    for n in ('__android_log_print', '__android_log_buf_print', '__android_log_vprint', '__android_log_write',
              'mtkcam_testLog', '__android_log_is_loggable', 'aee_system_exception', 'aee_system_warning'):
        I[n] = lambda E: 0
    def property_get(E):
        d = E.cstr(a(2)) if a(2) else ''
        E.uc.mem_write(a(1), d.encode() + b'\0'); return len(d)
    I['property_get'] = property_get
    I['property_get_int32'] = lambda E: a(1)
    I['property_get_int64'] = lambda E: a(1)
    I['property_get_bool'] = lambda E: a(1)
    I['property_set'] = lambda E: 0
    I['__system_property_get'] = lambda E: (E.uc.mem_write(a(1), b'\0'), 0)[1]
    def guard_acq(E):
        g = a(0); return 0 if E.uc.mem_read(g, 1)[0] else 1
    def guard_rel(E):
        E.uc.mem_write(a(0), b'\1'); return 0
    I['__cxa_guard_acquire'] = guard_acq; I['__cxa_guard_release'] = guard_rel
    I['__cxa_guard_abort'] = lambda E: 0
    def call_once(E):   # std::__call_once(flag, arg, fn): tail-call fn(arg) the first time
        if E.r64(a(0)) == 2**64 - 1: return 0
        E.w64(a(0), 2**64 - 1); fn = a(2)
        E.uc.reg_write(UC_ARM64_REG_X0, a(1)); E.uc.reg_write(UC_ARM64_REG_PC, fn)
    I['_ZNSt3__111__call_onceERVmPvPFvS2_E'] = call_once
    I['__cxa_atexit'] = I['__cxa_finalize'] = I['atexit'] = lambda E: 0
    def chk_fail(E): raise RuntimeError('__stack_chk_fail')
    I['__stack_chk_fail'] = chk_fail
    def abort(E): raise RuntimeError('abort/terminate')
    for n in ('abort', '_ZSt9terminatev', '__cxa_pure_virtual', '__assert2', '__fortify_fatal', '__cxa_throw',
              '_ZNSt3__120__throw_length_errorEPKc', '_ZNSt3__120__throw_out_of_rangeEPKc'):
        I[n] = abort
    I['gettid'] = I['getpid'] = I['getuid'] = lambda E: 1234
    I['pthread_self'] = lambda E: 0x5555
    def clock_gettime(E):
        E.w64(a(1), 1000); E.w64(a(1) + 8, 0); return 0
    I['clock_gettime'] = clock_gettime
    def gettimeofday(E):
        E.w64(a(0), 1000); E.w64(a(0) + 8, 0); return 0
    I['gettimeofday'] = gettimeofday
    I['usleep'] = I['nanosleep'] = I['sleep'] = lambda E: 0
    I['__errno'] = lambda E: E.TLS + 0x100
    E.prefix_impl += [('pthread_', lambda E: 0), ('_ZNSt3__15mutex', lambda E: 0),
                      ('_ZNSt3__118condition_variable', lambda E: 0), ('_ZNSt3__118shared_timed_mutex', lambda E: 0),
                      ('_ZNSt3__115recursive_mutex', lambda E: 0), ('sem_', lambda E: 0),
                      ('_ZN7android6Thread', lambda E: 0), ('_ZN7android5Mutex', lambda E: 0),
                      ('_ZN7android9CallStack', lambda E: 0), ('_ZN7android7RefBase', lambda E: 0)]


def vformat(E, fmt, gp_index, sp=None):
    """Format a printf string, reading varargs from x<gp_index>.. then the stack."""
    from unicorn.arm64_const import UC_ARM64_REG_SP
    sp = E.uc.reg_read(UC_ARM64_REG_SP) if sp is None else sp
    state = {'g': gp_index, 's': 0}
    def nxt():
        if state['g'] < 8:
            v = E.x(state['g']); state['g'] += 1; return v
        v = E.r64(sp + state['s'] * 8); state['s'] += 1; return v
    return _fmt(E, fmt, nxt)


def vformat_va(E, fmt, va):
    """AAPCS64 va_list: {stack, gr_top, vr_top, gr_offs(int), vr_offs(int)}."""
    st = {'stack': E.r64(va), 'gr_top': E.r64(va + 8), 'gr_offs': struct.unpack('<i', E.uc.mem_read(va + 24, 4))[0]}
    def nxt():
        if st['gr_offs'] < 0:
            v = E.r64(st['gr_top'] + st['gr_offs']); st['gr_offs'] += 8; return v
        v = E.r64(st['stack']); st['stack'] += 8; return v
    return _fmt(E, fmt, nxt)


def _fmt(E, fmt, nxt):
    import re
    out = []
    for m in re.finditer(r'%([-+ #0]*)(\d*)(?:\.(\d+))?(hh|h|ll|l|z|j|t)?([diouxXpscf%])|[^%]+|%', fmt):
        if not m.group(5):
            out.append(m.group(0)); continue
        c = m.group(5)
        if c == '%': out.append('%'); continue
        if c == 'f': out.append('<f>'); continue
        v = nxt()
        if c == 's':
            out.append(E.cstr(v) if v else '(null)'); continue
        if c == 'p': out.append('%#x' % v); continue
        if m.group(4) not in ('l', 'll', 'z', 'j', 't'): v &= 0xffffffff
        if c in 'di':
            bits = 64 if m.group(4) in ('l', 'll', 'z', 'j', 't') else 32
            if v >> (bits - 1): v -= 1 << bits
            out.append(str(v))
        elif c == 'c': out.append(chr(v & 0xff))
        else:
            out.append(('%' + m.group(1) + m.group(2) + c) % v)
    return ''.join(out)


def install_logging(E, sink=print):
    def logp(E):
        try:
            sink('    LOG %s' % vformat(E, E.cstr(E.x(2), 1024), 3).rstrip())
        except Exception as e:
            sink('    LOG ? %s' % e)
        return 0
    E.impl['__android_log_print'] = logp
    E.impl['mtkcam_testLog'] = lambda E: 1


# libc++ std::string (long form only when we write it): {cap|1, size, data} or short {size<<1, chars}
def str_get(E, p):
    b0 = E.uc.mem_read(p, 1)[0]
    if b0 & 1:
        return bytes(E.uc.mem_read(E.r64(p + 16), E.r64(p + 8)))
    return bytes(E.uc.mem_read(p + 1, b0 >> 1))


def str_set(E, p, s):
    d = E.malloc(len(s) + 16)
    E.uc.mem_write(d, s + b'\0')
    E.w64(p, (len(s) + 16) | 1); E.w64(p + 8, len(s)); E.w64(p + 16, d)


def install_string(E):
    I = E.impl
    from unicorn.arm64_const import UC_ARM64_REG_X8
    def sret(E): return E.uc.reg_read(UC_ARM64_REG_X8)
    def to_string(fmt, signed=True, bits=32):
        def f(E):
            v = E.x(0) & ((1 << bits) - 1)
            if signed and v >> (bits - 1): v -= 1 << bits
            str_set(E, sret(E), (fmt % v).encode()); return sret(E)
        return f
    I['_ZNSt3__19to_stringEi'] = to_string('%d'); I['_ZNSt3__19to_stringEj'] = to_string('%d', False)
    I['_ZNSt3__19to_stringEl'] = to_string('%d', True, 64); I['_ZNSt3__19to_stringEm'] = to_string('%d', False, 64)
    def insert(E):   # insert(size_type pos, const char* s, size_type n)
        p, pos, s, n = E.x(0), E.x(1), E.x(2), E.x(3)
        cur = str_get(E, p); add = bytes(E.uc.mem_read(s, n)) if n else b''
        str_set(E, p, cur[:pos] + add + cur[pos:]); return p
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6insertEmPKcm'] = insert
    def append_n(E):
        p = E.x(0); str_set(E, p, str_get(E, p) + bytes(E.uc.mem_read(E.x(1), E.x(2))) if E.x(2) else str_get(E, p)); return p
    def append_c(E):
        p = E.x(0); str_set(E, p, str_get(E, p) + E.cstr(E.x(1), 4096).encode()); return p
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6appendEPKcm'] = append_n
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6appendEPKc'] = append_c
    def init_n(E):   # __init(const char*, size_type)
        p = E.x(0); str_set(E, p, bytes(E.uc.mem_read(E.x(1), E.x(2))) if E.x(2) else b''); return p
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6__initEPKcm'] = init_n
    def assign_c(E):
        p = E.x(0); str_set(E, p, E.cstr(E.x(1), 4096).encode()); return p
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6assignEPKc'] = assign_c
    def copy_ctor(E):
        p = E.x(0); str_set(E, p, str_get(E, E.x(1))); return p
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEEC1ERKS5_'] = copy_ctor
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEEC2ERKS5_'] = copy_ctor
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEED1Ev'] = lambda E: 0
    I['_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEED2Ev'] = lambda E: 0
