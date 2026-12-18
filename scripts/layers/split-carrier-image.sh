#!/usr/bin/env bash
# A carrier device's root, split into the system image and its device layer
# (docs/design/SYSTEM_DEVICE_SPLIT.md), and a userdata image that boots the
# pair. The build wrappers run this with MARATHON_LAYERS=1; it needs root to
# mount ROOT.
#
#   split-carrier-image.sh ROOT.ext4 devices/<vendor>/<codename>/device.toml VERSION DEST NAME
#
# Output in DEST/layers: marathon-system_marathon_edge/ and
# <id>-device_marathon_edge/, each holding <image id>_VERSION.erofs as
# marathon-ota publish takes it; NAME.userdata.img(.zst); and SHA256SUMS.
set -euo pipefail
ROOT=$1 MANIFEST=$2 VERSION=$3 DEST=$4 NAME=$5
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

python3 "$HERE/marathon-layer" split --root "$ROOT" --manifest "$MANIFEST" --version "$VERSION" \
    --out "$DEST/layers" --system
set -- "$DEST"/layers/marathon-system_*/*_"$VERSION".erofs "$DEST"/layers/*-device_*/*_"$VERSION".erofs
[ $# -eq 2 ] && [ -f "$1" ] && [ -f "$2" ] || { echo "error: the split left no system image and device layer" >&2; exit 1; }
OUT=$DEST/layers
bash "$HERE/../carrier/carrier-userdata-image.sh" "$1" "$2" "$OUT/$NAME.userdata.img"
zstd -T0 -10 -f "$OUT/$NAME.userdata.img" -o "$OUT/$NAME.userdata.img.zst"
(cd "$OUT" && sha256sum "${@#"$OUT"/}" "$NAME.userdata.img" "$NAME.userdata.img.zst" > SHA256SUMS)
cat "$OUT/SHA256SUMS"
