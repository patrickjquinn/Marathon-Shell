#!/usr/bin/env bash
# Shared Marathon image-build orchestrator. Per-device entry points
# (scripts/build-qemu-image.sh, build-oneplus6-image.sh, …) call this
# with the right $MARATHON_TARGET_DEVICE and any device-specific
# overlays. Don't run this directly unless you know which device you
# want — the wrappers are the discoverable surface.
#
# Stages, top to bottom:
#
#   0. scripts/ci/check-power-regressions.py: stop before anything is
#      built if the tree lost a power fix.
#   1. Check host tools (podman, qemu, mkosi, EFI firmware) and print
#      install hints per package manager when missing.
#   2. Resolve in-tree packaging/ and run its pipeline-patches/
#      bootstrap.sh, which clones duranium and mkosi at the commits it
#      pins and applies the patch series, under ~/.cache/marathon-build/.
#      Override the location with MARATHON_BUILD_DIR=/path.
#   3. Build local apks in dependency order, skipping any already
#      cached in mkosi.packages/ (drop the .apk or set
#      FORCE_REBUILD=1 to invalidate):
#        marathon-base-config                        ~ 30 s
#        marathon-shell                              ~ 2-3 min
#        postmarketos-ui-marathon                    ~ 30 s
#        device-<device>-marathon  (if present)      ~ 30 s
#   4. Run mkosi to bake the duranium image for the target device.
#      Image lands at ~/.cache/marathon-build/duranium/mkosi.output/.
#   5. Optional --boot / --verify post-bake steps (QEMU target only;
#      device images need flashing — see scripts/flash/).
#
# Inputs:
#   $1                      target device, e.g. "qemu-aarch64",
#                           "oneplus-enchilada", "purism-librem5".
#                           Maps to mkosi's `device-<NAME>` arg.
#                           Also picks up packaging/packages/
#                           device-<NAME>-marathon overlay aport
#                           (when present).
#
# Env overrides:
#   MARATHON_BUILD_DIR      build-cache root (default ~/.cache/marathon-build)
#   MKOSI_SRC               mkosi checkout (default: bootstrap.sh's own)
#   MARATHON_IMAGE_SRC      packaging tree (default: in-tree packaging/)
#   FORCE_REBUILD           "1" → drop cached apks before rebuild
#   MARATHON_DEV_SSH_KEY    public key allowed to log in over SSH (root and
#                           user, key only), for a developer's own phone.
#                           Unset or empty builds an image with no remote
#                           login, as one for other people must be;
#                           marathon-ota publish refuses any other.
#   MARATHON_IMAGE_LAYOUT   "single" (default) or "ab": A/B /usr slots with
#                           signed OTA updates and rollback (docs/OTA.md)
#   MARATHON_OTA_CHANNEL    "stable" (default) or "test": which of
#                           marathon-updates' release feeds the image follows
#   MARATHON_OTA_URL        update feed root for A/B and Zinwa Q25 images
#                           (default https://github.com/patrickjquinn/marathon-updates/releases/download/$MARATHON_OTA_CHANNEL)
#   MARATHON_OTA_PUBKEY     armored public signing key for those images
#                           (default packaging/ota/marathon-ota.asc)

set -euo pipefail

# Resolve repo root (this script lives at $repo/scripts/).
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MARATHON_SHELL_SRC="$(dirname "$SCRIPT_DIR")"
export MARATHON_SHELL_SRC
LIB="$SCRIPT_DIR/qemu/lib"

# Pluck the target device off the front of the arg list. Everything
# after it is forwarded to the option parser.
DEVICE="${1:-}"
if [ -z "$DEVICE" ] || [ "$DEVICE" = "-h" ] || [ "$DEVICE" = "--help" ]; then
    sed -n '2,/^set -euo pipefail/p' "$0" | sed 's/^# \{0,1\}//'
    exit 0
fi
shift
case "$DEVICE" in
    -*) echo "first arg must be the target device, not an option ($DEVICE)" >&2; exit 64 ;;
esac
export MARATHON_TARGET_DEVICE="$DEVICE"

# CLI parsing — keep it small.
#
#   --boot          (after the bake) launch a GL-accelerated interactive
#                   QEMU. Auto-picks GTK if $DISPLAY/$WAYLAND_DISPLAY are
#                   present, else VNC on 127.0.0.1:5905.
#   --verify        (after the bake) headless boot + run verify-mail.sh.
#                   Exits with verify-mail.sh's return code.
#   --boot-only     SKIP the build/bake stages; boot the already-baked
#                   image. Use for fast iteration after a build.
#   --bump          give the image a new IMAGE_VERSION (mkosi bump). An
#                   OTA update has to be newer than what devices run.
#   --packages-only build the apks (stage 3) and stop before the bake.
#                   MARATHON_ONLY_PACKAGES="<label>..." builds only those
#                   (the labels stage 3 prints), so CI can build packages
#                   on separate runners.
#   --plan          print how stage 3 would build each apk, one "plan
#                   <label> <builder> <env>" line each, and build nothing;
#                   CI keys its package store on it (scripts/ci/packages.py).
BOOT=0
BOOT_ONLY=0
VERIFY=0
BUMP=0
PACKAGES_ONLY=0
PLAN=0
for a in "$@"; do
    case "$a" in
        --boot)       BOOT=1 ;;
        --verify)     BOOT=1; VERIFY=1 ;;
        --boot-only)  BOOT_ONLY=1; BOOT=1 ;;
        --bump)       BUMP=1 ;;
        --packages-only) PACKAGES_ONLY=1 ;;
        --plan)       PLAN=1; PACKAGES_ONLY=1 ;;
        -h|--help)
            sed -n '2,/^set -euo pipefail/p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *) echo "unknown arg: $a (try --help)" >&2; exit 64 ;;
    esac
done

if [ "$PLAN" = 1 ]; then
    MARATHON_IMAGE_DIR="$MARATHON_SHELL_SRC/packaging"
else
    if [ "$BOOT_ONLY" = 0 ]; then
        echo "==> stage 0: power regressions"
        python3 "$SCRIPT_DIR/ci/check-power-regressions.py"
    fi

    echo "==> stage 1: host prerequisites"
    bash "$LIB/check-host.sh"
    bash "$LIB/check-build-storage.sh" "${MARATHON_BUILD_DIR:-$HOME/.cache/marathon-build}" \
        "${XDG_CACHE_HOME:-$HOME/.cache}/mkosi" ${MARATHON_APK_WORK_DIR:+"$MARATHON_APK_WORK_DIR"}

    echo "==> stage 2: dependency trees"
    # shellcheck source=qemu/lib/setup-trees.sh
    . "$LIB/setup-trees.sh"

    # --boot-only short-circuits the build chain — straight to the
    # launcher. Useful after a regular build to pop the QEMU window
    # again without re-running mkosi.
    if [ "$BOOT_ONLY" -eq 1 ]; then
        echo "==> --boot-only: skipping build, baking, and verify"
        exec bash "$LIB/boot-image.sh"
    fi
fi

