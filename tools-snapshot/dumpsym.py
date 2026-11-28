import sys, struct
# dumpsym.py lib vaddr size  -> hexdump as u32 words, using program headers to map vaddr->file offset
f, va, sz = sys.argv[1], int(sys.argv[2], 16), int(sys.argv[3])
d = open(f, 'rb').read()
phoff = struct.unpack_from('<Q', d, 0x20)[0]; phnum = struct.unpack_from('<H', d, 0x38)[0]
for i in range(phnum):
    p_type, p_flags, p_off, p_va, p_pa, p_fsz, p_msz, _ = struct.unpack_from('<IIQQQQQQ', d, phoff + i * 56)
    if p_type == 1 and p_va <= va < p_va + p_fsz:
        off = va - p_va + p_off; break
else:
    sys.exit('not in file (bss?)')
w = struct.unpack_from('<%dI' % (sz // 4), d, off)
n = int(sys.argv[4]) if len(sys.argv) > 4 else 4
for i in range(0, len(w), n):
    print(' '.join('%08x' % x for x in w[i:i + n]))
