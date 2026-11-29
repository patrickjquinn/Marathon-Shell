#!/bin/sh
# stage.sh PKGDIR OUTDIR TREE [extra .ko ...]: a kt-install.sh bundle (linux.efi,
# dtb, modules.tgz with .tree-name TREE, sums) from linux-mt6858 apks. The
# tree's .build-id-stamp must equal the kernel's `uname -v`, or
# jp2601-modules-match keeps the old modules at boot.
set -eu
P=$1 O=$2 T=$3
shift 3
K=7.4.0-rc4-mt6858
X=$O.x
rm -rf "$X" "$O"
mkdir -p "$X" "$O"
for a in "$P"/linux-mt6858-[0-9]*.apk "$P"/mt6858-*-modules-*.apk; do
	tar -xzf "$a" -C "$X" --no-same-owner --exclude='.*' 2>/dev/null || true
done
M=$X/usr/lib/modules/$K
for k in "$@"; do
	install -Dm644 "$k" "$M/extra/mt6858-isp/$(basename "$k")"
done
echo "$T" > "$M/.tree-name"
# The image also holds "# SMP ...", with no build number: skip it
strings "$X/boot/vmlinuz" | grep -m1 "^#[0-9][0-9]* SMP" > "$M/.build-id-stamp"
[ -s "$M/.build-id-stamp" ] || { echo "stage.sh: no uname -v in the image" >&2; exit 1; }
depmod -b "$X/usr" "$K"
cp "$X/boot/linux.efi" "$O/linux.efi"
cp "$X/boot/dtbs/mediatek/mt6858-jolla-jp2601.dtb" "$O/"
tar -C "$X/usr/lib/modules" -czf "$O/modules.tgz" "$K"
(cd "$O" && sha256sum linux.efi mt6858-jolla-jp2601.dtb modules.tgz > sums)
rm -rf "$X"
ls -la "$O"
