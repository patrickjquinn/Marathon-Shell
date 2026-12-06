#!/bin/sh
# Build keel-silica/ for this host's Qt 6 (as the keel-silica package does,
# without tests), then run a command with KEEL_QML set to its qml dir:
#
#   scripts/keel-host.sh sh apps/camera/tests/run.sh
#
# KEEL_HOST_BUILD is the build tree (default build/keel-host); point it and
# CARGO_HOME at a tmpfs when the disk is short. Rebuilds only what changed.
set -eu
src=$(cd "$(dirname "$0")/.." && pwd)
build=${KEEL_HOST_BUILD:-$src/build/keel-host}
if [ ! -f "$build/build.ninja" ]; then
	cmake -S "$src/keel-silica" -B "$build" -G Ninja \
		-DCMAKE_BUILD_TYPE=Release \
		-DBUILD_TESTING=OFF \
		-DKEEL_BUILD_BOOSTER=OFF \
		-DKEEL_PLATFORM_WEBVIEW=OFF \
		-DKEEL_PLATFORM_SECRETS=OFF \
		-DKEEL_PLATFORM_ACCOUNTS=OFF \
		-DKEEL_PLATFORM_SAILFISH_ACCOUNTS=OFF >&2
fi
cmake --build "$build" >&2
export KEEL_QML="$build/qml"
[ $# -eq 0 ] && echo "$KEEL_QML" && exit 0
exec "$@"
