#!/usr/bin/env bash
# Build the Jolla Phone (2026) image (devices/jolla/jp2601/BRINGUP.md).
#
# Output, in $JP2601_IMAGE_OUT (default $MARATHON_BUILD_DIR/jp2601):
#   jp2601-duranium-<date>-<rev>.ext4, .ext4.zst  the root
#   jp2601-duranium-<date>-<rev>.userdata.img(.zst)  the whole userdata
#                                     partition: the root on its carrier
#                                     beside an ESP made from its /boot
#                                     (scripts/carrier/carrier-userdata-image.sh),
#                                     an Android sparse image for fastboot
#   boot-uboot-jp2601.img             U-Boot's boot image for boot_b, for
#                                     a first install
#                                     (scripts/jolla/build-jp2601-uboot.sh)
#   jp2601-duranium-<date>-<rev>.SHA256SUMS
#   jolla-jp2601_marathon_edge/jolla-jp2601_marathon_edge_<IMAGE_VERSION>.ext4,
#                                     the root again (a hard link) as the
#                                     update feed names it, for
#                                     scripts/ota/marathon-ota publish
#                                     --image-dir (docs/OTA.md); the
#                                     userdata image's carrier holds it, and
#                                     boots it, by this name
#
# U-Boot (scripts/jolla/build-jp2601-uboot.sh) goes in the root as
# /usr/lib/jp2601/u-boot-jp2601.lz4; jp2601-uboot-update puts it in boot_b
# once a boot of that root is blessed, so an update brings it too.
#
# Arguments go to scripts/build-image.sh: --bump gives the image a new
# IMAGE_VERSION, which an over-the-air update needs; --packages-only builds
# the packages and stops.
#
# Env:
#   JP2601_CONNSYS_FIRMWARE_DIR  a stock /vendor/firmware dump whose
#                        CONNSYS files replace the jp2601-connsys-firmware
#                        aport's own copies
#   MARATHON_BUILD_DIR   as for scripts/build-image.sh
#   JP2601_NO_USERDATA   skip the userdata (fresh install) image
#   PODMAN               for the userdata image where the host has
#                        e2fsprogs 1.47.3 (default podman)
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$SCRIPT_DIR")"
DEST="${JP2601_IMAGE_OUT:-${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}/jp2601}"

FW_APORT="$REPO/packaging/packages/jp2601-connsys-firmware"
if [ -n "${JP2601_CONNSYS_FIRMWARE_DIR:-}" ]; then
    # shellcheck disable=SC1091,SC2154 # _fw comes from the APKBUILD
    for f in $(set +u; . "$FW_APORT/APKBUILD"; echo "$_fw"); do
        install -m644 "$JP2601_CONNSYS_FIRMWARE_DIR/$f" "$FW_APORT/$f"
    done
fi

bash "$SCRIPT_DIR/build-image.sh" jolla-jp2601 "$@"
case " $* " in *" --packages-only "*) exit 0 ;; esac
bash "$SCRIPT_DIR/jolla/build-jp2601-uboot.sh" "$DEST/u-boot"

DURANIUM_DIR="${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}/duranium"
OUT_DIR="$DURANIUM_DIR/mkosi.output/jolla-jp2601_marathon_edge"
VERSION="$(cat "$DURANIUM_DIR/mkosi.version")"
IMAGE="$OUT_DIR/jolla-jp2601_marathon_edge_$VERSION"
set -- "$IMAGE".root-*.raw
NAME="jp2601-duranium-$(date +%Y%m%d)-$(git -C "$REPO" rev-parse --short HEAD)"
mkdir -p "$DEST"
mv "$1" "$DEST/$NAME.ext4"
# The disk image only wraps the same partition in a GPT.
rm -f "$IMAGE.raw"
UB=/usr/lib/jp2601/u-boot-jp2601.lz4
debugfs -w -f - "$DEST/$NAME.ext4" > /dev/null << EOF
mkdir /usr/lib/jp2601
write $DEST/u-boot/u-boot-jp2601.lz4 $UB
set_inode_field /usr/lib/jp2601 uid 0
set_inode_field /usr/lib/jp2601 gid 0
set_inode_field /usr/lib/jp2601 mode 040755
set_inode_field $UB uid 0
set_inode_field $UB gid 0
set_inode_field $UB mode 0100644
EOF
debugfs -R "cat $UB" "$DEST/$NAME.ext4" 2> /dev/null | cmp - "$DEST/u-boot/u-boot-jp2601.lz4"
e2fsck -fn "$DEST/$NAME.ext4"
zstd -T0 -10 -f "$DEST/$NAME.ext4" -o "$DEST/$NAME.ext4.zst"
cp "$DEST/u-boot/boot-uboot-jp2601.img" "$DEST/"
FEED=jolla-jp2601_marathon_edge/jolla-jp2601_marathon_edge_$VERSION.ext4
mkdir -p "$DEST/$(dirname "$FEED")"
ln -f "$DEST/$NAME.ext4" "$DEST/$FEED"
if [ -n "${JP2601_NO_USERDATA:-}" ]; then
    (cd "$DEST" && sha256sum "$NAME.ext4" "$NAME.ext4.zst" boot-uboot-jp2601.img > "$NAME.SHA256SUMS")
    echo "==> for the update feed: $DEST/$FEED (no userdata image: JP2601_NO_USERDATA)"
    cat "$DEST/$NAME.SHA256SUMS"
    exit 0
fi
# The carrier holds the root by its feed name, so sysupdate counts it as
# installed and does not offer the same version as an update.
bash "$SCRIPT_DIR/carrier/carrier-userdata-image.sh" "$DEST/$FEED" "$DEST/$NAME.userdata.img"
zstd -T0 -10 -f "$DEST/$NAME.userdata.img" -o "$DEST/$NAME.userdata.img.zst"
(cd "$DEST" && sha256sum "$NAME.ext4" "$NAME.ext4.zst" "$NAME.userdata.img" "$NAME.userdata.img.zst" \
    boot-uboot-jp2601.img > "$NAME.SHA256SUMS")
echo "==> $DEST/$NAME.userdata.img"
echo "==> for the update feed: $DEST/$FEED"
cat "$DEST/$NAME.SHA256SUMS"
