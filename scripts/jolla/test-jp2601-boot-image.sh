#!/bin/sh
# The boot_b image that build-jp2601-uboot.sh makes, through what reads it
# on the phone: check-jp2601-boot-image.py, then, once U-Boot's alive marker
# is in place, jp2601-uboot-update with the same U-Boot (no change) and with
# another (the kernel replaced, the rest kept). Root: the updater keeps the
# old head in /var/lib/marathon.
#
#   test-jp2601-boot-image.sh BOOT_IMG U-BOOT.lz4
set -eu
here=$(cd "$(dirname "$0")" && pwd)
repo=$(dirname "$(dirname "$here")")
check="python3 $here/check-jp2601-boot-image.py"
update="sh $repo/packaging/packages/device-jolla-jp2601-marathon/jp2601-uboot-update"
img=${1:?usage: test-jp2601-boot-image.sh BOOT_IMG U-BOOT.lz4}
lz4=${2:?usage: test-jp2601-boot-image.sh BOOT_IMG U-BOOT.lz4}

$check "$img" "$lz4"
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
cp "$img" "$t/boot_b"

# As lk_alive leaves it at 63 MiB.
printf 'MARATHON-UBOOT-ALIVE\nmodel=test\n' | dd of="$t/boot_b" bs=4096 seek=16128 conv=notrunc status=none
$check "$t/boot_b" "$lz4"
cp "$t/boot_b" "$t/marked"

$update "$lz4" "$t/boot_b"
cmp "$t/boot_b" "$t/marked"

# An LZ4 legacy frame of one block, "test" as literals.
printf '\002\041\114\030\005\000\000\000\100test' > "$t/other.lz4"
$update "$t/other.lz4" "$t/boot_b"
$check "$t/boot_b" "$t/other.lz4"
cmp -i $((4 << 20)) "$t/boot_b" "$t/marked"
echo "jp2601-uboot-update takes the boot_b image"
