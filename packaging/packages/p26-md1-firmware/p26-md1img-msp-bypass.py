#!/usr/bin/env python3
"""Apply the P26 MD1 NVRAM security-check bypass to md1img.img.

Why: the CP's nvram_sec_check() decrypts the NV0S (LID 0xF008) record with a
chip-bound "MSP" key and asserts when the 16-byte complement pattern does not
come back (nvram_main.c:3133, para1=0x20 = NVRAM_ERRNO_MSP_CHECK_ERROR).  On
this phone the record written in Nov 2026 no longer decrypts with the key the
modem derives today (root cause still open), so two FAULT_ASSERTs in the
NVRAM read path fire as well (nvram_io.c:1852 / 1901 for LID 0xF006, NV01).
Bypassing the three checks lets the modem boot, after which it rewrites the
NVRAM records with the current key.

The image is MIPS16e; the ROM starts at file offset 0x200 (mkimg container
"md1rom").  q25-md1-owner only checks the mkimg footer, not a content hash.

Sites (file offsets = 0x200 + rom offset), each verified against the
neighbouring instruction text -- the script refuses to patch anything else:
  1. 0xb916e0  8e eb -> 00 6b            nvram_sec_check: xor v1,a0 -> li v1,0
  2. 0xb8ffae  04 f0 60 6a -> 00 6a 00 65  nvram_io.c:1852: li v0,0x2000 -> li v0,0; nop
  3. 0xb90108  04 f0 60 6a -> 00 6a 00 65  nvram_io.c:1901: same shape

Usage: p26-md1img-msp-bypass.py MD1IMG [--check]
  (also importable: apply(data) -> bytearray, already_patched(data) -> bool)
"""
import sys

PATCHES = [
    # (file offset, original bytes, patched bytes, what)
    (0xB916E0, bytes.fromhex("8eeb"), bytes.fromhex("006b"),
     "nvram_sec_check complement check (nvram_main.c:3133)"),
    (0xB8FFAE, bytes.fromhex("04f0606a"), bytes.fromhex("006a0065"),
     "nvram_io.c:1852 FAULT_ASSERT (LID 0xF006)"),
    (0xB90108, bytes.fromhex("04f0606a"), bytes.fromhex("006a0065"),
     "nvram_io.c:1901 FAULT_ASSERT (LID 0xF006)"),
]


def already_patched(data):
    return all(data[off:off + len(new)] == new for off, _old, new, _w in PATCHES)


def apply(data):
    out = bytearray(data)
    for off, old, new, what in PATCHES:
        cur = bytes(out[off:off + len(old)])
        if cur == new:
            print("  already patched: %s" % what)
            continue
        if cur != old:
            raise SystemExit("unexpected bytes at 0x%x: %s (want %s) for %s"
                             % (off, cur.hex(), old.hex(), what))
        out[off:off + len(new)] = new
        print("  patched: %s @0x%x" % (what, off))
    return out


def main():
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    path = sys.argv[1]
    data = open(path, "rb").read()
    if len(data) != 67108864:
        raise SystemExit("%s: expected the 64 MiB p26-md1/md1img.img, got %d bytes"
                         % (path, len(data)))
    if "--check" in sys.argv:
        print("patched" if already_patched(data) else "unpatched")
        return
    out = apply(data)
    open(path, "wb").write(bytes(out))
    print("  wrote %s" % path)


if __name__ == "__main__":
    main()
