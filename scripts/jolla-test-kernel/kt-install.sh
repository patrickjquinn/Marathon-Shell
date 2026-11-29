#!/bin/sh
# kt-install.sh NAME DIR "TITLE" "EXTRA OPTIONS": a counted (+1) test entry for
# the kernel in DIR (linux.efi, dtb, modules.tgz, sums); r19 stays daily.
set -eu
N=$1 D=$2 T=$3 X=${4:-}
K=7.4.0-rc4-mt6858
M=/usr/lib/modules
cd $D; sha256sum -c sums
tree=$(tar -xzOf modules.tgz $K/.tree-name)
if [ ! -e $M/$K.$tree ] && [ "$(cat $M/$K/.tree-name 2>/dev/null)" != "$tree" ]; then
	rm -rf m; mkdir m; tar -xzf modules.tgz -C m --no-same-owner
	chown -R root:root m/$K; mv m/$K $M/$K.$tree; rmdir m
fi
mountpoint -q /boot || mount /dev/disk/by-uuid/83F6-2D3D /boot
mount -o remount,rw /boot
cp linux.efi /boot/linux-$N.efi
mkdir -p /boot/dtbs-$N/mediatek
cp mt6858-jolla-jp2601.dtb /boot/dtbs-$N/mediatek/
E=/boot/loader/entries
rm -f $E/marathon-$N*.conf
o="$(sed -n 's/^options //p' $E/marathon-r19.conf) $X"
printf 'title %s\nlinux /linux-%s.efi\ninitrd /initramfs\ndevicetree /dtbs-%s/mediatek/mt6858-jolla-jp2601.dtb\noptions %s\n' "$T" $N $N "$o" > $E/marathon-$N+1.conf
sync; mount -o remount,ro /boot; sync
ls $E; for d in $M/$K $M/$K.*; do echo "$d: $(cat $d/.tree-name 2>/dev/null)"; done