# Helper — only build an apk if no matching file already exists in
# mkosi.packages/ (or FORCE_REBUILD=1). Each builder script writes
# its output via its own MKOSI_PKG_DIR env var that we already
# exported from setup-trees.sh.
#
# Cache invalidation: $glob is a wildcard like `marathon-shell-*.apk`,
# so any older version satisfies the existence check by default. The
# optional $aport_apkbuild arg makes the helper compare the CURRENT
# pkgver-pkgrel from the source APKBUILD against the cached filename
# — if they differ, the cache is stale and we rebuild. Without this
# guard a pkgrel bump in the source would silently fall back to the
# previous build (the bug that shipped r2 on a r5 source twice in a
# row).
build_if_missing() {
    local label="$1" glob="$2" script="$3" aport_apkbuild="${4:-}"
    if [ -n "${MARATHON_ONLY_PACKAGES:-}" ]; then
        case " $MARATHON_ONLY_PACKAGES " in *" $label "*) ;; *) return 0 ;; esac
    fi
    if [ "$PLAN" = 1 ]; then
        echo "plan $label ${script#"$MARATHON_SHELL_SRC/"} APORT=${APORT:-} NO_DEPS=${NO_DEPS:-}" \
            "PILOT_PKGS=${PILOT_PKGS:-} DECKARD_SRC=${DECKARD_SRC:-}"
        return 0
    fi
    if [ "${FORCE_REBUILD:-0}" = "1" ]; then
        rm -f "$MKOSI_PKG_DIR"/$glob 2>/dev/null || true
    fi

    # Stale-cache check: if the caller passed an APKBUILD path, derive
    # the expected filename from its pkgver+pkgrel and only treat the
    # cache as warm when that exact apk is present.
    if [ -n "$aport_apkbuild" ] && [ -f "$aport_apkbuild" ]; then
        local pkgver pkgrel pkgname expected
        # Sourced, not grepped: pkgname can be built from other variables
        # (linux-$_flavor-marathon).
        # shellcheck source=/dev/null
        read -r pkgname pkgver pkgrel < <(set +u; . "$aport_apkbuild" >/dev/null 2>&1
                                          echo "$pkgname $pkgver $pkgrel")
        if [ -n "$pkgver" ] && [ -n "$pkgrel" ] && [ -n "$pkgname" ]; then
            expected="${pkgname}-${pkgver}-r${pkgrel}.apk"
            if [ -f "$MKOSI_PKG_DIR/$expected" ]; then
                echo "==> $label: cached ($expected)"
                return 0
            fi
            if compgen -G "$MKOSI_PKG_DIR/$glob" >/dev/null; then
                local stale
                stale=$(for f in "$MKOSI_PKG_DIR"/$glob; do printf '%s ' "${f##*/}"; done)
                echo "==> $label: cache STALE (want $expected, have $stale) — rebuilding"
                rm -f "$MKOSI_PKG_DIR"/$glob
            fi
        fi
    elif compgen -G "$MKOSI_PKG_DIR/$glob" >/dev/null; then
        echo "==> $label: cached ($(ls -1 "$MKOSI_PKG_DIR"/$glob | tail -1 | xargs -n1 basename))"
        return 0
    fi

    echo "==> $label: building"
    MARATHON_SHELL_SRC="$MARATHON_SHELL_SRC" \
    MARATHON_IMAGE_DIR="$MARATHON_IMAGE_DIR" \
    DURANIUM_DIR="$DURANIUM_DIR" \
    MKOSI_PKG_DIR="$MKOSI_PKG_DIR" \
        bash "$script"
}

# The fork builders below trust postmarketOS's key from pmaports, which
# build-image.py would otherwise clone only at stage 4.
if [ "$PLAN" = 0 ] && [ ! -d "$DURANIUM_DIR/pmaports" ]; then
    (cd "$DURANIUM_DIR/scripts" && python3 -c 'from pmaports import prepare_pmaports; prepare_pmaports("edge")')
fi

echo "==> stage 3: build apks"
APORTS_DIR="$MARATHON_IMAGE_DIR/packages"
build_if_missing "marathon-base-config"      'marathon-base-config-*.apk'     "$LIB/build-marathon-base-config-apk.sh"      "$APORTS_DIR/marathon-base-config/APKBUILD"
build_if_missing "marathon-plymouth-theme"   'marathon-plymouth-theme-*.apk'  "$LIB/build-marathon-plymouth-theme-apk.sh"   "$APORTS_DIR/marathon-plymouth-theme/APKBUILD"
build_if_missing "keel-silica"               'keel-silica-*.apk'              "$LIB/build-keel-silica-apk.sh"               "$APORTS_DIR/keel-silica/APKBUILD"
APORT=wpewebkit \
build_if_missing "wpewebkit"                 'wpewebkit-[0-9]*.apk'           "$LIB/build-aport-apk.sh"                     "$APORTS_DIR/wpewebkit/APKBUILD"
APORT=libjxl0.11 NO_DEPS=1 \
build_if_missing "libjxl0.11"                'libjxl0.11-[0-9]*.apk'          "$LIB/build-aport-apk.sh"                     "$APORTS_DIR/libjxl0.11/APKBUILD"
# Pilot's daemon and keel-mcp, from this tree; the app is marathon-shell's
# shoal-pilot subpackage.
PILOT_PKGS=keel-mcp \
build_if_missing "keel-mcp"                  'keel-mcp-*.apk'                 "$LIB/build-pilot-apk.sh"                     "$APORTS_DIR/keel-mcp/APKBUILD"
PILOT_PKGS=shoal-pilotd \
build_if_missing "shoal-pilotd"              'shoal-pilotd-*.apk'             "$LIB/build-pilot-apk.sh"                     "$APORTS_DIR/shoal-pilotd/APKBUILD"
# Reef, the store, from this tree.
PILOT_PKGS=shipwright-reef \
build_if_missing "shipwright-reef"           'shipwright-reef-*.apk'          "$LIB/build-pilot-apk.sh"                     "$APORTS_DIR/shipwright-reef/APKBUILD"
APORT=marathon-keyboard-words NO_DEPS=1 \
build_if_missing "marathon-keyboard-words"   'marathon-keyboard-words-*.apk'  "$LIB/build-aport-apk.sh"                     "$APORTS_DIR/marathon-keyboard-words/APKBUILD"
APORT=marathon-llm NO_DEPS=1 \
build_if_missing "marathon-llm"              'marathon-llm-[0-9]*.apk'         "$LIB/build-aport-apk.sh"                     "$APORTS_DIR/marathon-llm/APKBUILD"
# Pilot's llama.cpp (smolmaxxing's patch), installed with marathon-llm on
# aarch64.
APORT=marathon-llm-runtime NO_DEPS=1 \
build_if_missing "marathon-llm-runtime"      'marathon-llm-runtime-*.apk'     "$LIB/build-aport-apk.sh"                     "$APORTS_DIR/marathon-llm-runtime/APKBUILD"
# Pacific, the browser, from this tree.
build_if_missing "pacific"                   'pacific-*.apk'                  "$LIB/build-pacific-apk.sh"                   "$APORTS_DIR/pacific/APKBUILD"
APORT=marathon-shipwright-apps NO_DEPS=1 \
build_if_missing "marathon-shipwright-apps"  'marathon-shipwright-apps-*.apk' "$LIB/build-aport-apk.sh"                     "$APORTS_DIR/marathon-shipwright-apps/APKBUILD"
# Deckard at the APKBUILD's pinned commit; DECKARD_SRC=<checkout> builds a
# local Marathon-Deckard instead.
DECKARD_SRC="${DECKARD_SRC-}" \
build_if_missing "deckard"                   'deckard-[0-9]*.apk'             "$LIB/build-deckard-apk.sh"                   "$APORTS_DIR/deckard/APKBUILD"
# The device's class and capabilities (its manifest, devices.py caps) pick
# the layers it takes (docs/PORTING.md): marathon-phone for a phone,
# marathon-android and Android's images for Deckard, marathon-carrier for
# the encrypted /home. An enclosure's capabilities count for its board's
# target (the HackberryPi's for the Pi 5's).
CAPS="$(python3 "$MARATHON_SHELL_SRC/tools/devices/devices.py" caps "$DEVICE" 2>/dev/null || true)"
cap() { printf '%s\n' "$CAPS" | grep -qx "CAP_$1"; }
LAYERS=""
cap CLASS=phone && LAYERS="$LAYERS marathon-phone"
cap DECKARD=1 && LAYERS="$LAYERS marathon-android deckard-images"
cap LUKS=1 && LAYERS="$LAYERS marathon-carrier"
for layer in $LAYERS; do
    APORT=$layer NO_DEPS=1 build_if_missing "$layer" "$layer-[0-9]*.apk" \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/$layer/APKBUILD"
