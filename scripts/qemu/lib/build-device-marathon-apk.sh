#!/usr/bin/env bash
# Build the device-<NAME>-marathon overlay apk.
#
# Reads $MARATHON_TARGET_DEVICE from the env (set by the
# orchestrator) and locates the matching aport at
#   $MARATHON_IMAGE_DIR/packages/device-$MARATHON_TARGET_DEVICE-marathon
#
# These are small meta-packages whose APKBUILDs declare depends= on
# the upstream pmaports device-<NAME> + marathon-shell + the runtime
# stack (greetd, networkmanager, modemmanager, …). No source builds.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DURANIUM_DIR="${DURANIUM_DIR:-${HOME}/.cache/marathon-build/duranium}"
MARATHON_IMAGE_DIR="${MARATHON_IMAGE_DIR:-$(cd "$SCRIPT_DIR/../../.." && pwd)/packaging}"
APORTS_SRC="$MARATHON_IMAGE_DIR/packages"
MKOSI_PKG_DIR="${MKOSI_PKG_DIR:-$DURANIUM_DIR/mkosi.packages}"
DEVICE="${MARATHON_TARGET_DEVICE:?MARATHON_TARGET_DEVICE not set}"

APORT="$APORTS_SRC/device-${DEVICE}-marathon"
[ -d "$APORT" ] || {
    echo "no overlay aport at $APORT — skipping" >&2
    exit 0
}

PKGVER="$(grep -E '^pkgver=' "$APORT/APKBUILD" | cut -d= -f2)"
PKGREL="$(grep -E '^pkgrel=' "$APORT/APKBUILD" | cut -d= -f2)"
TARGET="device-${DEVICE}-marathon-${PKGVER}-r${PKGREL}.apk"

echo "+-- building $TARGET --+"

# device-profile.conf is generated from the device's manifest
# (devices/<vendor>/<codename>/device.toml), not checked in.
GENERATED="$(mktemp -d)"
trap 'rm -rf "$GENERATED"' EXIT
if grep -qw 'device-profile\.conf' "$APORT/APKBUILD"; then
    python3 "${MARATHON_SHELL_SRC:-$(cd "$SCRIPT_DIR/../../.." && pwd)}/tools/devices/devices.py" \
        profile "device-${DEVICE}-marathon" > "$GENERATED/device-profile.conf"
fi

podman run --rm -i \
    -e ALPINE_MIRROR="${ALPINE_MIRROR:-}" \
    --net=host \
    -e DEVICE="$DEVICE" \
    -v "$APORTS_SRC:/aports-src:z,ro" \
    -v "$GENERATED:/generated:z,ro" \
    -v "$MKOSI_PKG_DIR:/out:z" \
    alpine:edge sh -s <<'CSCRIPT'
set -euo pipefail
# ALPINE_MIRROR: replace the CDN lines with a fast mirror (apk takes the first
# repository that has a package). The device package build was missed when the
# other builders got this; cdn.alpinelinux.org is ~33 KB/s here.
if [ -n "${ALPINE_MIRROR:-}" ]; then
    printf '%s/edge/main\n%s/edge/community\n' "$ALPINE_MIRROR" "$ALPINE_MIRROR" \
        > /etc/apk/repositories
fi
apk add --no-cache --quiet abuild rsync 2>&1 | tail -3 || true

mkdir -p /root/.abuild
abuild-keygen -a -n -q
KEY_PRIV=$(ls /root/.abuild/*.rsa | head -1)
cp "${KEY_PRIV}.pub" /etc/apk/keys/
# REPODEST must be explicit. Writing /etc/abuild.conf wipes the
# distro default, and abuild >=3.18 then falls back to
# $XDG_DATA_HOME/abuild, not /root/packages — the copy below silently
# found nothing and the image baked without these apks.
printf 'PACKAGER_PRIVKEY=%s\nREPODEST=/root/packages\n' "$KEY_PRIV" > /etc/abuild.conf

mkdir -p /work/aports
rsync -a --checksum --no-times /aports-src/ /work/aports/
cp -a /generated/. "/work/aports/device-${DEVICE}-marathon/"

cd "/work/aports/device-${DEVICE}-marathon"
abuild -F checksum >/dev/null
# abuild -d skips dependencies; the HackberryPi overlay needs dtc.
mk=$(srcdir=/; . ./APKBUILD; echo ${makedepends:-})
[ -z "$mk" ] || apk add --no-cache --quiet $mk
abuild -d -F

cp "/root/packages/aports/aarch64/device-${DEVICE}-marathon-"*.apk /out/
CSCRIPT

echo "+-- done: $MKOSI_PKG_DIR/$TARGET --+"
ls -l "$MKOSI_PKG_DIR/$TARGET"
