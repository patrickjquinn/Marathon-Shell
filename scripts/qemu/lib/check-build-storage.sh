#!/usr/bin/env bash
# Refuse to build on a USB or removable disk (an SD card, a USB stick): an
# image build writes tens of GB of small files and takes hours there, and
# wears the card out. Checked: the build tree, mkosi's workspace and cache
# (under XDG_CACHE_HOME), and the apk work directory. Output directories,
# where only finished images land, may be anywhere.
#
#   check-build-storage.sh DIR...
#
# A directory whose disk can't be told (a container without /sys/block)
# passes.
set -euo pipefail

disk_of() {
    local src dev parent
    src=$(df --output=source "$1" | tail -1)
    [ -b "$src" ] || return 1
    dev=$(basename "$(realpath "$src")")
    # Walk up partitions, loop and dm devices to the whole disk.
    while parent=$(lsblk -ndo PKNAME "/dev/$dev" 2> /dev/null) && [ -n "$parent" ]; do
        dev=$parent
    done
    echo "$dev"
}

fail=0
for dir in "$@"; do
    mkdir -p "$dir"
    disk=$(disk_of "$dir") || continue
    tran=$(lsblk -ndo TRAN "/dev/$disk" 2> /dev/null | tr -d ' ')
    removable=$(cat "/sys/block/$disk/removable" 2> /dev/null || echo 0)
    if [ "$tran" = usb ] || [ "$removable" = 1 ]; then
        echo "error: $dir is on /dev/$disk (${tran:-removable}); build on an internal disk" >&2
        fail=1
    fi
done
exit $fail
