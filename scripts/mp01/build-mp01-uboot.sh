#!/usr/bin/env bash
# Build the U-Boot that the Minimal Phone MP01's stock LK boots from boot_b
# as an Android boot image (devices/minimal/mp01/FLASHING.md):
# JamiKettunen/u-boot-mt6789 at $COMMIT with the Q25's patches 0001-0007
# (devices/zinwa/q25/u-boot) and the MP01's (devices/minimal/mp01/u-boot),
# in Fedora 42 with its gcc 15.2.1 cross toolchain, as build-q25-uboot.sh.
#
#   build-mp01-uboot.sh OUT_DIR  ->  OUT_DIR/u-boot.bin
#                                    OUT_DIR/boot-uboot-mp01.img  (64 MiB, AVB footer)
#
# boot is an AVB chained partition, so the image carries a hash footer
# signed with a throwaway key made for each build; LK accepts that only
# when unlocked (orange state).
#
# Env: PODMAN (default podman)
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$(dirname "$SCRIPT_DIR")")"
OUT="$(realpath -m "${1:?usage: build-mp01-uboot.sh OUT_DIR}")"
PODMAN="${PODMAN:-podman}"

URL=https://github.com/JamiKettunen/u-boot-mt6789.git
COMMIT=11b7b36cf6c26774feb93ed5c28b385b9c98f5b9
IMAGE=registry.fedoraproject.org/fedora@sha256:83205934094144b56f645f86c42b84f81083f423b0bea9cb233f91c21bab0919
KOJI=https://kojipkgs.fedoraproject.org/packages
RPMS="
9474d02dd9006266ab7a124d69dc21d56221c1119fb28af2b9be8d6a135e550a cross-gcc/15.2.1/1.fc42/aarch64/gcc-aarch64-linux-gnu-15.2.1-1.fc42.aarch64.rpm
a5270a2635bf07bff2cd3d90742c3bd7b5ee8751feaecd0a8c6ea8bae732fc29 cross-gcc/15.2.1/1.fc42/noarch/cross-gcc-common-15.2.1-1.fc42.noarch.rpm
00626465dbfa03135d0eea6f13e1dce687b2fb0659abeb2142b23c1a0c017b91 cross-binutils/2.44/1.fc42/aarch64/binutils-aarch64-linux-gnu-2.44-1.fc42.aarch64.rpm
f610a2b8ce2072369ddeb8d9475f8b27ac294ec1a13b0ca8b4fb4a6587552503 cross-binutils/2.44/1.fc42/noarch/cross-binutils-common-2.44-1.fc42.noarch.rpm
"
# "... (Nov 23 2026 - 00:00:00 +0000) mt6789-mp01-chainload"
SOURCE_DATE_EPOCH=1795392000
BOOT_PART_SIZE=67108864
AVB_SALT=4d41524154484f4e2d55424f4f542d4d5030312d434841494e4c4f41442d3031

mkdir -p "$OUT/toolchain"
echo "$RPMS" | while read -r sha path; do
    [ -n "$path" ] || continue
    rpm="$OUT/toolchain/${path##*/}"
    [ -f "$rpm" ] || { curl -fsSL --retry 3 -o "$rpm.part" "$KOJI/$path" && mv "$rpm.part" "$rpm"; }
    echo "$sha  $rpm" | sha256sum -c --quiet
done

rm -f "$OUT/avb-key.pem"
openssl genrsa -out "$OUT/avb-key.pem" 2048 2> /dev/null

SRC="$OUT/src"
rm -rf "$SRC"
git init -q "$SRC"
git -C "$SRC" fetch -q --depth 1 "$URL" "$COMMIT"
git -C "$SRC" checkout -q FETCH_HEAD
# Applied, not committed: the version string is -g<commit>-dirty, as on the Q25.
for p in "$REPO"/devices/zinwa/q25/u-boot/000[1-7]-*.patch "$REPO"/devices/minimal/mp01/u-boot/*.patch; do
    git -C "$SRC" apply "$p"
done

# shellcheck disable=SC2016
"$PODMAN" run --rm --network=host --security-opt label=disable \
    -e SOURCE_DATE_EPOCH="$SOURCE_DATE_EPOCH" -e BOOT_PART_SIZE="$BOOT_PART_SIZE" \
    -e AVB_SALT="$AVB_SALT" -v "$OUT:/out" "$IMAGE" sh -euc '
dnf -y -q install /out/toolchain/*.rpm make bison flex bc python3 openssl-devel \
    gnutls-devel libuuid-devel perl diffutils findutils which xxd git-core gcc \
    android-tools openssl gzip >/dev/null
git config --global --add safe.directory /out/src
cd /out/src
make mrproper >/dev/null
make CROSS_COMPILE=aarch64-linux-gnu- mt6789_mp01_chainload_defconfig >/dev/null
# Host signing tools need the OpenSSL ENGINE API, which Fedora dropped;
# u-boot.bin does not use them.
./scripts/config --disable TOOLS_KWBIMAGE --disable TOOLS_LIBCRYPTO
make CROSS_COMPILE=aarch64-linux-gnu- olddefconfig >/dev/null
make CROSS_COMPILE=aarch64-linux-gnu- -j"$(nproc)" u-boot.bin >/out/u-boot-build.log 2>&1
cp u-boot.bin /out/
cd /out
rm -f u-boot.bin.gz boot-uboot-mp01.img
# No name or time, default level: the same header as the stock kernel.
gzip -n -c u-boot.bin > u-boot.bin.gz
mkbootimg --header_version 4 --kernel u-boot.bin.gz --os_version 12.0.0 \
    --os_patch_level 2099-12 --pagesize 4096 -o boot-uboot-mp01.img
avbtool add_hash_footer --image boot-uboot-mp01.img --partition_name boot \
    --partition_size "$BOOT_PART_SIZE" --algorithm SHA256_RSA2048 \
    --key avb-key.pem --salt "$AVB_SALT" --rollback_index 0
avbtool info_image --image boot-uboot-mp01.img
'
rm -f "$OUT/avb-key.pem"
[ "$(head -c 8 "$OUT/boot-uboot-mp01.img")" = 'ANDROID!' ]
echo "==> $OUT/u-boot.bin"
echo "==> $OUT/boot-uboot-mp01.img"
