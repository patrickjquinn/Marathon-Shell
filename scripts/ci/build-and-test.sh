#!/bin/sh
# Build and test the shell inside alpine:edge, the base the marathon-shell
# apk is built on. .github/workflows/ci.yml runs this; to reproduce locally:
#
#   podman run --rm -v "$PWD:/src:ro" docker.io/library/alpine:edge /src/scripts/ci/build-and-test.sh
set -eu

apk add --no-cache \
	build-base cmake samurai pkgconf git python3 py3-jsonschema cargo rust-clippy rustfmt \
	qt6-qtbase-dev qt6-qtdeclarative-dev qt6-qtwayland-dev qt6-qtwebengine-dev \
	qt6-qtwebchannel-dev qt6-qtmultimedia-dev qt6-qtsensors-dev qt6-qtsvg-dev qt6-qttools-dev \
	qt6-qtlocation-dev qt6-qtpositioning-dev qt6-qtspeech-dev qt6-qtwebsockets-dev \
	hunspell-dev hunspell-en-us pulseaudio-dev pipewire-dev wayland-dev wayland-protocols \
	mesa-dev libdrm-dev dbus dbus-dev eudev-dev libinput-dev linux-pam-dev sqlite-dev \
	rpm findutils coreutils cryptsetup pipewire wireplumber pipewire-tools zstd e2fsprogs \
	e2fsprogs-extra dosfstools mtools sfdisk blkid android-tools sccache \
	qt6-qtbase-private-dev qt6-qtdeclarative-private-dev mlite-dev dconf-dev font-noto

# ci.yml mounts a cache kept between runs at /cache, and Keel's qml dir for
# this keel-silica/ and Qt at /keel/qml; without them the build starts cold.
mkdir -p /cache/sccache /cache/cargo /keel

# The image ships our qt6-qtdeclarative (packaging/packages/), whose
# libQt6Qml runs AOT-compiled QML that Alpine's does not run right; the QML
# suites run against the same library, built once per aport into /cache.
aport=/src/packaging/packages/qt6-qtdeclarative
qtver=$(set +u; . $aport/APKBUILD; echo "$pkgver")
if apk list -I qt6-qtdeclarative 2>/dev/null | grep -q "^qt6-qtdeclarative-$qtver-r"; then
	lib=/cache/qtdeclarative/$(cat $aport/* | sha256sum | cut -c1-16)/libQt6Qml.so.$qtver
	if [ ! -f "$lib" ]; then
		apk add --no-cache -q qt6-qtshadertools-dev qt6-qtlanguageserver-dev lttng-ust-dev perl vulkan-headers
		src=qtdeclarative-everywhere-src-$qtver
		wget -q -P /tmp "https://download.qt.io/official_releases/qt/${qtver%.*}/$qtver/submodules/$src.tar.xz"
		(set +u; . $aport/APKBUILD; echo "$sha512sums") | grep " $src.tar.xz" | sed "s|  |  /tmp/|" | sha512sum -c -
		tar -xJf /tmp/$src.tar.xz -C /tmp
		for p in $aport/*.patch; do patch -d /tmp/$src -p1 -s < "$p"; done
		PATH="$PATH:/usr/lib/qt6/bin" cmake -S /tmp/$src -B /tmp/qtdeclarative -G Ninja \
			-DCMAKE_BUILD_TYPE=Release -DQT_BUILD_TESTS=OFF -DQT_BUILD_EXAMPLES=OFF >/dev/null
		cmake --build /tmp/qtdeclarative --target Qml >/dev/null
		mkdir -p "${lib%/*}"
		cp /tmp/qtdeclarative/lib/libQt6Qml.so.$qtver "$lib"
		rm -rf /tmp/$src /tmp/$src.tar.xz /tmp/qtdeclarative
	fi
	cp "$lib" /usr/lib/libQt6Qml.so.$qtver
else
	echo "::warning::Alpine's qt6-qtdeclarative is no longer $qtver: rebase or drop packaging/packages/qt6-qtdeclarative"
fi

# Tests that check file permissions pass trivially as root, so build and test
# as an ordinary user from a private copy of the tree.
adduser -D ci
chown -R ci:ci /cache /keel
cp -a /src /home/ci/src
chown -R ci:ci /home/ci/src

exec su ci -c 'set -eu
cd /home/ci/src
export LANG=C
# The QML suites find qmltestrunner through qtpaths6, which Alpine keeps here.
export PATH="$PATH:/usr/lib/qt6/bin"
export QT_QPA_PLATFORM=offscreen
# The Docker seccomp profile denies the user namespace that the Chromium
# sandbox needs, so WebEngineView in the email suite crashes without this.
export QTWEBENGINE_DISABLE_SANDBOX=1
export MARATHON_TEST_STRICT=1
# A compiled QML file whose lookups do not match the types it runs against
# stops the test, instead of running as bytecode unnoticed.
export QV4_FAIL_ON_INVALID_AOT=1
export SCCACHE_DIR=/cache/sccache SCCACHE_CACHE_SIZE=4G RUSTC_WRAPPER=sccache CARGO_HOME=/cache/cargo
cargo fmt --manifest-path crates/Cargo.toml --all -- --check
[ -f /keel/qml/Sailfish/Silica/qmldir ] || KEEL_HOST_BUILD=/keel \
	CMAKE_C_COMPILER_LAUNCHER=sccache CMAKE_CXX_COMPILER_LAUNCHER=sccache sh scripts/keel-host.sh
export KEEL_QML=/keel/qml
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Debug -DBUILD_TESTING=ON \
	-DCMAKE_C_COMPILER_LAUNCHER=sccache -DCMAKE_CXX_COMPILER_LAUNCHER=sccache
cmake --build build
# How much of the QML of each module qmlcachegen compiled to C++.
cmake --build build --target all_aotstats >/dev/null
grep -E "^Module .*: [0-9]|^Total" build/.rcc/qmlcache/all_aotstats.txt
ctest --test-dir build --output-on-failure
# ctest shows no output for a suite that passes, so print the totals of each.
awk "/^[0-9]+\/[0-9]+ Test: /{t=\$3} /^Totals:/{print t \": \" \$0}" build/Testing/Temporary/LastTest.log
# ctest ran tests/ui under C; dates and times read differently under en_US.
LANG=en_US.UTF-8 sh tests/ui/run.sh
sh scripts/ci/count-skips.sh build/Testing/Temporary/LastTest.log tests/expected-skips.txt
cargo clippy --manifest-path crates/Cargo.toml --workspace --all-targets --locked -- -D warnings
sccache --show-stats'
