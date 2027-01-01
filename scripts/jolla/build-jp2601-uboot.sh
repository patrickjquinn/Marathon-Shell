#!/usr/bin/env bash
# Build the Jolla Phone (2026)'s U-Boot, the kernel LK starts from boot_b:
# MT6878-Mainline/u-boot at $COMMIT with devices/jolla/jp2601/u-boot, in
# Fedora 42 with its gcc 15.2.1 cross toolchain, at a fixed clock.
#
#   build-jp2601-uboot.sh OUT_DIR  ->  OUT_DIR/u-boot-jp2601.lz4
#                                     OUT_DIR/boot-uboot-jp2601.img
#
# u-boot-jp2601.lz4 is U-Boot in the LZ4 legacy frame (`lz4 -l`) the stock
# kernel in boot_a uses; jp2601-uboot-update puts it in boot_b's boot image.
# boot-uboot-jp2601.img is that boot image for a first install: a v4 boot
# image with the stock one's header fields, U-Boot as its kernel, zero to
# 64 MiB, so U-Boot's alive marker at 63 MiB has zeroes to go over and
# there is no rescue FIT at 4 MiB (check-jp2601-boot-image.py).
#
# Env: PODMAN (default podman)
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$(dirname "$SCRIPT_DIR")")"
OUT="$(realpath -m "${1:?usage: build-jp2601-uboot.sh OUT_DIR}")"
PODMAN="${PODMAN:-podman}"

URL=https://github.com/MT6878-Mainline/u-boot.git
COMMIT=6b957deb2a31e00afd1d26cd3e2ee72c2f73450e
IMAGE=registry.fedoraproject.org/fedora@sha256:83205934094144b56f645f86c42b84f81083f423b0bea9cb233f91c21bab0919
KOJI=https://kojipkgs.fedoraproject.org/packages
RPMS="
9474d02dd9006266ab7a124d69dc21d56221c1119fb28af2b9be8d6a135e550a cross-gcc/15.2.1/1.fc42/aarch64/gcc-aarch64-linux-gnu-15.2.1-1.fc42.aarch64.rpm
a5270a2635bf07bff2cd3d90742c3bd7b5ee8751feaecd0a8c6ea8bae732fc29 cross-gcc/15.2.1/1.fc42/noarch/cross-gcc-common-15.2.1-1.fc42.noarch.rpm
00626465dbfa03135d0eea6f13e1dce687b2fb0659abeb2142b23c1a0c017b91 cross-binutils/2.44/1.fc42/aarch64/binutils-aarch64-linux-gnu-2.44-1.fc42.aarch64.rpm
f610a2b8ce2072369ddeb8d9475f8b27ac294ec1a13b0ca8b4fb4a6587552503 cross-binutils/2.44/1.fc42/noarch/cross-binutils-common-2.44-1.fc42.noarch.rpm
"
SOURCE_DATE_EPOCH=1796688000

mkdir -p "$OUT/toolchain"
echo "$RPMS" | while read -r sha path; do
    [ -n "$path" ] || continue
    rpm="$OUT/toolchain/${path##*/}"
    [ -f "$rpm" ] || { curl -fsSL --retry 3 -o "$rpm.part" "$KOJI/$path" && mv "$rpm.part" "$rpm"; }
    echo "$sha  $rpm" | sha256sum -c --quiet
done

SRC="$OUT/src"
rm -rf "$SRC"
git init -q "$SRC"
git -C "$SRC" fetch -q --depth 1 "$URL" "$COMMIT"
git -C "$SRC" checkout -q FETCH_HEAD
for p in "$REPO"/devices/jolla/jp2601/u-boot/*.patch; do
    git -C "$SRC" apply "$p"
done

# The boot splash as Plymouth draws it on this 1032x2272 panel, cropped to
# what U-Boot centres: the mark, and the wordmark 390 below the mark's top.
cp "$REPO"/packaging/packages/marathon-plymouth-theme/marathon-{logo,wordmark}@2x.png "$OUT/"

# shellcheck disable=SC2016
"$PODMAN" run --rm --network=host --security-opt label=disable -e SOURCE_DATE_EPOCH="$SOURCE_DATE_EPOCH" \
    -v "$OUT:/out" "$IMAGE" sh -euc '
dnf -y -q install /out/toolchain/*.rpm make bison flex bc python3 openssl-devel \
    gnutls-devel libuuid-devel perl diffutils findutils which xxd git-core gcc lz4 dtc \
    android-tools ImageMagick >/dev/null
git config --global --add safe.directory /out/src
cd /out/src
magick -size 400x496 xc:black /out/marathon-logo@2x.png -composite \
    /out/marathon-wordmark@2x.png -geometry +71+390 -composite \
    -type TrueColor -depth 8 BMP3:drivers/video/u_boot_logo.bmp
make mrproper >/dev/null
make CROSS_COMPILE=aarch64-linux-gnu- mt6858_jp2601_chainload_defconfig >/dev/null
# Host signing tools need the OpenSSL ENGINE API, which Fedora dropped;
# u-boot.bin does not use them.
./scripts/config --disable TOOLS_KWBIMAGE --disable TOOLS_LIBCRYPTO
make CROSS_COMPILE=aarch64-linux-gnu- olddefconfig >/dev/null
make CROSS_COMPILE=aarch64-linux-gnu- -j"$(nproc)" u-boot.bin >/out/u-boot-build.log 2>&1 ||
    { rc=$?; grep -E "error|Error|\*\*\*" /out/u-boot-build.log >&2; tail -n 20 /out/u-boot-build.log >&2; echo "make exited $rc" >&2; exit 1; }
cp u-boot.bin /out/u-boot-jp2601.bin
lz4 -q -f -l -12 u-boot.bin /out/u-boot-jp2601.lz4
lz4 -q -d -c /out/u-boot-jp2601.lz4 | cmp - u-boot.bin
# Android 16, January 2026 patch level and no command line, as the stock
# boot_a; boot_b is 64 MiB.
rm -f /out/boot-uboot-jp2601.img
mkbootimg --header_version 4 --kernel /out/u-boot-jp2601.lz4 --os_version 16.0.0 \
    --os_patch_level 2026-01 -o /out/boot-uboot-jp2601.img
truncate -s 64M /out/boot-uboot-jp2601.img
'
grep -q jp2601 "$OUT/u-boot-jp2601.bin" ||
    { echo "error: $OUT/u-boot-jp2601.bin is not the Jolla's U-Boot" >&2; exit 1; }
python3 "$SCRIPT_DIR/check-jp2601-boot-image.py" "$OUT/boot-uboot-jp2601.img" "$OUT/u-boot-jp2601.lz4"
echo "==> $OUT/u-boot-jp2601.lz4"
echo "==> $OUT/boot-uboot-jp2601.img"
