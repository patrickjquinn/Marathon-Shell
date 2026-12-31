#!/usr/bin/env bash
# Build the Zinwa P26 (Passport) image: the mainline-kernel root plus the
# carrier userdata. The phone's U-Boot BL33 (lk_a/lk_b) is spliced by the
# flash script from its own build (scripts/p26/build-p26-uboot.sh); the
# vendor radios' out-of-tree modules (connsys, modem owner, audio) come
# with their packages (see devices/zinwa/p26/device.toml).
#
# Output, in $P26_IMAGE_OUT (default $MARATHON_BUILD_DIR/p26):
#   p26-duranium-<date>-<rev>.ext4, .ext4.zst  the root (a phone takes it
#                                     with the carrier's root-install tool,
#                                     as for the Q25)
#   p26-duranium-<date>-<rev>.userdata.img(.zst)  the whole userdata
#                                     partition for a new install
#                                     (scripts/carrier/carrier-userdata-image.sh)
#   p26-duranium-<date>-<rev>.SHA256SUMS
#   zinwa-p26_marathon_edge/zinwa-p26_marathon_edge_<IMAGE_VERSION>.ext4, the
#   root again (a hard link) as the update feed names it.
#
# Arguments go to scripts/build-image.sh: --bump gives the image a new
# IMAGE_VERSION.
#
# Env:
#   MARATHON_BUILD_DIR        as for scripts/build-image.sh
#   P26_NO_USERDATA           skip the userdata (fresh install) image
#   P26_NO_SPACE_CHECK        skip the free-space check
#   PODMAN                    for the userdata image where the host has
#                             e2fsprogs 1.47.3 (default podman)
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(dirname "$SCRIPT_DIR")"

DEST="${P26_IMAGE_OUT:-${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}/p26}"

# Fail now, not an hour in: the space each part needs (GiB), summed by the
# filesystem it lands on.
check_space() {
    local -A want=() dirs=()
    local dir gib fs avail fail=
    while read -r dir gib; do
        mkdir -p "$dir"
        fs=$(df --output=target "$dir" | tail -1)
        want[$fs]=$((${want[$fs]:-0} + gib))
        dirs[$fs]="${dirs[$fs]:-} $dir"
    done
    for fs in "${!want[@]}"; do
        avail=$(df --output=avail -BG "$fs" | tail -1 | tr -dc 0-9)
        if [ "$avail" -lt "${want[$fs]}" ]; then
            echo "error: $fs has ${avail} GiB free; the build needs ${want[$fs]} GiB there:${dirs[$fs]}" >&2
            fail=1
        fi
    done
    [ -z "$fail" ]
}
[ -n "${P26_NO_SPACE_CHECK:-}" ] || check_space << SPACE
${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}/duranium/mkosi.output 5
${XDG_CACHE_HOME:-$HOME/.cache}/mkosi 8
$DEST $([ -n "${P26_NO_USERDATA:-}" ] && echo 5 || echo 11)
SPACE

bash "$SCRIPT_DIR/build-image.sh" zinwa-p26 "$@"

DURANIUM_DIR="${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}/duranium"
OUT_DIR="$DURANIUM_DIR/mkosi.output/zinwa-p26_marathon_edge"
VERSION="$(cat "$DURANIUM_DIR/mkosi.version")"
IMAGE="$OUT_DIR/zinwa-p26_marathon_edge_$VERSION"
set -- "$IMAGE".root-*.raw
ROOT="$1"
NAME="p26-duranium-$(date +%Y%m%d)-$(git -C "$REPO" rev-parse --short HEAD)"
mkdir -p "$DEST"
mv "$ROOT" "$DEST/$NAME.ext4"
# The disk image only wraps the same partition in a GPT.
rm -f "$IMAGE.raw"
e2fsck -fn "$DEST/$NAME.ext4"
zstd -T0 -10 -f "$DEST/$NAME.ext4" -o "$DEST/$NAME.ext4.zst"
FEED=zinwa-p26_marathon_edge/zinwa-p26_marathon_edge_$VERSION.ext4
mkdir -p "$DEST/$(dirname "$FEED")"
ln -f "$DEST/$NAME.ext4" "$DEST/$FEED"
if [ -n "${P26_NO_USERDATA:-}" ]; then
    (cd "$DEST" && sha256sum "$NAME.ext4" "$NAME.ext4.zst" > "$NAME.SHA256SUMS")
    echo "==> for the update feed: $DEST/$FEED (no userdata image: P26_NO_USERDATA)"
    cat "$DEST/$NAME.SHA256SUMS"
    exit 0
fi
# The carrier holds the root by its feed name, so sysupdate counts it as
# installed and does not offer the same version as an update.
bash "$SCRIPT_DIR/carrier/carrier-userdata-image.sh" "$DEST/$FEED" "$DEST/$NAME.userdata.img"
zstd -T0 -10 -f "$DEST/$NAME.userdata.img" -o "$DEST/$NAME.userdata.img.zst"
(cd "$DEST" && sha256sum "$NAME.ext4" "$NAME.ext4.zst" "$NAME.userdata.img" "$NAME.userdata.img.zst" \
    > "$NAME.SHA256SUMS")
echo "==> $DEST/$NAME.userdata.img"
echo "==> for the update feed: $DEST/$FEED"
cat "$DEST/$NAME.SHA256SUMS"
