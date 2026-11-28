#!/bin/sh
# Build the out-of-tree module dir $1 against the phone's config (r24 source).
export CCACHE_DISABLE=1 PATH=/usr/local/bin:/usr/bin
cd "$1" && exec flock /home/patrickquinn/q25-build/.heavy-build.lock nice make -C /home/patrickquinn/q25-build/isp-ksrc O=/home/patrickquinn/q25-build/isp-kobj ARCH=arm64 LLVM=1 LOCALVERSION= KBUILD_MODPOST_WARN=1 M="$1" -j4 "${@:-modules}" 2>&1 | grep -vE '^make|^  (CC|LD|MODPOST|AR) '
