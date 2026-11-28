#!/bin/bash
# Build linux-mt6858 from the ISP kernel worktree into ~/q25-build/isp-pkgs.
set -euo pipefail
cd /home/patrickquinn/q25-build/wt-isp
export MARATHON_IMAGE_DIR=$PWD/packaging MARATHON_APK_WORK_DIR=/home/patrickquinn/q25-build/isp-apkwork \
	DURANIUM_DIR=/home/patrickquinn/q25-build/jolla/mb/duranium MKOSI_PKG_DIR=/home/patrickquinn/q25-build/isp-pkgs \
	JOBS=6 APORT=linux-mt6858 NO_DEPS=1
exec flock /home/patrickquinn/q25-build/.heavy-build.lock nice bash scripts/qemu/lib/build-aport-apk.sh