done
# Zinwa Q25: its device package and every q25-*, *-q25 and mt6789-* aport,
# the kernel (linux-zinwa-q25) among them, which depend on each other; the
# modem's ModemManager depends only on Alpine packages, which abuild needs
# installed to trace libmm-glib.
if [ "$DEVICE" = zinwa-q25 ]; then
    for aport in "$APORTS_DIR"/device-zinwa-q25 "$APORTS_DIR"/q25-* "$APORTS_DIR"/*-q25 "$APORTS_DIR"/mt6789-*; do
        [ -f "$aport/APKBUILD" ] || continue
        name="$(basename "$aport")"
        APORT="$name" NO_DEPS=1 build_if_missing "$name" "$name-[0-9]*.apk" \
            "$LIB/build-aport-apk.sh" "$aport/APKBUILD"
    done
    # Satellite positioning, from this tree.
    PILOT_PKGS=marathon-gnssd build_if_missing "marathon-gnssd" 'marathon-gnssd-[0-9]*.apk' \
        "$LIB/build-pilot-apk.sh" "$APORTS_DIR/marathon-gnssd/APKBUILD"
    APORT=modemmanager-mtk-ccci build_if_missing "modemmanager-mtk-ccci" 'modemmanager-mtk-ccci-[0-9]*.apk' \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/modemmanager-mtk-ccci/APKBUILD"
    # Panfrost's, without the import of every client buffer into mediatek-drm.
    APORT=mesa build_if_missing "mesa" 'mesa-[0-9]*.apk' \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/mesa/APKBUILD"
fi
# Zinwa P26 (Passport): its kernel and device package, the
# modem (p26-modem with its ModemManager plugin) and GNSS (marathon-gnssd and
# the DSP-image extractor p26-gnss-firmware), and the Panfrost mesa.
if [ "$DEVICE" = zinwa-p26 ]; then
    for aport in "$APORTS_DIR/linux-zinwa-p26" "$APORTS_DIR/device-zinwa-p26" \
        "$APORTS_DIR/q25-connsys-firmware" \
        "$APORTS_DIR/p26-md1-firmware" "$APORTS_DIR/p26-modem" \
        "$APORTS_DIR/p26-gnss-firmware"; do
        name="$(basename "$aport")"
        APORT="$name" NO_DEPS=1 build_if_missing "$name" "$name-[0-9]*.apk" \
            "$LIB/build-aport-apk.sh" "$aport/APKBUILD"
    done
    # Satellite positioning, from this tree.
    PILOT_PKGS=marathon-gnssd build_if_missing "marathon-gnssd" 'marathon-gnssd-[0-9]*.apk' \
        "$LIB/build-pilot-apk.sh" "$APORTS_DIR/marathon-gnssd/APKBUILD"
    APORT=modemmanager-mtk-ccci build_if_missing "modemmanager-mtk-ccci" 'modemmanager-mtk-ccci-[0-9]*.apk' \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/modemmanager-mtk-ccci/APKBUILD"
    APORT=mesa build_if_missing "mesa" 'mesa-[0-9]*.apk' \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/mesa/APKBUILD"
fi
# Minimal Phone MP01: its kernel, named by device-minimal-mp01, its device
# package, the MT6789 aports, and the Q25's CONNSYS firmware and Panfrost
# mesa.
if [ "$DEVICE" = minimal-mp01 ]; then
    # shellcheck source=/dev/null disable=SC2154 # _kernel comes from the APKBUILD
    kernel=$(set +u; . "$APORTS_DIR/device-minimal-mp01/APKBUILD"; echo "$_kernel")
    if [ ! -f "$APORTS_DIR/$kernel/APKBUILD" ]; then
        echo "error: device-minimal-mp01 needs $kernel, which has no aport in $APORTS_DIR yet" >&2
        exit 1
    fi
    for aport in "$APORTS_DIR/$kernel" "$APORTS_DIR"/device-minimal-mp01 "$APORTS_DIR"/mt6789-* \
        "$APORTS_DIR"/q25-connsys-firmware; do
        name="$(basename "$aport")"
        APORT="$name" NO_DEPS=1 build_if_missing "$name" "$name-[0-9]*.apk" \
            "$LIB/build-aport-apk.sh" "$aport/APKBUILD"
    done
    APORT=mesa build_if_missing "mesa" 'mesa-[0-9]*.apk' \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/mesa/APKBUILD"
fi
# Jolla Phone: the SoC kernel device-jolla-jp2601 names, that package, and
# the radios: CONNSYS services and firmware, the modem stack and its
# ModemManager.
if [ "$DEVICE" = jolla-jp2601 ]; then
    # shellcheck source=/dev/null disable=SC2154 # _kernel comes from the APKBUILD
    kernel=$(set +u; . "$APORTS_DIR/device-jolla-jp2601/APKBUILD"; echo "$_kernel")
    for aport in "$APORTS_DIR/$kernel" "$APORTS_DIR"/device-jolla-jp2601 \
        "$APORTS_DIR"/mt6858-platform "$APORTS_DIR"/jp2601-connsys-firmware "$APORTS_DIR"/jp2601-modem; do
        name="$(basename "$aport")"
        APORT="$name" NO_DEPS=1 build_if_missing "$name" "$name-[0-9]*.apk" \
            "$LIB/build-aport-apk.sh" "$aport/APKBUILD"
    done
    # Its depends are Alpine's only; abuild needs them to trace libmm-glib.
    APORT=modemmanager-mtk-ccci build_if_missing "modemmanager-mtk-ccci" 'modemmanager-mtk-ccci-[0-9]*.apk' \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/modemmanager-mtk-ccci/APKBUILD"
    # Satellite positioning (mt6858-platform depends on it), from this tree.
    PILOT_PKGS=marathon-gnssd build_if_missing "marathon-gnssd" 'marathon-gnssd-[0-9]*.apk' \
        "$LIB/build-pilot-apk.sh" "$APORTS_DIR/marathon-gnssd/APKBUILD"
    # The Other Half's back covers (device-jolla-jp2601-marathon depends on it).
    PILOT_PKGS=marathon-tohd build_if_missing "marathon-tohd" 'marathon-tohd-[0-9]*.apk' \
        "$LIB/build-pilot-apk.sh" "$APORTS_DIR/marathon-tohd/APKBUILD"
    # fprintd's, with the fingerprint sensor's goodixmilan driver.
    APORT=libfprint build_if_missing "libfprint" 'libfprint-[0-9]*.apk' \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/libfprint/APKBUILD"
    # LiteRT, for models on the CPU and the Mali GPU (OpenCL).
    APORT=tensorflow-lite NO_DEPS=1 build_if_missing "tensorflow-lite" 'tensorflow-lite-[0-9]*.apk' \
        "$LIB/build-aport-apk.sh" "$APORTS_DIR/tensorflow-lite/APKBUILD"
fi
# marathon-shell's camera app builds against it (build-marathon-shell-apk.sh
# installs it from mkosi.packages), on every device; the Q25's cameras also
# need its software ISP patches, which postmarketOS's lacks.
APORT=libcamera build_if_missing "libcamera" 'libcamera-[0-9]*.apk' \
    "$LIB/build-aport-apk.sh" "$APORTS_DIR/libcamera/APKBUILD"
# GeoClue without the Avahi and GPS refresh-rate errors a phone logs at
# every location start.
APORT=geoclue build_if_missing "geoclue" 'geoclue-[0-9]*.apk' \
    "$LIB/build-aport-apk.sh" "$APORTS_DIR/geoclue/APKBUILD"
# mmsd-tng that makes one MMS of one MMS notification.
APORT=mmsd-tng build_if_missing "mmsd-tng" 'mmsd-tng-[0-9]*.apk' \
    "$LIB/build-aport-apk.sh" "$APORTS_DIR/mmsd-tng/APKBUILD"
# The bus proxy that lets WebKit start its own inside an app's sandbox.
APORT=xdg-dbus-proxy build_if_missing "xdg-dbus-proxy" 'xdg-dbus-proxy-[0-9]*.apk' \
    "$LIB/build-aport-apk.sh" "$APORTS_DIR/xdg-dbus-proxy/APKBUILD"
# Qt without the shell's crash when a touchscreen goes as soon as it comes.
APORT=qt6-qtbase build_if_missing "qt6-qtbase" 'qt6-qtbase-[0-9]*.apk' \
    "$LIB/build-aport-apk.sh" "$APORTS_DIR/qt6-qtbase/APKBUILD"
# QML that runs keel's AOT-compiled functions when an argument is left out.
APORT=qt6-qtdeclarative build_if_missing "qt6-qtdeclarative" 'qt6-qtdeclarative-[0-9]*.apk' \
    "$LIB/build-aport-apk.sh" "$APORTS_DIR/qt6-qtdeclarative/APKBUILD"
APORT=umtp-responder \
build_if_missing "umtp-responder"            'umtp-responder-*.apk'           "$LIB/build-aport-apk.sh"                     "$APORTS_DIR/umtp-responder/APKBUILD"
build_if_missing "marathon-shell"            'marathon-shell-*.apk'           "$LIB/build-marathon-shell-apk.sh"            "$APORTS_DIR/marathon-shell/APKBUILD"
APORT=marathon-mobile-config NO_DEPS=1 \
build_if_missing "marathon-mobile-config"    'marathon-mobile-config-*.apk'   "$LIB/build-aport-apk.sh"                     "$APORTS_DIR/marathon-mobile-config/APKBUILD"
build_if_missing "postmarketos-ui-marathon"  'postmarketos-ui-marathon-*.apk' "$LIB/build-postmarketos-ui-marathon-apk.sh"  "$APORTS_DIR/postmarketos-ui-marathon/APKBUILD"

# Device-specific Marathon overlay (pulls the upstream pmaports
# device-<NAME> plus Marathon's runtime stack as dependencies).
# QEMU has no overlay aport — its mkosi.images/base picks up the
# right packages directly. Real devices need this.
DEVICE_OVERLAY_APORT="$APORTS_DIR/device-$MARATHON_TARGET_DEVICE-marathon"
if [ -d "$DEVICE_OVERLAY_APORT" ]; then
    # Forks the overlay depends on (kernel, U-Boot, ...) and the packages
    # only packaging/ has (the Librem 5's librem5-vivante-blobs); apk takes
    # them from mkosi.packages in place of, or beside, pmaports'.
    # shellcheck source=/dev/null disable=SC2154 # depends comes from the APKBUILD
    for fork in $(set +u; . "$DEVICE_OVERLAY_APORT/APKBUILD"; echo $depends); do
        # A device overlay it depends on (CM5 on Pi 5) has its own builder.
        case "$fork" in device-*) continue ;; esac
        [ -f "$APORTS_DIR/$fork/APKBUILD" ] || continue
        APORT="$fork" build_if_missing "$fork" "$fork-*.apk" \
            "$LIB/build-aport-apk.sh" "$APORTS_DIR/$fork/APKBUILD"
    done
    build_if_missing "device-$MARATHON_TARGET_DEVICE-marathon" \
        "device-$MARATHON_TARGET_DEVICE-marathon-*.apk" \
        "$LIB/build-device-marathon-apk.sh" \
        "$DEVICE_OVERLAY_APORT/APKBUILD"
fi

if [ "$PACKAGES_ONLY" -eq 1 ]; then
    echo "==> --packages-only: apks built, skipping the bake"
    exit 0
fi

# A/B images update over the air (docs/OTA.md): sysupdate transfers for the
# feed at $MARATHON_OTA_URL and the keyring that verifies it go into the
# image through mkosi.extra. Single-root images get neither, except those
# whose root is a file on a userdata carrier (the Q25's, the Jolla Phone's)
# with room for the next one.
export MARATHON_IMAGE_LAYOUT="${MARATHON_IMAGE_LAYOUT:-single}"
# MARATHON_LAYERS=1: the root is split afterwards into the system image and
# this device's layer (docs/design/SYSTEM_DEVICE_SPLIT.md), which carries
# the transfers for both.
MARATHON_LAYERS="${MARATHON_LAYERS:-0}"
if [ "$MARATHON_LAYERS" = 1 ]; then
    CARRIER="$(python3 "$MARATHON_SHELL_SRC/tools/devices/devices.py" carrier --layers "$MARATHON_TARGET_DEVICE")"
    [ -n "$CARRIER" ] || { echo "error: MARATHON_LAYERS=1 needs a carrier device" >&2; exit 1; }
else
    CARRIER="$(python3 "$MARATHON_SHELL_SRC/tools/devices/devices.py" carrier "$MARATHON_TARGET_DEVICE")"
fi
CARRIER_NAME="$(printf '%s\n' "$CARRIER" | sed -n 's/^CARRIER_NAME=//p')"
CARRIER_LAYER="$(printf '%s\n' "$CARRIER" | sed -n 's/^CARRIER_LAYER=//p')"
OTA=0
if [ "$MARATHON_IMAGE_LAYOUT" = "ab" ] || [ -n "$CARRIER" ]; then
    OTA=1
fi
export MARATHON_DEV_SSH_KEY="${MARATHON_DEV_SSH_KEY:-}"
[ -z "$MARATHON_DEV_SSH_KEY" ] ||
    echo "==> developer image: SSH as root and user with $MARATHON_DEV_SSH_KEY; not for other people" >&2
OTA_TRANSFERS="$DURANIUM_DIR/mkosi.extra/usr/lib/sysupdate.d"
OTA_DEVICE_TRANSFERS="$DURANIUM_DIR/mkosi.extra/usr/lib/sysupdate.device.d"
OTA_KEYRING="$DURANIUM_DIR/mkosi.extra/usr/lib/systemd/import-pubring.pgp"
# Raspberry Pi A/B (mkosi.repart.ab-pi): autoboot.txt for partition 1, the
# initramfs hooks that mount the shared data partition, a watchdog, no
# first-boot systemd-repart (its repart.d describes the QEMU /usr slots), and
# "Erase all content" (docs/FACTORY_RESET.md).
FACTORY_RESET_UNITS="usr/lib/systemd/system/marathon-factory-reset.socket usr/lib/systemd/system/marathon-factory-reset@.service usr/lib/systemd/system/sockets.target.wants/marathon-factory-reset.socket"
PI_AB_EXTRA="usr/share/marathon/ab usr/share/mkinitfs usr/lib/systemd/system.conf.d usr/lib/systemd/system/systemd-repart.service.d usr/libexec/marathon-factory-reset usr/libexec/marathon-wipe-data $FACTORY_RESET_UNITS"
rm -rf "$OTA_TRANSFERS" "$OTA_DEVICE_TRANSFERS" "$OTA_KEYRING"
for d in $PI_AB_EXTRA; do rm -rf "${DURANIUM_DIR:?}/mkosi.extra/$d"; done
# The device's manifest names its update templates (devices.py ota).
OTA_TEMPLATES="$MARATHON_IMAGE_SRC/ota/$(python3 "$MARATHON_SHELL_SRC/tools/devices/devices.py" ota "$MARATHON_TARGET_DEVICE")"
[ "$MARATHON_LAYERS" = 0 ] || OTA_TEMPLATES="$MARATHON_IMAGE_SRC/ota/layers/sysupdate.d"
if [ "$OTA" = 1 ]; then
    OTA_URL="${MARATHON_OTA_URL:-https://github.com/patrickjquinn/marathon-updates/releases/download/${MARATHON_OTA_CHANNEL:-stable}}"
    OTA_PUBKEY="${MARATHON_OTA_PUBKEY:-$MARATHON_IMAGE_SRC/ota/marathon-ota.asc}"
    if [ ! -s "$OTA_PUBKEY" ]; then
        echo "error: an updatable image needs the update signing key's public half at $OTA_PUBKEY" >&2
        echo "       create one: scripts/ota/marathon-ota keygen --gnupghome ~/.marathon-secrets/ota/gnupg --export $OTA_PUBKEY" >&2
        exit 1
    fi
    mkdir -p "$OTA_TRANSFERS" "$(dirname "$OTA_KEYRING")"
    for t in "$OTA_TEMPLATES"/*.transfer.in "${OTA_TEMPLATES%.d}.device.d"/*.transfer.in; do
        [ -e "$t" ] || continue
        out="$OTA_TRANSFERS"
        case "$t" in */sysupdate.device.d/*) out="$OTA_DEVICE_TRANSFERS"; mkdir -p "$out" ;; esac
        # @LAYER_VERSION@ is the build's version, known after the bump below.
        sed -e "s|@MARATHON_OTA_URL@|${OTA_URL%/}|g" -e "s|@CARRIER_NAME@|$CARRIER_NAME|g" \
            -e "s|@CARRIER_LAYER@|$CARRIER_LAYER|g" "$t" > "$out/$(basename "$t" .in)"
    done
    gpg --dearmor < "$OTA_PUBKEY" > "$OTA_KEYRING"
    case "$MARATHON_TARGET_DEVICE" in
        raspberry-pi*)
            PI_SRC="$MARATHON_IMAGE_SRC/ota/pi"
            EXTRA="$DURANIUM_DIR/mkosi.extra"
            install -Dm644 "$PI_SRC/autoboot.txt" "$EXTRA/usr/share/marathon/ab/autoboot/autoboot.txt"
            install -Dm755 -t "$EXTRA/usr/share/mkinitfs/hooks" "$PI_SRC"/mkinitfs/hooks/*.sh
            install -Dm755 -t "$EXTRA/usr/share/mkinitfs/hooks-cleanup" "$PI_SRC"/mkinitfs/hooks-cleanup/*.sh
            install -Dm644 -t "$EXTRA/usr/share/mkinitfs/modules" "$PI_SRC"/mkinitfs/modules/*.modules
            install -Dm644 -t "$EXTRA/usr/share/mkinitfs/files" "$PI_SRC"/mkinitfs/files/*.files
            install -Dm755 -t "$EXTRA/usr/libexec" "$PI_SRC/factory-reset/marathon-factory-reset" \
                "$PI_SRC/factory-reset/marathon-wipe-data"
            install -Dm644 -t "$EXTRA/usr/lib/systemd/system" "$PI_SRC/factory-reset/marathon-factory-reset.socket" \
                "$PI_SRC/factory-reset/marathon-factory-reset@.service"
            mkdir -p "$EXTRA/usr/lib/systemd/system/sockets.target.wants"
            ln -sf ../marathon-factory-reset.socket "$EXTRA/usr/lib/systemd/system/sockets.target.wants/"
            install -Dm644 -t "$EXTRA/usr/lib/systemd/system.conf.d" "$PI_SRC/50-marathon-watchdog.conf"
            install -Dm644 -t "$EXTRA/usr/lib/systemd/system/systemd-repart.service.d" "$PI_SRC"/systemd-repart.service.d/*.conf
            ;;
    esac
    echo "==> OTA: updates from $OTA_URL, signed by $(basename "$OTA_PUBKEY")"
fi

# A root that boots as a file on a userdata carrier (the manifest's
# boot.carrier) carries its carrier.conf and the initramfs hook that mounts
# it; mkosi-configure.py and mkosi.finalize give a root with carrier.conf
# the root-only layout and its own initramfs (pipeline patch 0060).
EXTRA="$DURANIUM_DIR/mkosi.extra"
CARRIER_CONF="$EXTRA/usr/share/marathon/carrier.conf"
rm -f "$CARRIER_CONF" "$EXTRA/usr/share/mkinitfs/hooks-cleanup/50-marathon-carrier.sh" \
    "$EXTRA/usr/share/mkinitfs/files/50-marathon-carrier.files" \
    "$EXTRA/usr/share/mkinitfs/modules/50-marathon-carrier.modules"
if [ -n "$CARRIER" ]; then
    if [ "$MARATHON_IMAGE_LAYOUT" != single ]; then
        echo "error: $MARATHON_TARGET_DEVICE boots its root from a userdata carrier, not MARATHON_IMAGE_LAYOUT=$MARATHON_IMAGE_LAYOUT" >&2
        exit 1
    fi
    mkdir -p "$(dirname "$CARRIER_CONF")"
    printf '%s\n' "$CARRIER" > "$CARRIER_CONF"
    install -Dm755 -t "$EXTRA/usr/share/mkinitfs/hooks-cleanup" \
        "$MARATHON_IMAGE_SRC/carrier/mkinitfs/hooks-cleanup/50-marathon-carrier.sh"
    install -Dm644 -t "$EXTRA/usr/share/mkinitfs/files" \
        "$MARATHON_IMAGE_SRC/carrier/mkinitfs/files/50-marathon-carrier.files"
    install -Dm644 -t "$EXTRA/usr/share/mkinitfs/modules" \
        "$MARATHON_IMAGE_SRC/carrier/mkinitfs/modules/50-marathon-carrier.modules"
    echo "==> userdata carrier: $(sed -n 's/^CARRIER_NAME=//p' "$CARRIER_CONF").rootfs_file="
fi

if [ "$BUMP" -eq 1 ]; then
    (cd "$DURANIUM_DIR" && PATH="$(dirname "$MKOSI_BIN"):$PATH" "$MKOSI_BIN" bump)
fi
# A layered build's whole root is a bridge release (docs/RELEASING.md), so
# its device transfer needs a version too: this build's.
if [ "$OTA" = 1 ] && [ -d "$OTA_DEVICE_TRANSFERS" ]; then
    sed -i "s|@LAYER_VERSION@|$(cat "$DURANIUM_DIR/mkosi.version")|g" "$OTA_DEVICE_TRANSFERS"/*.transfer
fi

# A Pi 5 image with the HackberryPi overlay (mkosi-configure.py installs it
# when its apk is in mkosi.packages) is a HackberryPi image: its own image
# id, and so its own update feed (pipeline patch 0056).
IMAGE_DEVICE="$MARATHON_TARGET_DEVICE"
if [ "$MARATHON_TARGET_DEVICE" = raspberry-pi5 ] \
        && compgen -G "$DURANIUM_DIR/mkosi.packages/device-hackberrypi-cm5-marathon-*.apk" >/dev/null; then
    IMAGE_DEVICE=hackberrypi-cm5
fi
export MARATHON_IMAGE_DEVICE="$IMAGE_DEVICE"

echo "==> stage 4: bake image for device=$MARATHON_TARGET_DEVICE (layout $MARATHON_IMAGE_LAYOUT, version $(cat "$DURANIUM_DIR/mkosi.version" 2>/dev/null || echo new))"
cd "$DURANIUM_DIR"
PATH="$(dirname "$MKOSI_BIN"):$PATH" \
    python3 scripts/build-image.py "device-$MARATHON_TARGET_DEVICE" ui-marathon

# mkosi names its output dir + raw artifacts by the device + ui
# pair. Find the freshly written one.
OUT_DIR_GLOB="$DURANIUM_DIR/mkosi.output/${IMAGE_DEVICE}_marathon_edge"
# shellcheck disable=SC2010 # newest by mtime; mkosi's names have no spaces
LATEST_IMG=$(ls -1t "$OUT_DIR_GLOB"/${IMAGE_DEVICE}_marathon_edge_*.raw 2>/dev/null \
    | grep -E "/${IMAGE_DEVICE}_marathon_edge_[0-9]+\.raw$" | head -1)
[ -z "$LATEST_IMG" ] && { echo "no image produced for device-$MARATHON_TARGET_DEVICE" >&2; exit 1; }
echo "==> image ready: $LATEST_IMG"

# Prune superseded split artifacts.
#
# mkosi writes a fresh <image>.<part>-<arch>.<hash>.raw on every bake and
# never removes the previous one. The hash changes each build, so a
# rebuild loop accumulates them silently — twelve builds in one session
# left eleven orphans at ~1.5 GB real each and filled an 85 GB disk twice.
#
# Keep the NEWEST of each split family and drop the rest. Deliberately not
# "older than the UKI": the current split and the .efi are written seconds
# apart in either order, so an mtime comparison against the UKI can delete
# the live split. Newest-per-family has no such race — whatever this bake
# just wrote is by definition the newest.
prune_splits() {
    local dir="$1" fam kept=0 pruned=0
    # Family = filename with the hash segment removed, e.g.
    # qemu-aarch64_marathon_edge_26083101.root-arm64
    for fam in $(ls -1 "$dir"/*.*-*.*.raw "$dir"/*.boot.*.raw "$dir"/*.root.*.raw 2>/dev/null \
                 | sed -E 's|.*/||; s|\.[0-9a-f]{32}\.raw$||' | sort -u); do
        local first=1
        # shellcheck disable=SC2045 # newest first by mtime; mkosi's names have no spaces
        for f in $(ls -1t "$dir/$fam".*.raw 2>/dev/null); do
            if [ "$first" = 1 ]; then first=0; kept=$((kept + 1)); continue; fi
            rm -f "$f"; pruned=$((pruned + 1))
        done
    done
    [ "$pruned" -gt 0 ] && echo "==> pruned $pruned superseded split artifact(s), kept $kept current"
    return 0
}
prune_splits "$OUT_DIR_GLOB"

