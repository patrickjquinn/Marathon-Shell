# Summarise read-modify-write ops on the register shadow in an annotated dump:
# for each "ldr wN, [x8, #OFF]" ... "str wN, [x8, #OFF]" pair print OFF and the ops between.
import sys, re
lines = open(sys.argv[1]).read().splitlines()
cur = None
for l in lines:
    m = re.search(r': (\w+) (.*)$', l)
    if not m: continue
    op, args = m.group(1), m.group(2)
    mm = re.match(r'(w\d+), \[x\d+, #(\d+)\]$', args)
    if op == 'ldr' and mm:
        cur = (mm.group(1), int(mm.group(2)), []); continue
    if cur and mm and op == 'str' and mm.group(1) == cur[0] and int(mm.group(2)) == cur[1]:
        if cur[2]: print('0x%04x  %s' % (cur[1], ' ; '.join(cur[2])))
        cur = None; continue
    if cur and op in ('and', 'orr', 'bfi', 'bfxil', 'eor', 'mov', 'movk', 'lsl', 'ubfx', 'bic') and args.startswith(cur[0]):
        cur[2].append(op + ' ' + args)
    elif cur and op in ('bl', 'blr', 'ret', 'b'):
        cur = None
