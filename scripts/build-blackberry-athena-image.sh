#!/usr/bin/env bash
# Build the BlackBerry KEY2 image (devices/blackberry/athena/README.md).
#
# Output, in $ATHENA_IMAGE_OUT (default $MARATHON_BUILD_DIR/athena):
#   athena-duranium-<date>-<rev>.ext4, .ext4.zst  the root
#   athena-duranium-<date>-<rev>.userdata.img(.zst)  the carrier disk: the
#                                     root on its carrier beside an ESP made
#                                     from its /boot
#                                     (scripts/carrier/carrier-userdata-image.sh),
#                                     an Android sparse image for userdata
#   athena-duranium-<date>-<rev>.sdcard.img.zst  the same disk raw, for a
#                                     whole microSD card
#   athena-duranium-<date>-<rev>.SHA256SUMS
#
# U-Boot is sdm660-mainline's own release, not built here (README.md).
#
# Arguments go to scripts/build-image.sh. Env: MARATHON_BUILD_DIR as there;
# PODMAN, for the carrier disk where the host has e2fsprogs 1.47.3.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$SCRIPT_DIR")"
DEST="${ATHENA_IMAGE_OUT:-${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}/athena}"

bash "$SCRIPT_DIR/build-image.sh" blackberry-athena "$@"
case " $* " in *" --packages-only "*) exit 0 ;; esac

DURANIUM_DIR="${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}/duranium"
OUT_DIR="$DURANIUM_DIR/mkosi.output/blackberry-athena_marathon_edge"
VERSION="$(cat "$DURANIUM_DIR/mkosi.version")"
IMAGE="$OUT_DIR/blackberry-athena_marathon_edge_$VERSION"
set -- "$IMAGE".root-*.raw
NAME="athena-duranium-$(date +%Y%m%d)-$(git -C "$REPO" rev-parse --short HEAD)"
mkdir -p "$DEST"
mv "$1" "$DEST/$NAME.ext4"
# The disk image only wraps the same partition in a GPT.
rm -f "$IMAGE.raw"
e2fsck -fn "$DEST/$NAME.ext4"
zstd -T0 -10 -f "$DEST/$NAME.ext4" -o "$DEST/$NAME.ext4.zst"
# The carrier holds the root by its feed name, so sysupdate counts it as
# installed.
FEED=blackberry-athena_marathon_edge/blackberry-athena_marathon_edge_$VERSION.ext4
mkdir -p "$DEST/$(dirname "$FEED")"
ln -f "$DEST/$NAME.ext4" "$DEST/$FEED"
bash "$SCRIPT_DIR/carrier/carrier-userdata-image.sh" "$DEST/$FEED" "$DEST/$NAME.userdata.img"
zstd -T0 -10 -f "$DEST/$NAME.userdata.img" -o "$DEST/$NAME.userdata.img.zst"
simg2img "$DEST/$NAME.userdata.img" "$DEST/$NAME.sdcard.img"
zstd -T0 -10 -f --rm "$DEST/$NAME.sdcard.img" -o "$DEST/$NAME.sdcard.img.zst"
(cd "$DEST" && sha256sum "$NAME.ext4" "$NAME.ext4.zst" "$NAME.userdata.img" "$NAME.userdata.img.zst" \
    "$NAME.sdcard.img.zst" > "$NAME.SHA256SUMS")
echo "==> $DEST/$NAME.userdata.img and .sdcard.img.zst"
cat "$DEST/$NAME.SHA256SUMS"
