#!/usr/bin/env bash
# Run a command in the privileged Fedora 44 container that CI builds
# packages and images in (mkosi's default Debian tools tree is broken on
# arm64; reports/CI image builds on GitHub Actions.md).
#
#   in-fedora.sh 'bash scripts/build-jolla-jp2601-image.sh --bump'
#
# The checkout is /src (the working directory), the build tree /mb
# (MARATHON_BUILD_DIR), and the apks in $CI_APKS_DIR, if set, /apks.
# MARATHON_DEV_SSH_KEY is empty unless set (image.yml's dev_ssh_key, a
# developer image): CI images go to other people.
# The builders' work trees are on the runner's disk, not the container's
# overlay root, which refuses the whiteouts Deckard's tests make.
set -euo pipefail
: "${RUNNER_TEMP:?run under GitHub Actions}"
mkdir -p "$RUNNER_TEMP/mb" "$RUNNER_TEMP/vartmp"
args=()
[ -z "${CI_APKS_DIR:-}" ] || args+=(-v "$CI_APKS_DIR:/apks")
for v in MARATHON_ONLY_PACKAGES MARATHON_LAYERS MARATHON_CCACHE_DIR MARATHON_APK_WORK_DIR MARATHON_DEFAULT_GOOGLE_CLIENT_ID \
    MARATHON_DEFAULT_MICROSOFT_CLIENT_ID; do
    [ -z "${!v:-}" ] || args+=(-e "$v=${!v}")
done
exec sudo podman run --rm --privileged --network host \
    -v /dev:/dev -v "$PWD:/src" -v "$RUNNER_TEMP/mb:/mb" -v "$RUNNER_TEMP/vartmp:/var/tmp" \
    "${args[@]}" -e MARATHON_BUILD_DIR=/mb -e "MARATHON_DEV_SSH_KEY=${MARATHON_DEV_SSH_KEY:-}" -w /src \
    -e DECKARD_BUILD_DIR=/mb/work -e PILOT_BUILD_DIR=/mb/work -e PACIFIC_BUILD_DIR=/mb/work \
    registry.fedoraproject.org/fedora:44 bash -euc '
        dnf -y -q install git python3 podman fuse-overlayfs zstd mtools \
            dosfstools e2fsprogs util-linux binutils qemu-img sshpass \
            systemd-ukify erofs-utils gnupg2 apk-tools android-tools \
            qemu-system-aarch64 edk2-aarch64 rsync cpio xz openssl file \
            which curl patch make sudo distribution-gpg-keys \
            bubblewrap systemd-container squashfs-tools bc veritysetup >/dev/null
        git config --global --add safe.directory "*"
        # Nested containers use the host network: their bridge reached no mirror.
        mkdir -p /etc/containers/containers.conf.d
        # abuild 3.19.0_rc1 removes /tmp before abuild-sign runs ("mktemp: : No such file").
        printf "[containers]\nnetns = \"host\"\nenv = [\"TMPDIR=/root\"]\n" > /etc/containers/containers.conf.d/50-ci.conf
        '"$1"
