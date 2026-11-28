# From the annotated twin dump: pair each register-name string with the
# struct offset loaded just before the log call. Prints "offset name" per pipe.
import sys, re
cur_off = None; out = {}
for l in open(sys.argv[1]):
    m = re.search(r'ldr w7, \[x8, #(\d+)\]', l)
    if m: cur_off = int(m.group(1)); continue
    m = re.search(r'; "([A-Z0-9_]+_R\d+[ABC]_[A-Z0-9_]+)"', l)
    if m and cur_off is not None:
        out.setdefault(m.group(1), cur_off); cur_off = None
for n, o in sorted(out.items(), key=lambda x: (x[0].split('_')[1][-1], x[1])):
    print('0x%04x %s' % (o, n))
