#!/usr/bin/env bash
# Build a Marathon fork aport that compiles source (linux-*-marathon,
# u-boot-*-marathon) into mkosi.packages/. Unlike the device overlay these
# need their makedepends, some of which (postmarketos-installkernel) only
# postmarketOS ships, so its signed repo is added next to Alpine's.
#
# Usage: build-aport-apk.sh <pkgname>, or APORT=<pkgname> in the env.
# NO_DEPS=1 installs only makedepends=, for meta-packages and aports whose
# depends are other local packages. JOBS=<n> caps abuild's make jobs, which
# default to every CPU. MARATHON_CCACHE_DIR=<dir> keeps a compiler cache
# there (CI keeps it between runs).
#
# Native cross builds: ALPINE_IMAGE=alpine-amd64 CARCH=aarch64 runs abuild in
# an x86_64 container for a package whose arch= is aarch64. This only works
# for aports whose makedepends are arch-generic host tools (kernels build with
# LLVM=1, so clang/lld are all that matters) — abuild's -r would try to
# install aarch64 packages into the x86_64 root, so CARCH implies NO_DEPS.
set -euo pipefail

PKG="${1:-${APORT:?usage: $0 <pkgname> (or APORT=<pkgname>)}}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DURANIUM_DIR="${DURANIUM_DIR:-${HOME}/.cache/marathon-build/duranium}"
MARATHON_IMAGE_DIR="${MARATHON_IMAGE_DIR:-$(cd "$SCRIPT_DIR/../../.." && pwd)/packaging}"
APORTS_SRC="$MARATHON_IMAGE_DIR/packages"
MKOSI_PKG_DIR="${MKOSI_PKG_DIR:-$DURANIUM_DIR/mkosi.packages}"
PMOS_KEY="$DURANIUM_DIR/pmaports/main/postmarketos-keys/build.postmarketos.org.rsa.pub"
ALPINE_IMAGE="${ALPINE_IMAGE:-alpine:edge}"
CARCH="${CARCH:-}"
if [ -n "$CARCH" ]; then
    NO_DEPS="${NO_DEPS:-1}"
fi

[ -f "$APORTS_SRC/$PKG/APKBUILD" ] || { echo "error: no aport $APORTS_SRC/$PKG" >&2; exit 1; }
[ -f "$PMOS_KEY" ] || { echo "error: postmarketOS key not found at $PMOS_KEY" >&2; exit 1; }
mkdir -p "$MKOSI_PKG_DIR"

echo "+-- building $PKG --+"

# Big aports (wpewebkit) outgrow the container's storage; MARATHON_APK_WORK_DIR
# puts the build, its sources and the compilers' temporary files on a disk.
WORK_MOUNT_ARGS=()
if [ -n "${MARATHON_APK_WORK_DIR:-}" ]; then
    mkdir -p "$MARATHON_APK_WORK_DIR/tmp" "$MARATHON_APK_WORK_DIR/distfiles"
    WORK_MOUNT_ARGS=(-v "$MARATHON_APK_WORK_DIR:/work:z" -e TMPDIR=/work/tmp -e SRCDEST=/work/distfiles)
fi
if [ -n "${MARATHON_CCACHE_DIR:-}" ]; then
    mkdir -p "$MARATHON_CCACHE_DIR"
    WORK_MOUNT_ARGS+=(-v "$MARATHON_CCACHE_DIR:/ccache:z" -e CCACHE_DIR=/ccache -e USE_CCACHE=1)
fi

podman run --rm -i \
    -e ALPINE_MIRROR="${ALPINE_MIRROR:-}" \
    --net=host \
    "${WORK_MOUNT_ARGS[@]}" \
    -e PKG="$PKG" \
    -e DEPS_FLAG="$([ "${NO_DEPS:-0}" = 1 ] && echo -d || echo -r)" \
    -e WPE_BUILD_JOBS="${WPE_BUILD_JOBS:-}" \
    -e JOBS="${JOBS:-}" \
    ${CARCH:+-e CARCH="$CARCH"} \
    -v "$APORTS_SRC:/aports-src:z,ro" \
    -v "$PMOS_KEY:/etc/apk/keys/build.postmarketos.org.rsa.pub:z,ro" \
    -v "$MKOSI_PKG_DIR:/out:z" \
    "$ALPINE_IMAGE" sh -s <<'CSCRIPT'
set -euo pipefail
# ALPINE_MIRROR: replace the CDN lines with a fast mirror (apk takes the first
# repository that has a package, so appending behind dl-cdn.alpinelinux.org
# would never be reached). mirror.nura.eco measured 21 KB/s on the campus
# network vs 2.3 MB/s for USTC; 2026-12-24. nura stays last for pmOS-only pkgs.
if [ -n "${ALPINE_MIRROR:-}" ]; then
    printf '%s/edge/main\n%s/edge/community\n' "$ALPINE_MIRROR" "$ALPINE_MIRROR" \
        > /etc/apk/repositories
fi
echo https://mirror.postmarketos.org/postmarketos/master >> /etc/apk/repositories
apk add --no-cache --quiet abuild rsync 2>&1 | tail -3 || true

mkdir -p /root/.abuild
abuild-keygen -a -n -q
KEY_PRIV=$(ls /root/.abuild/*.rsa | head -1)
cp "${KEY_PRIV}.pub" /etc/apk/keys/
printf 'PACKAGER_PRIVKEY=%s\nREPODEST=/root/packages\n' "$KEY_PRIV" > /etc/abuild.conf
if [ -n "${USE_CCACHE:-}" ]; then
    apk add --no-cache --quiet ccache
    echo USE_CCACHE=1 >> /etc/abuild.conf
fi

# All of them: an aport may take sources from a sibling (linux-minimal-mp01
# takes the MT6789 series from linux-zinwa-q25).
mkdir -p /work/aports
rsync -a --checksum --no-times /aports-src/ /work/aports/
cd "/work/aports/$PKG"
abuild -F checksum >/dev/null
# abuild -d installs nothing; the compilers and makedepends still have to be there.
if [ "$DEPS_FLAG" = -d ]; then
    apk add --no-cache --quiet build-base $(srcdir=/; . ./APKBUILD; echo ${makedepends:-})
fi
abuild "$DEPS_FLAG" -F

# Every package the APKBUILD made: subpackages need not share its name
# (linux-zinwa-q25 makes q25-kernel-modules).
cp /root/packages/aports/*/*.apk /out/
CSCRIPT

ls -l "$MKOSI_PKG_DIR/$PKG"-*.apk