# Post-bake device-conditional extraction. Some flash flows need
# artifacts the user shouldn't have to fish out of the .raw or apk
# cache by hand; we drop them next to the .raw so the per-device
# flash scripts can pick them up unambiguously.
case "$MARATHON_TARGET_DEVICE" in
    purism-librem5)
        # uuu (SDP → Fastboot) needs phone-boot.img on the HOST to
        # chainload u-boot into the phone's RAM before the eMMC is
        # reachable. Source of truth: the u-boot-librem5 apk that
        # mkosi already downloaded.
        UBOOT_APK=$(ls -1t "$DURANIUM_DIR"/mkosi.cache/*/cache/apk/u-boot-librem5-*.apk \
            "$DURANIUM_DIR"/mkosi.packages/u-boot-librem5-*.apk 2>/dev/null | head -1 || true)
        if [ -n "$UBOOT_APK" ]; then
            PHONE_BOOT="$OUT_DIR_GLOB/phone-boot.img"
            echo "==> extracting phone-boot.img from $(basename "$UBOOT_APK") to $PHONE_BOOT"
            # apk packages are gzipped tarballs; -O streams the entry to stdout.
            tar -xzOf "$UBOOT_APK" usr/share/u-boot/librem5/phone-boot.img > "$PHONE_BOOT" \
                || { echo "warn: phone-boot.img not in apk — uuu flash will need manual UBOOT=" >&2; rm -f "$PHONE_BOOT"; }
        else
            echo "warn: u-boot-librem5 apk not found in mkosi cache; flash-librem5.sh emmc will need UBOOT= set" >&2
        fi
        ;;
    raspberry-pi*|rpi*)
        # Pi firmware boots: kernel + initrd + cmdline.txt direct from
        # the ESP root (no UEFI on Pi 5, so systemd-stub never runs).
        # mkosi.finalize wrote /boot/cmdline.txt; the kernel landed at
        # /vmlinuz-rpi via mkosi.repart's CopyFiles=/boot:/. The initrd
        # is produced separately by mkosi's initrd sub-image and gets
        # dropped at <ESP>/<image-id>/initrd by mkosi's UKI pipeline —
        # NOT at the root where the Pi firmware expects it. Promote it.
        #
        # We rewrite the .raw directly via mtools' @@offset syntax (the
        # FAT inside the GPT-partitioned image), not the .esp.raw split
        # — that split isn't what gets flashed.
        if sfdisk -d "$LATEST_IMG" 2>/dev/null | grep -q '^label: dos'; then
            # build-image.py made it pure MBR for the Pi 5 / CM5 BootROM, and
            # mkosi.finalize already staged kernel_2712.img + the mkinitfs
            # initramfs_2712. What follows is for GPT/verity images: run on
            # MBR it replaced initramfs-rpi with a systemd initrd, then
            # died on the verity UUID lookup.
            echo "==> pure-MBR Pi image: boot files staged by mkosi.finalize"
        elif [ "$MARATHON_IMAGE_LAYOUT" = "ab" ]; then
            # The rest is for duranium's GPT/verity UKI layout, not A/B slots.
            echo "==> A/B GPT Pi image: boot files staged by mkosi.finalize"
        elif ! command -v mcopy >/dev/null || ! command -v sfdisk >/dev/null; then
            echo "warn: mtools/sfdisk missing; cannot promote initrd to ESP root" >&2
            echo "      install with: apt install mtools util-linux  |  dnf install mtools util-linux" >&2
        else
            # Locate ESP partition byte offset inside the .raw via sfdisk.
            # sfdisk -d formats each partition line as
            #   /path/to.raw1 : start=    2048, size=    2097152, type=C12A...
            # The whitespace between `start=` and its value breaks awk-by-field
            # parsing, so pull each value with a regex on the matching line.
            # GPT ESP type, or MBR FAT/ESP (build-image.py makes Pi 5
            # images pure MBR). No match must not trip set -e.
            ESP_OFFSET_SECTORS=$(sfdisk -d "$LATEST_IMG" \
                | grep -iE 'C12A7328-F81F-11D2-BA4B-00A0C93EC93B|type=(e|c|ef)(,|$)' \
                | head -1 | sed -E 's/.*start=[[:space:]]*([0-9]+).*/\1/' || true)
            SECTOR_SIZE=$(sfdisk -d "$LATEST_IMG" \
                | sed -nE 's/^sector-size:[[:space:]]*([0-9]+).*/\1/p')
            if [ -z "${ESP_OFFSET_SECTORS:-}" ] || [ -z "${SECTOR_SIZE:-}" ]; then
                echo "warn: could not parse ESP offset from $LATEST_IMG; skipping initrd promotion" >&2
            else
                ESP_OFFSET_BYTES=$(( ESP_OFFSET_SECTORS * SECTOR_SIZE ))
                # mtools uses image@@offset to scope to the FAT inside.
                ESP_AT="$LATEST_IMG@@$ESP_OFFSET_BYTES"
                # Build a tiny cpio drop-in that overrides
                # systemd-repart.service's ExecStart to specify the boot disk
                # explicitly. Pi-firmware boot has no systemd-stub so
                # LoaderDevicePartUUID is unset; upstream systemd-repart
                # returns 76 ("root block device not found") which is in
                # SuccessExitStatus=76 — service "succeeds" silently, no
                # partition gets created, and initrd-root-fs.target hangs
                # forever waiting for /dev/disk/by-partlabel/pmOS_root before
                # systemd drops to emergency mode. Found via on-hardware
                # boot diagnosis 2026-05-20.
                REPART_FIX_CPIO=""
                REPART_FIX_DIR=$(mktemp -d --suffix=.cm5-repart-fix)
                if [ -n "$REPART_FIX_DIR" ]; then
                    mkdir -p "$REPART_FIX_DIR/etc/systemd/system/systemd-repart.service.d"
                    cat > "$REPART_FIX_DIR/etc/systemd/system/systemd-repart.service.d/pi-disk.conf" <<'DROPIN'
# Pi-firmware boot has no LoaderDevicePartUUID (no systemd-stub in path).
# Tell systemd-repart which disk to target explicitly. /dev/mmcblk0 is
# the SD card on Pi 5 (BCM2712 boot media via the SoC SD controller).
[Service]
ExecStart=
ExecStart=systemd-repart --dry-run=no /dev/mmcblk0
DROPIN
                    REPART_FIX_CPIO=$(mktemp --suffix=.cpio.gz)
                    (cd "$REPART_FIX_DIR" && find etc -print0 \
                        | cpio -o --null -H newc 2>/dev/null \
                        | gzip -c) > "$REPART_FIX_CPIO"
                    rm -rf "$REPART_FIX_DIR"
                fi

                # Plymouth-marathon overlay cpio. The base initramfs from
                # pmaports ships /usr/share/plymouth/plymouthd.defaults with
                # Theme=pmos-spin baked in, and only carries pmos-pulse +
                # pmos-spin themes. plymouthd starts from the initramfs
                # BEFORE /usr (verity) is mounted, so its theme resolution
                # uses the initramfs's own /usr/share — the rootfs marathon-
                # plymouth-theme apk is never consulted on first frame.
                #
                # The fix is the same concatenation trick we use for the
                # repart drop-in: build a tiny cpio that overrides the
                # plymouthd.defaults + ships the marathon theme tree, and
                # tack it onto the end of the stitched initramfs. Linux's
                # concatenated-initramfs format lets later entries shadow
                # earlier ones, so our plymouthd.defaults wins.
                PLYMOUTH_FIX_CPIO=""
                PLYMOUTH_THEME_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/packaging/packages/marathon-plymouth-theme"
                if [ -d "$PLYMOUTH_THEME_DIR" ] && [ -f "$PLYMOUTH_THEME_DIR/marathon.plymouth" ]; then
                    PLYMOUTH_FIX_DIR=$(mktemp -d --suffix=.plymouth-fix)
                    if [ -n "$PLYMOUTH_FIX_DIR" ]; then
                        mkdir -p "$PLYMOUTH_FIX_DIR/usr/share/plymouth/themes/marathon"
                        install -m 644 "$PLYMOUTH_THEME_DIR/marathon.plymouth" \
                            "$PLYMOUTH_FIX_DIR/usr/share/plymouth/themes/marathon/"
                        install -m 644 "$PLYMOUTH_THEME_DIR/marathon.script" \
                            "$PLYMOUTH_FIX_DIR/usr/share/plymouth/themes/marathon/"
                        for _ply in marathon-logo.png marathon-logo@2x.png marathon-wordmark.png \
                            marathon-wordmark@2x.png progress-track.png progress-fill.png \
                            pin-dot.png pin-dot@2x.png; do
                            install -m 644 "$PLYMOUTH_THEME_DIR/$_ply" \
                                "$PLYMOUTH_FIX_DIR/usr/share/plymouth/themes/marathon/"
                        done
                        cat > "$PLYMOUTH_FIX_DIR/usr/share/plymouth/plymouthd.defaults" <<'PLYDEF'
[Daemon]
Theme=marathon
ShowDelay=0
DeviceTimeout=8
DeviceScale=1.0
PLYDEF

                        PLYMOUTH_FIX_CPIO=$(mktemp --suffix=.cpio.gz)
                        (cd "$PLYMOUTH_FIX_DIR" && find usr -print0 \
                            | cpio -o --null -H newc 2>/dev/null \
                            | gzip -c) > "$PLYMOUTH_FIX_CPIO"
                        rm -rf "$PLYMOUTH_FIX_DIR"
                        PLY_FIX_SZ=$(stat -c%s "$PLYMOUTH_FIX_CPIO")
                        echo "==> built plymouth-overlay cpio ($PLY_FIX_SZ B)"
                    fi
                fi

                # Stitch base initrd + kernel-modules initrd. The standalone
                # initrd.cpio.gz in the output dir is ONLY the base (systemd +
                # generators + veritysetup + libs). mkosi packs the kernel-
                # modules cpio archive into the UKI's .initrd section
                # because systemd-stub concatenates them at boot — but on
                # Pi 5 we don't go through the UKI, so we have to do the
                # concatenation here. Without this, dm-verity (=m) is missing
                # and verity composition fails with
                # "Cannot use device verity for verification: Operation not
                # supported" right after "Welcome to systemd!" — boot hangs.
                #
                # Linux supports concatenated initramfs natively: each piece
                # can be gzip/xz/zstd or raw cpio. We gzip the modules cpio
                # (gives ~10% size win) and append to the base.
                BASE_INITRD="$OUT_DIR_GLOB/initrd.cpio.gz"
                UKI_EFI=$(ls -1t "$OUT_DIR_GLOB"/base_*.efi 2>/dev/null | head -1)
                STITCHED=$(mktemp --suffix=.initramfs)
                if [ -f "$BASE_INITRD" ] && [ -n "$UKI_EFI" ] && [ -f "$UKI_EFI" ] && command -v objcopy >/dev/null; then
                    MODULES_CPIO=$(mktemp --suffix=.cpio)
                    # objcopy --dump-section writes the section to the first
                    # positional arg, but also REQUIRES an outfile positional
                    # arg for the (uncopied) PE rewrite. Passing /dev/null
                    # works but objcopy emits "file truncated" on stderr AND
                    # exits 1 — under set -e that kills the script. Use a
                    # throwaway tempfile and discard it after.
                    OBJCOPY_TRASH=$(mktemp --suffix=.efi-trash)
                    objcopy --dump-section ".initrd=$MODULES_CPIO" "$UKI_EFI" "$OBJCOPY_TRASH" 2>/dev/null || true
                    rm -f "$OBJCOPY_TRASH"
                    if [ -s "$MODULES_CPIO" ]; then
                        # Concatenate: base initramfs + kernel modules cpio.gz
                        # + the tiny repart drop-in cpio.gz (if produced)
                        # + the marathon plymouth-theme overlay cpio.gz.
                        # Linux kernel handles concatenated initramfs natively
                        # — each piece can be independently compressed and
                        # unpacks in order, with later entries shadowing
                        # earlier ones. Plymouth-overlay goes LAST so its
                        # plymouthd.defaults wins over the pmaports default.
                        #
                        # Gzip modules to a real temp file first (process
                        # substitution `<(gzip -c ...)` can't be deferred
                        # through a bash-array — FD closes the moment the
                        # subshell exits).
                        MODULES_CPIO_GZ=$(mktemp --suffix=.cpio.gz)
                        gzip -c "$MODULES_CPIO" > "$MODULES_CPIO_GZ"
                        STITCH_LABEL="base ($(stat -c%s "$BASE_INITRD") B) + modules ($(stat -c%s "$MODULES_CPIO") B raw)"
                        cp "$BASE_INITRD" "$STITCHED"
                        cat "$MODULES_CPIO_GZ" >> "$STITCHED"
                        if [ -n "${REPART_FIX_CPIO:-}" ] && [ -s "$REPART_FIX_CPIO" ]; then
                            cat "$REPART_FIX_CPIO" >> "$STITCHED"
                            STITCH_LABEL+=" + repart-fix ($(stat -c%s "$REPART_FIX_CPIO") B)"
                        fi
                        if [ -n "${PLYMOUTH_FIX_CPIO:-}" ] && [ -s "$PLYMOUTH_FIX_CPIO" ]; then
                            cat "$PLYMOUTH_FIX_CPIO" >> "$STITCHED"
                            STITCH_LABEL+=" + plymouth-marathon ($(stat -c%s "$PLYMOUTH_FIX_CPIO") B)"
                        fi
                        echo "==> stitched $STITCH_LABEL -> $(stat -c%s "$STITCHED") B"
                        rm -f "$MODULES_CPIO_GZ"
                    else
                        echo "warn: could not extract .initrd from $UKI_EFI; promoting base initrd alone (dm-verity will fail)" >&2
                        cp "$BASE_INITRD" "$STITCHED"
                    fi
                    rm -f "$MODULES_CPIO" "${REPART_FIX_CPIO:-}" "${PLYMOUTH_FIX_CPIO:-}"
                elif mdir -i "$ESP_AT" "::$MARATHON_TARGET_DEVICE/initrd" >/dev/null 2>&1; then
                    # Fallback: promote the in-ESP per-device initrd. Same
                    # missing-modules bug as before but at least something.
                    mcopy -n -i "$ESP_AT" "::$MARATHON_TARGET_DEVICE/initrd" "$STITCHED"
                    echo "warn: stitching skipped (no UKI?); kernel modules will not be in initramfs" >&2
                else
                    echo "warn: no base initrd available — Pi firmware will fail to load initramfs" >&2
                    rm -f "$STITCHED"; STITCHED=""
                fi

                if [ -n "${STITCHED:-}" ] && [ -f "$STITCHED" ]; then
                    # Replace existing initramfs-rpi if present, then write.
                    mdel -i "$ESP_AT" ::initramfs-rpi 2>/dev/null || true
                    mcopy -n -i "$ESP_AT" "$STITCHED" '::initramfs-rpi'
                    rm -f "$STITCHED"
                    INITRD_SIZE=$(mdir -i "$ESP_AT" '::initramfs-rpi' 2>/dev/null \
                        | awk '/initramfs-rpi/ {print $(NF-1); exit}')
                    echo "==> wrote /initramfs-rpi to ESP ($INITRD_SIZE bytes)"

                    # Rewrite cmdline.txt with the bits the Pi-firmware boot
                    # chain needs to actually reach Marathon. Two findings
                    # from QEMU validation (commit history for details):
                    #
                    # 1. duranium's mount-subpartitions.service is OP6-only
                    #    (it parses the LoaderDevicePartUUID EFI variable
                    #    set by systemd-boot, which Pi firmware doesn't
                    #    provide). Without masking, the service fails and
                    #    OnFailure=emergency.target stops the boot.
                    #
                    # 2. systemd-veritysetup-generator needs an explicit
                    #    usrhash= on cmdline when there's no
                    #    LoaderDevicePartUUID — otherwise it can't locate
                    #    the verity pair on disk. The hash is the two
                    #    discoverable-partition UUIDs concatenated, per
                    #    the discoverable-partitions spec.
                    VTY_UUID=$(sfdisk -d "$LATEST_IMG" \
                        | grep -iE 'usr-verity|6E11A4E7-FBCA-4DED' \
                        | sed -E 's/.*uuid=([0-9a-fA-F-]+).*/\1/' \
                        | tr '[:upper:]' '[:lower:]' | tr -d '-')
                    USR_UUID=$(sfdisk -d "$LATEST_IMG" \
                        | grep -iE 'B0E01050-EE5F-4390-949A-9101B17104E9' \
                        | sed -E 's/.*uuid=([0-9a-fA-F-]+).*/\1/' \
                        | tr '[:upper:]' '[:lower:]' | tr -d '-')
                    if [ -n "$VTY_UUID" ] && [ -n "$USR_UUID" ]; then
                        # Discoverable Partitions Spec encoding:
                        #   first  16 bytes of roothash → DATA partition's PartUUID
                        #   second 16 bytes of roothash → VERITY (hash) partition's PartUUID
                        # systemd-veritysetup-generator parses usrhash= and treats
                        # the first half as data, second as hash. Empirically
                        # verified via veritysetup verify against the source files.
                        # (Diagnosed 2026-05-20 after an on-hardware boot hung in
                        # initramfs waiting for /dev/mapper/usr because we had this
                        # backwards.)
                        USRHASH="${USR_UUID}${VTY_UUID}"
                        # consoleblank=0 stops the kernel from blanking the
                        # framebuffer console after 10 min idle. Marathon's
                        # DisplayPolicyController already manages screen-off
                        # via KMS DPMS, but the kernel's tty1 blanker fights
                        # it and can leave the panel powered-down even when
                        # the shell wants it on (reported on Hackberry CM5
                        # 2026-05-20).
                        # quiet+splash hand the framebuffer to plymouth so
                        # the Marathon boot logo replaces the kernel-log
                        # scroll. plymouth.ignore-serial-consoles leaves
                        # the serial console available for debug while
                        # plymouth still owns the tty1 framebuffer. The
                        # theme is selected by /usr/share/plymouth/
                        # plymouthd.defaults (shipped by marathon-
                        # plymouth-theme apk, which overrides plymouth's
                        # own copy via apk replaces=plymouth) — there is
                        # NO plymouth.splash= cmdline arg, plymouth
                        # never reads such a thing.
                        CMDLINE="console=tty1 console=serial0,115200 rw quiet splash plymouth.ignore-serial-consoles consoleblank=0 rd.systemd.mask=mount-subpartitions.service systemd.mask=mount-subpartitions.service rd.systemd.mask=systemd-cryptsetup@pmOS_root.service systemd.mask=systemd-cryptsetup@pmOS_root.service usrhash=${USRHASH}"
                        TMP_CMDLINE=$(mktemp --suffix=.cmdline.txt)
                        printf '%s\n' "$CMDLINE" > "$TMP_CMDLINE"
                        mdel -i "$ESP_AT" ::cmdline.txt 2>/dev/null || true
                        mcopy -n -i "$ESP_AT" "$TMP_CMDLINE" '::cmdline.txt'
                        rm -f "$TMP_CMDLINE"
                        echo "==> wrote /cmdline.txt with usrhash=${USRHASH:0:16}…"
                    else
                        echo "warn: could not extract verity partition UUIDs from $LATEST_IMG; cmdline.txt unchanged (verity will not compose)" >&2
                    fi
                else
                    echo "warn: no $MARATHON_TARGET_DEVICE/initrd in ESP — Pi firmware will fail to load initramfs" >&2
                fi
            fi
        fi
        ;;
    oneplus-enchilada)
        # Duranium installs to a GPT inside the OP6's `userdata`
        # partition. The Android `boot` partition gets a separate
        # one-time-flash bootimg containing u-boot + initramfs +
        # EFI-loader. boot-deploy ran during the rootfs bake (the
        # device aport depends on mkbootimg + systemd-boot +
        # deviceinfo_generate_bootimg=true) and dropped boot.img-<kver>
        # under /boot/, which mkosi.repart's CopyFiles=/boot:/ landed
        # at the ESP root. Extract it next to the .raw so
        # flash-oneplus6.sh can pick it up without slicing the GPT
        # image at flash time.
        ESP_RAW=$(ls -1t "$OUT_DIR_GLOB"/${IMAGE_DEVICE}_marathon_edge_*.esp.raw 2>/dev/null | head -1 || true)
        if [ -n "$ESP_RAW" ]; then
            if command -v mcopy >/dev/null; then
                BOOT_IMG="$OUT_DIR_GLOB/boot.img"
                # mcopy needs a target path that exists; -n overwrites.
                if mcopy -n -i "$ESP_RAW" ::boot.img-\* "$BOOT_IMG" 2>/dev/null; then
                    echo "==> extracted boot.img from $(basename "$ESP_RAW") to $BOOT_IMG"
                else
                    echo "warn: no boot.img-* in $(basename "$ESP_RAW"); flash-oneplus6.sh will need BOOT_IMG= set" >&2
                    rm -f "$BOOT_IMG"
                fi
            else
                echo "warn: mtools/mcopy not installed; cannot extract boot.img from ESP" >&2
                echo "      install with: apt install mtools  |  dnf install mtools" >&2
            fi
        else
            echo "warn: no *.esp.raw split artifact found (mkosi SplitArtifacts disabled?); cannot extract boot.img" >&2
        fi
        ;;
