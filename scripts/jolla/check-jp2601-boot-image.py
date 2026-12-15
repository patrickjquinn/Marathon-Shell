#!/usr/bin/env python3
"""Check a boot_b image for the Jolla Phone (2026) against what reads it.

    check-jp2601-boot-image.py IMAGE [U-BOOT.lz4]

- LK: an Android boot image, header v4 (4 KiB page), kernel from 4 KiB.
- jp2601-uboot-update: "ANDROID!", header_version 4 at byte 40,
  kernel_size at byte 8, the kernel an LZ4 legacy frame ending before the
  FIT at 4 MiB.
- U-Boot (devices/jolla/jp2601/u-boot, 0003 and 0008): boot_b exactly
  64 MiB; lk_load reads a FIT (an FDT) from 4 MiB, at most up to 63 MiB;
  lk_alive writes its marker at 63 MiB only over zeroes or an earlier
  marker.

Exits 1 with the reason when the image breaks one of these.
"""
import struct
import sys

SIZE = 64 << 20
PAGE = 4096
FIT = 4 << 20
ALIVE = 63 << 20
ALIVE_LEN = 4096
ALIVE_MAGIC = b"MARATHON-UBOOT-ALIVE\n"
V4_HEADER_SIZE = 1584
LZ4_LEGACY = bytes.fromhex("02214c18")
FDT_MAGIC = bytes.fromhex("d00dfeed")


def zero(b):
    return not b.strip(b"\0")


def check(img, lz4=None):
    if len(img) != SIZE:
        return f"{len(img)} bytes, not {SIZE} (boot_b's size)"
    if img[:8] != b"ANDROID!":
        return "no ANDROID! magic"
    kernel_size, ramdisk_size, _, header_size = struct.unpack_from("<4I", img, 8)
    (version,) = struct.unpack_from("<I", img, 40)
    (signature_size,) = struct.unpack_from("<I", img, 1580)
    if version != 4 or header_size != V4_HEADER_SIZE:
        return f"header version {version}, size {header_size}: want 4, {V4_HEADER_SIZE}"
    if ramdisk_size or signature_size:
        return f"ramdisk {ramdisk_size}, signature {signature_size} bytes: want none"
    if not zero(img[V4_HEADER_SIZE:PAGE]):
        return "the header page is not zero after the header"
    if not kernel_size or PAGE + kernel_size > FIT:
        return f"kernel of {kernel_size} bytes does not fit between 4 KiB and the FIT at 4 MiB"
    kernel = img[PAGE : PAGE + kernel_size]
    if kernel[:4] != LZ4_LEGACY:
        return "the kernel is not an LZ4 legacy frame"
    if lz4 is not None and kernel != lz4:
        return "the kernel is not the given U-Boot"
    if not zero(img[PAGE + kernel_size : FIT]):
        return "not zero between the kernel and 4 MiB"
    fit = img[FIT:ALIVE]
    if fit[:4] == FDT_MAGIC:
        (total,) = struct.unpack_from(">I", fit, 4)
        if total > len(fit) or not zero(fit[total:]):
            return f"the FIT at 4 MiB ({total} bytes) runs past 63 MiB or is followed by data"
    elif not zero(fit):
        return "data at 4 MiB that is not a FIT"
    marker = img[ALIVE : ALIVE + ALIVE_LEN]
    if not zero(marker) and not marker.startswith(ALIVE_MAGIC):
        return "63 MiB holds neither zeroes nor U-Boot's alive marker"
    if not zero(img[ALIVE + ALIVE_LEN :]):
        return "not zero after the alive marker"
    return None


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__.split("\n\n")[1])
    with open(sys.argv[1], "rb") as f:
        img = f.read()
    lz4 = None
    if len(sys.argv) == 3:
        with open(sys.argv[2], "rb") as f:
            lz4 = f.read()
    err = check(img, lz4)
    if err:
        print(f"{sys.argv[1]}: {err}", file=sys.stderr)
        sys.exit(1)
    print(f"{sys.argv[1]}: a boot_b image for the JP2601")


if __name__ == "__main__":
    main()
