#!/bin/sh
# The root is an ext4 file on the userdata carrier, named by
# <name>.rootfs_file=, where <name> is CARRIER_NAME in carrier.conf (the
# manifest's boot.carrier). By now init_2nd.sh has grown the carrier
# (partition 2 of the nested GPT) into the rest of userdata and mounted it
# on /sysroot, with the ESP on /sysroot/boot. Mount the file there instead
# and keep the carrier at /.<name>-carrier/root.
#
# Or the root is a device layer over the system image
# (docs/design/SYSTEM_DEVICE_SPLIT.md): <name>.system= and <name>.device=
# name layer images, <name>.system_hash= and <name>.device_hash= their
# verity root hash and hash offset (HASH:OFFSET), and <name>.state= the
# directory on the carrier that holds this pair's writable upper.
root=${MARATHON_CARRIER_TEST_ROOT:-}
sysroot=$root/sysroot

name=
while IFS='=' read -r key value; do
	[ "$key" = CARRIER_NAME ] && name=$value
done < "$root/usr/share/marathon/carrier.conf"
case $name in
'' | *[!a-z0-9]*) echo "carrier: no CARRIER_NAME in carrier.conf" > "$root/dev/kmsg"; exit 1 ;;
esac
carrier=$root/$name-carrier

log() {
	echo "$name-carrier: $*" > "$root/dev/kmsg"
}

file='' system='' device='' system_hash='' device_hash='' state=''
read -r cmdline < "$root/proc/cmdline"
for arg in $cmdline; do
	case $arg in
	"$name.rootfs_file="*) file=${arg#"$name.rootfs_file="} ;;
	"$name.system="*) system=${arg#"$name.system="} ;;
	"$name.device="*) device=${arg#"$name.device="} ;;
	"$name.system_hash="*) system_hash=${arg#"$name.system_hash="} ;;
	"$name.device_hash="*) device_hash=${arg#"$name.device_hash="} ;;
	"$name.state="*) state=${arg#"$name.state="} ;;
	esac
done

# The carrier at /.<name>-carrier/root on the new root, and the ESP on its /boot.
keep_carrier() {
	if mountpoint -q "$carrier/boot"; then
		mount --move "$carrier/boot" "$sysroot/boot"
		mount -o remount,ro "$sysroot/boot"
	fi
	# Only root may reach the carrier, which holds the encrypted /home.
	mkdir -p "$sysroot/.$name-carrier/root"
	chmod 0700 "$sysroot/.$name-carrier"
	mount --move "$carrier" "$sysroot/.$name-carrier/root"
}

# A layer image on the carrier ($1) and its HASH:OFFSET ($2).
valid_layer() {
	case $1 in
	*..* | *[!A-Za-z0-9_./-]* | /var/lib/marathon/images/*[!A-Za-z0-9_.-]*) return 1 ;;
	/var/lib/marathon/images/*.erofs) ;;
	*) return 1 ;;
	esac
	case $2 in
	*[!0-9a-f:]* | :* | *: | *:*:*) return 1 ;;
	*:*) ;;
	*) return 1 ;;
	esac
	[ -f "$sysroot$1" ] || { log "no $1 on the carrier"; return 1; }
}

# Layer image $2, verified by $3, mounted read-only at $layers/$1.
layer() {
	loop=$(losetup --find --show --read-only "$carrier$2") || return 1
	loops="$loops $loop"
	veritysetup open "$loop" "$name-$1" "$loop" "${3%:*}" --hash-offset="${3#*:}" || return 1
	maps="$name-$1 $maps"
	mkdir -p "$layers/$1"
	mount -t erofs -o ro "/dev/mapper/$name-$1" "$layers/$1" || return 1
	mounted="$layers/$1 $mounted"
}

if [ -n "$system$device" ]; then
	case $state in
	*..* | *[!A-Za-z0-9_./-]* | /var/lib/marathon/state/*/*) log "refusing $name.state=$state"; exit 1 ;;
	/var/lib/marathon/state/?*) ;;
	*) log "refusing $name.state=$state"; exit 1 ;;
	esac
	if ! valid_layer "$system" "$system_hash" || ! valid_layer "$device" "$device_hash"; then
		log "refusing $name.system=$system $name.device=$device"
		exit 1
	fi
	modprobe -a erofs overlay dm-verity
	layers=$root/$name-layers
	loops='' maps='' mounted=''
	mkdir -p "$carrier"
	mount --move "$sysroot" "$carrier" || exit 1
	if ! layer device "$device" "$device_hash" || ! layer system "$system" "$system_hash" ||
		! mkdir -p "$carrier$state/upper" "$carrier$state/work" ||
		! mount -t overlay overlay -o "lowerdir=$layers/device:$layers/system,upperdir=$carrier$state/upper,workdir=$carrier$state/work" "$sysroot"; then
		log "cannot assemble the root from $system and $device"
		for m in $mounted; do umount "$m"; done
		for m in $maps; do veritysetup close "$m"; done
		for l in $loops; do losetup -d "$l"; done
		mount --move "$carrier" "$sysroot"
		exit 1
	fi
	for l in device system; do
		mkdir -p "$sysroot/.marathon/$l"
		mount --move "$layers/$l" "$sysroot/.marathon/$l"
	done
	# Overlayfs can't hold whiteouts or another overlay's upper, and
	# Deckard's Android overlay needs both: these sit on the carrier, seeded
	# from the layers on the pair's first boot.
	d=var/lib/deckard
	dst=$carrier$state/direct/$d
	if [ ! -d "$dst" ] && ! { mkdir -p "$dst" "$sysroot/$d" && cp -a "$sysroot/$d/." "$dst/"; }; then
		log "cannot seed /$d on the carrier"
	fi
	if ! { mkdir -p "$sysroot/$d" && mount --bind "$dst" "$sysroot/$d"; }; then
		log "cannot keep /$d on the carrier"
	fi
	keep_carrier
	exit 0
fi

[ -n "$file" ] || exit 0
case $file in
*..* | *[!A-Za-z0-9_./-]*) log "refusing $name.rootfs_file=$file"; exit 1 ;;
/var/lib/marathon/images/*.ext4) ;;
*) log "refusing $name.rootfs_file=$file"; exit 1 ;;
esac
[ -f "$sysroot$file" ] || { log "no $file on the carrier"; exit 1; }

mkdir -p "$carrier"
mount --move "$sysroot" "$carrier" || exit 1
if ! loop=$(losetup --find --show --sector-size 4096 "$carrier$file") ||
	! mount -t ext4 -o rw "$loop" "$sysroot"; then
	log "cannot mount $file"
	[ -z "$loop" ] || losetup -d "$loop"
	mount --move "$carrier" "$sysroot"
	exit 1
fi
keep_carrier