esac

# --boot / --verify only make sense for the QEMU target. Real
# devices need flashing — see scripts/flash/flash-<device>.sh.
if [ "$MARATHON_TARGET_DEVICE" != "qemu-aarch64" ]; then
    if [ "$BOOT" -eq 1 ] || [ "$VERIFY" -eq 1 ]; then
        echo "==> --boot/--verify are QEMU-only. Image is at:" >&2
        echo "    $LATEST_IMG" >&2
        echo "    Flash to hardware via scripts/flash/flash-$MARATHON_TARGET_DEVICE.sh" >&2
        exit 0
    fi
    echo "==> done. Flash to hardware:"
    echo "    scripts/flash/flash-$MARATHON_TARGET_DEVICE.sh ... $LATEST_IMG"
    exit 0
fi

if [ "$VERIFY" -eq 1 ]; then
    echo "==> stage 5: boot + verify"
    bash "$LIB/boot-and-verify-mail.sh"
elif [ "$BOOT" -eq 1 ]; then
    echo "==> stage 5: boot (Ctrl-C in this terminal stops QEMU)"
    exec bash "$LIB/boot-image.sh"
else
    echo "==> done. Boot with:"
    echo "    $0 --boot       (interactive shell window — GTK or VNC depending on host display)"
    echo "    $0 --verify     (headless boot + Mail verification harness)"
    echo "    $0 --boot-only  (skip rebuild, just launch QEMU again)"
fi
