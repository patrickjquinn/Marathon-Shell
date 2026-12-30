#!/usr/bin/env bash
# Make a userdata carrier image from a root image: a nested GPT with the
# storage's sector size, as the phone's chain-loaded U-Boot and initramfs
# expect: 4 KiB on UFS, 512 bytes on eMMC (carrier.conf's CARRIER_SECTOR_SIZE).
#
#   carrier-userdata-image.sh ROOT.ext4 OUT.img
#   carrier-userdata-image.sh SYSTEM.erofs DEVICE.erofs OUT.img
#
#   p1  pmOS_boot  FAT32 ESP: systemd-boot, the kernel, initramfs and DTB
#                  from ROOT's /boot, and one loader entry
#   p2  pmOS_root  ext4 carrier holding ROOT as
#                  /var/lib/marathon/images/<ROOT name>.ext4
#
# The device's part comes from ROOT's /usr/share/marathon/carrier.conf,
# which build-image.sh writes from the manifest's boot.carrier: the board
# DTB, the kernel command-line file, and the carrier's name, which names
# the kernel argument <name>.rootfs_file= the initramfs hook boots by.
#
# With a system image and a device layer (docs/design/SYSTEM_DEVICE_SPLIT.md)
# the carrier holds both and an empty state directory for the pair, the
# boot files come from the device layer, and the entry names both with
# their verity hashes.
#
# OUT is an Android sparse image for `fastboot flash userdata`. The carrier
# is just big enough for ROOT; the initramfs grows it into the rest of
# userdata on first boot.
#
# Env: PODMAN, where the host's mke2fs is 1.47.3 (default podman)
set -euo pipefail

USAGE="usage: carrier-userdata-image.sh ROOT.ext4 OUT.img | SYSTEM.erofs DEVICE.erofs OUT.img"
DEVICE=
if [ $# -eq 3 ]; then
    DEVICE=$(realpath "$2")
    set -- "$1" "$3"
fi
ROOT=$(realpath "${1:?$USAGE}")
OUT=$(realpath -m "${2:?$USAGE}")

# mke2fs 1.47.3's -d stops with "Ext2 file too big" on an 8 GiB root whose
# data runs to its end; 1.47.4 copies it. Alpine's does: run there, with
# ROOT and OUT under one mount so the carrier can hard-link ROOT.
if [ "$(mke2fs -V 2>&1 | sed -n 's/^mke2fs \([0-9.]*\).*/\1/p')" = 1.47.3 ]; then
    if [ -n "${MARATHON_CARRIER_CONTAINER:-}" ]; then
        echo "error: mke2fs 1.47.3 cannot copy the root into the carrier; use e2fsprogs 1.47.4 or later" >&2
        exit 1
    fi
    common=$(dirname "$OUT")
    while [ "${ROOT#"$common"/}" = "$ROOT" ] || { [ -n "$DEVICE" ] && [ "${DEVICE#"$common"/}" = "$DEVICE" ]; }; do
        common=$(dirname "$common")
    done
    [ "$common" != / ] || { echo "error: $ROOT and $OUT share no directory to mount" >&2; exit 1; }
    mkdir -p "$(dirname "$OUT")"
    args=("${ROOT#"$common"/}" "${OUT#"$common"/}")
    [ -z "$DEVICE" ] || args=("${ROOT#"$common"/}" "${DEVICE#"$common"/}" "${OUT#"$common"/}")
    # shellcheck disable=SC2016
    exec "${PODMAN:-podman}" run --rm --security-opt label=disable -e MARATHON_CARRIER_CONTAINER=1 \
        -v "$common:/c" -v "$(dirname "$(realpath "$0")"):/s:ro" docker.io/library/alpine:edge sh -euc '
apk add -q bash coreutils e2fsprogs e2fsprogs-extra dosfstools mtools sfdisk android-tools erofs-utils
for a; do set -- "$@" "/c/$a"; shift; done
bash /s/carrier-userdata-image.sh "$@"' sh "${args[@]}"
fi

IMAGES=/var/lib/marathon/images
STATE=
if [ -n "$DEVICE" ]; then
    FILES=("$ROOT" "$DEVICE")
    NAME=$(basename "$ROOT" .erofs)
    NAME=${NAME##*_}_$(basename "$DEVICE" .erofs | sed 's/.*_//')
    STATE=/var/lib/marathon/state/$NAME
else
    FILES=("$ROOT")
    NAME=$(basename "$ROOT" .ext4)
fi
for f in "${FILES[@]}"; do
    case $(basename "$f") in *[!A-Za-z0-9._-]* | .*) echo "error: $f: name must be [A-Za-z0-9._-]" >&2; exit 1 ;; esac
done
# In 4 KiB blocks, whatever the sector size.
BLOCK=4096
ESP_START=2048
ESP_BLOCKS=60416
CARRIER_START=$((ESP_START + ESP_BLOCKS))
GPT_TAIL=256

WORK=$(mktemp -d -p "$(dirname "$ROOT")" .carrier-userdata.XXXXXX)
trap 'rm -rf "$WORK"' EXIT

# Files from ROOT, as its packages installed them: the device's from the
# device layer.
take() {
    local from=${3:-${DEVICE:-$ROOT}}
    if [ -n "$DEVICE" ]; then
        dump.erofs --cat --path="$1" "$from" > "$WORK/$2" 2> /dev/null || true
    else
        debugfs -R "dump $1 $WORK/$2" "$from" 2> /dev/null
    fi
    [ -s "$WORK/$2" ] || { echo "error: $from has no $1" >&2; exit 1; }
}
# Field $2 of layer image $1's trailer (scripts/layers/marathon-layer).
trailer() {
    local blocks
    blocks=$(od -An -tu4 -j1060 -N4 "$1" | tr -d ' ')
    dd if="$1" bs=4096 skip="$blocks" count=1 2> /dev/null | tr -d '\000' | sed -n "s/^$2=//p"
}
take /usr/share/marathon/carrier.conf carrier.conf
conf() { sed -n "s/^$1=//p" "$WORK/carrier.conf" | tail -n 1; }
CARRIER=$(conf CARRIER_NAME)
DTB=$(conf CARRIER_DTB)
CMDLINE_FILE=$(conf CARRIER_CMDLINE)
SECTOR=$(conf CARRIER_SECTOR_SIZE)
SECTOR=${SECTOR:-$BLOCK}
case $CARRIER in *[!a-z0-9]* | '') echo "error: carrier.conf: CARRIER_NAME must be [a-z0-9]+" >&2; exit 1 ;; esac
case $DTB in *..* | /* | *[!A-Za-z0-9._/-]* | '') echo "error: carrier.conf: bad CARRIER_DTB '$DTB'" >&2; exit 1 ;; esac
case $SECTOR in 512 | 4096) ;; *) echo "error: carrier.conf: bad CARRIER_SECTOR_SIZE '$SECTOR'" >&2; exit 1 ;; esac
case $CMDLINE_FILE in /usr/lib/kernel-cmdline.d/*.conf) ;; *) echo "error: carrier.conf: bad CARRIER_CMDLINE '$CMDLINE_FILE'" >&2; exit 1 ;; esac
take /boot/linux.efi linux.efi
take /boot/initramfs initramfs
take "/boot/dtbs/$DTB" board.dtb
take /usr/lib/systemd/boot/efi/systemd-bootaa64.efi BOOTAA64.EFI "$ROOT"
take "$CMDLINE_FILE" cmdline.conf
CMDLINE=$(sed 's/#.*//' "$WORK/cmdline.conf" | xargs)
# The carrier boot as the Q25 proved it: the root keeps its own /etc
# rather than the base confext, and is a loop file, not a GPT partition.
for o in pmos_rootfsopts=defaults systemd.gpt_auto=0 systemd.confext=0 systemd.sysext=0; do
    case " $CMDLINE " in *" $o "*) ;; *) CMDLINE="$CMDLINE $o" ;; esac
done

ROOT_UUID=$(cat /proc/sys/kernel/random/uuid)
BOOT_ID=$(od -An -N4 -tx4 /dev/urandom | tr -d ' ' | tr a-f A-F)
BOOT_UUID=${BOOT_ID%????}-${BOOT_ID#????}

ESP=$WORK/esp.img
truncate -s $((ESP_BLOCKS * BLOCK)) "$ESP"
# FAT32 with 4 KiB sectors has fewer clusters than mkfs.fat suggests; it
# is what the phone was installed with.
mkfs.vfat -F 32 -S "$SECTOR" -n pmOS_boot -i "$BOOT_ID" "$ESP" > /dev/null 2>&1
ENTRY=marathon-$CARRIER-$NAME.conf
ROOT_ARGS="$CARRIER.rootfs_file=$IMAGES/$NAME.ext4"
if [ -n "$DEVICE" ]; then
    ROOT_ARGS=
    for l in system:"$ROOT" device:"$DEVICE"; do
        f=${l#*:}
        [ "$(trailer "$f" KIND)" = "${l%%:*}" ] || { echo "error: $f is no ${l%%:*} layer image" >&2; exit 1; }
        ROOT_ARGS="$ROOT_ARGS $CARRIER.${l%%:*}=$IMAGES/$(basename "$f")"
        ROOT_ARGS="$ROOT_ARGS $CARRIER.${l%%:*}_hash=$(trailer "$f" ROOT_HASH):$(trailer "$f" HASH_OFFSET)"
    done
    ROOT_ARGS="${ROOT_ARGS# } $CARRIER.state=$STATE"
fi
cat > "$WORK/$ENTRY" << EOF
title Marathon
linux /linux.efi
initrd /initramfs
devicetree /dtbs/$DTB
options $CMDLINE pmos_boot_uuid=$BOOT_UUID pmos_root_uuid=$ROOT_UUID $ROOT_ARGS
EOF
echo "default $ENTRY" > "$WORK/loader.conf"
DTB_DIRS=()
d=/dtbs
IFS=/ read -ra parts <<< "$(dirname "$DTB")"
for p in "${parts[@]}"; do [ "$p" = . ] || { d=$d/$p; DTB_DIRS+=("::$d"); }; done
mmd -i "$ESP" ::/EFI ::/EFI/BOOT ::/dtbs "${DTB_DIRS[@]}" ::/loader ::/loader/entries
mcopy -i "$ESP" "$WORK/BOOTAA64.EFI" ::/EFI/BOOT/BOOTAA64.EFI
mcopy -i "$ESP" "$WORK/linux.efi" "$WORK/initramfs" ::/
mcopy -i "$ESP" "$WORK/board.dtb" "::/dtbs/$DTB"
mcopy -i "$ESP" "$WORK/loader.conf" ::/loader/loader.conf
mcopy -i "$ESP" "$WORK/$ENTRY" ::/loader/entries/

# The initramfs mounts the carrier as pmOS's root first, so it needs an
# os-release; the ESP is mounted on its /boot before the file root.
TREE=$WORK/carrier
mkdir -p "$TREE$IMAGES" "$TREE/boot" "$TREE/usr/lib"
printf 'NAME="Marathon %s carrier"\nID=marathon-%s-carrier\n' "${CARRIER^^}" "$CARRIER" > "$TREE/usr/lib/os-release"
chmod 700 "$TREE/var/lib/marathon" "$TREE$IMAGES"
OWNED=(/boot /usr /usr/lib /usr/lib/os-release /var /var/lib /var/lib/marathon "$IMAGES")
if [ -n "$DEVICE" ]; then
    mkdir -p "$TREE$STATE/upper" "$TREE$STATE/work"
    chmod 700 "$TREE/var/lib/marathon/state"
    OWNED+=(/var/lib/marathon/state "$STATE" "$STATE/upper" "$STATE/work")
fi
# Where each of FILES lives on the carrier.
dest() { if [ -n "$DEVICE" ]; then echo "$IMAGES/$(basename "$1")"; else echo "$IMAGES/$NAME.ext4"; fi; }
BYTES=0
for f in "${FILES[@]}"; do
    ln "$f" "$TREE$(dest "$f")" 2> /dev/null || cp --sparse=always "$f" "$TREE$(dest "$f")"
    OWNED+=("$(dest "$f")")
    BYTES=$((BYTES + $(stat -c %s "$f")))
done
CARRIER_BLOCKS=$(((BYTES + (256 << 20)) / BLOCK))

DISK=$WORK/userdata.img
truncate -s $(((CARRIER_START + CARRIER_BLOCKS + GPT_TAIL) * BLOCK)) "$DISK"
N=$((BLOCK / SECTOR))
sfdisk -q --sector-size "$SECTOR" "$DISK" << EOF
label: gpt
start=$((ESP_START * N)), size=$((ESP_BLOCKS * N)), type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name=primary
start=$((CARRIER_START * N)), size=$((CARRIER_BLOCKS * N)), type=B921B045-1DF0-41C3-AF44-4C6F280D3FAE, name=primary
EOF
dd if="$ESP" of="$DISK" bs=$BLOCK seek=$ESP_START conv=notrunc,sparse status=none
OFFSET=$((CARRIER_START * BLOCK))
mke2fs -q -t ext4 -b $BLOCK -L pmOS_root -U "$ROOT_UUID" -E offset=$OFFSET,root_owner=0:0 \
    -d "$TREE" "$DISK" $CARRIER_BLOCKS
# mke2fs -d keeps the builder's ownership, and the root file may be a
# hard link to ROOT.
for p in "${OWNED[@]}"; do
    printf 'sif %s uid 0\nsif %s gid 0\n' "$p" "$p"
done | debugfs -w -f - "$DISK?offset=$OFFSET" > /dev/null 2>&1
for f in "${FILES[@]}"; do
    debugfs -w -R "sif $(dest "$f") mode 0100600" "$DISK?offset=$OFFSET" > /dev/null 2>&1
done
e2fsck -fn "$DISK?offset=$OFFSET" > /dev/null 2>&1 || { echo "error: the carrier fails e2fsck" >&2; exit 1; }
# e2fsck sees the carrier's metadata only: a disk that filled during the
# copy left holes in the root file, and the phone could not run its init.
for f in "${FILES[@]}"; do
    debugfs -R "cat $(dest "$f")" "$DISK?offset=$OFFSET" 2> /dev/null | cmp -s - "$f" ||
        { echo "error: $(dest "$f") on the carrier differs from $f" >&2; exit 1; }
done
img2simg "$DISK" "$OUT" $BLOCK
echo "==> $OUT ($NAME, pmos_boot_uuid=$BOOT_UUID pmos_root_uuid=$ROOT_UUID)"
