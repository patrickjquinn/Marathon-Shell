#!/bin/sh
# Q25 kernel dev loop: an incremental build of the Q25 series and a one-shot
# boot of it on the phone, without packaging or an image.
#
#   kdev.sh init TARBALL    full tree at $KDEV/src: base tarball + the package's patches;
#                           the donor trees modules/ builds from beside it go to $KDEV/donors
#   kdev.sh build           incremental build into $KDEV/out (no debug info), modules
#                           (out-of-tree ones too) staged in $KDEV/modules
#   kdev.sh deploy          one-shot boot of the build on the phone, then reboot
#   kdev.sh check           whether the phone runs the build (a one-shot can fall back)
#   kdev.sh export N        format-patch the last N commits into the package
#
# The phone keeps its installed kernel; the build boots once from
# /q25-oneshot and the next boot is the installed one. The build's release
# is 7.0.0-q25-kdev: deploy puts its modules in /usr/lib/modules beside the
# installed kernel's, and the initramfs gets the build's copy of each module
# it carries.
#
# Env: KDEV (default ~/q25-build/kdev), Q25_HOST, SSHPASS (user's password;
# also used for sudo), CCACHE_DIR, KDEV_CMDLINE (extra options for the boot),
# KDEV_CONFIG (the config to build with, default the package's; a build
# refuses a config that differs from the one it was made with unless
# KDEV_RECONFIG is set), JOBS (default nproc),
# KDEV_KEEP_INITRAMFS (boot the installed initramfs, without its modules),
# KDEV_UNLOCK_PIN (send the /home PIN over the USB cable; needs the phone's
# q25-home-crypt to take an open volume, device-zinwa-q25-marathon r55).
set -eu
KDEV=${KDEV:-$HOME/q25-build/kdev}
REPO=$(cd "$(dirname "$0")/../.." && pwd)
PKG=$REPO/packaging/packages/linux-zinwa-q25
DTB=mediatek/mt8781-zinwa-q25.dtb
SRC=$KDEV/src OUT=$KDEV/out
MODS=$KDEV/modules DONORS=$KDEV/donors
CONFIG=${KDEV_CONFIG:-$PKG/config-zinwa-q25.aarch64}
# Its own release, so its modules never take the installed kernel's place
# (and no "+" from the git tree).
MAKE="make -C $SRC O=$OUT ARCH=arm64 LLVM=1 CC=ccache\ clang LOCALVERSION=-kdev -j${JOBS:-$(nproc)}"

patches() { grep -oE '^[[:space:]]+0[0-9]{3}-[^ ]+\.patch' "$PKG/APKBUILD" | tr -d '\t ' | sed "s#^#$PKG/#"; }
git_() { git -C "$SRC" -c user.name="$(git -C "$REPO" config user.name)" -c user.email="$(git -C "$REPO" config user.email)" "$@"; }

ssh_() {
	sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
		-o LogLevel=ERROR -o ConnectTimeout=20 -o PubkeyAuthentication=no "user@$Q25_HOST" "$@"
}
sudo_() { ssh_ "printf '%s\n' '$SUDO_PW' | sudo -S -p '' sh -c '$1'"; }

case "${1:-}" in
init)
	commit=$(sed -n 's/^_commit=//p' "$PKG/APKBUILD")
	tarball=${2:?usage: kdev.sh init <mtk_g99-mainline-$commit.tar.gz>}
	mkdir -p "$KDEV"
	tar -xzf "$tarball" -C "$KDEV"
	mv "$KDEV/mtk_g99-mainline-$commit" "$SRC"
	git -C "$SRC" init -q
	git_ add -A
	git_ commit -q -m "ellyq mtk_g99-mainline $commit"
	# shellcheck disable=SC2046
	git_ am -q $(patches)
	dist=$(dirname "$tarball")
	mindone=$(sed -n 's/^_mindone=//p' "$PKG/APKBUILD") gigaset=$(sed -n 's/^_gigaset=//p' "$PKG/APKBUILD")
	afe=$DONORS/mt6789-sound/sound/soc/mediatek/mt6789
	mkdir -p "$DONORS/mindone" "$DONORS/fmradio" "$afe"
	tar -xzf "$dist/android_kernel_ikko_mindone-$mindone.tar.gz" -C "$DONORS/mindone" --strip-components=1 \
		"android_kernel_ikko_mindone-$mindone/mindone/modules"
	tar -xzf "$dist/android_kernel_gigaset_mt6789-extras-$gigaset.tar.gz" -C "$DONORS/fmradio" --strip-components=3 \
		"android_kernel_gigaset_mt6789-extras-$gigaset/connectivity/fmradio"
	sed -n '/^_afe="/,/^"/s/^[[:space:]]*\(mt6789-[^ ]*\)$/\1/p' "$PKG/APKBUILD" | while read -r f; do
		cp "$dist/$f" "$afe/"
	done
	;;
build)
	mkdir -p "$OUT"
	if [ ! -f "$OUT/.config" ] || ! cmp -s "$CONFIG" "$OUT/.config.pkg"; then
		if [ -f "$OUT/.config.pkg" ] && [ -z "${KDEV_RECONFIG:-}" ]; then
			echo "kdev: $CONFIG differs from the config $OUT was built with:" >&2
			diff "$OUT/.config.pkg" "$CONFIG" | grep -E '^[<>] (CONFIG_|# CONFIG_)' >&2 || true
			echo "kdev: set KDEV_CONFIG to the config you mean, or KDEV_RECONFIG=1 to take this one" >&2
			exit 1
		fi
		cp "$CONFIG" "$OUT/.config"
		cp "$CONFIG" "$OUT/.config.pkg"
		"$SRC/scripts/config" --file "$OUT/.config" --disable DEBUG_INFO_DWARF_TOOLCHAIN_DEFAULT --enable DEBUG_INFO_NONE \
			--disable LOCALVERSION_AUTO
		eval "$MAKE olddefconfig"
	fi
	eval "$MAKE vmlinuz.efi modules $DTB"
	rel=$(cat "$OUT/include/config/kernel.release")
	JOBS=${JOBS:-$(nproc)} MT6789_SOUND=$DONORS/mt6789-sound FMRADIO=$DONORS/fmradio \
		sh "$PKG/modules/build.sh" "$SRC" "$OUT" "$DONORS/mindone" "$KDEV/extra"
	rm -rf "$MODS"
	eval "$MAKE INSTALL_MOD_PATH=$MODS INSTALL_MOD_STRIP=1 modules_install"
	rm -f "$MODS/lib/modules/$rel/build"
	# Where the package puts them: q25-modem-up loads by path.
	eval "$(sed -n '/^_extra="/,/^_modem=/p' "$PKG/APKBUILD")"
	for d in extra connsys audio camera modem; do
		list= && eval "list=\$_$d"
		dir=$MODS/lib/modules/$rel/extra/q25-$d
		[ "$d" = extra ] && dir=${dir%/q25-extra}
		for m in $list; do
			install -Dm644 "$KDEV/extra/modules/$m.ko" "$dir/$m.ko"
		done
	done
	depmod -b "$MODS" -F "$OUT/System.map" "$rel"
	;;
deploy)
	: "${Q25_HOST:?set Q25_HOST}" "${SSHPASS:?set SSHPASS}"
	export SUDO_PW="$SSHPASS"
	stage=$KDEV/stage
	rm -rf "$stage" && mkdir -p "$stage/root"
	# The entry the phone boots by default: the newest updated root (b-), else
	# the newest installed one; never the fallback.
	entry=$(sudo_ 'cd /boot/loader/entries; ls -1 marathon-q25-b-*.conf 2>/dev/null | sort -V | tail -1; ls -1 marathon-q25-zinwa-*.conf 2>/dev/null | sort -V | tail -1' | head -1)
	entry=/boot/loader/entries/${entry:?no installed boot entry}
	sudo_ "cat $entry" > "$stage/installed.conf"
	initrd=$(sed -n 's/^initrd //p' "$stage/installed.conf")
	sudo_ "cat /boot$initrd" > "$stage/initramfs.installed"
	rel=$(cat "$OUT/include/config/kernel.release")
	# The build's copy of each module the installed initramfs carries.
	zstd -dc "$stage/initramfs.installed" | cpio -t 2>/dev/null |
		sed -n 's#^usr/lib/modules/[^/]*/\(.*\.ko\(\.zst\)\{0,1\}\)$#\1#p' > "$stage/modules"
	d=$stage/root/usr/lib/modules/$rel
	mkdir -p "$d"
	while read -r m; do
		[ -f "$MODS/lib/modules/$rel/$m" ] || continue
		install -Dm644 "$MODS/lib/modules/$rel/$m" "$d/$m"
	done < "$stage/modules"
	cp "$MODS/lib/modules/$rel"/modules.order "$MODS/lib/modules/$rel"/modules.builtin* "$d/"
	depmod -b "$stage/root" -m /usr/lib/modules -F "$OUT/System.map" "$rel"
	(cd "$stage/root" && find usr | cpio -o -H newc --owner=0:0 2>/dev/null | zstd -q -19 > "$stage/overlay.cpio.zst")
	tar -C "$MODS/lib/modules" -cf "$stage/modules.tar" "$rel"
	if [ -n "${KDEV_KEEP_INITRAMFS:-}" ]; then
		cp "$stage/initramfs.installed" "$stage/initramfs"
	else
		cat "$stage/initramfs.installed" "$stage/overlay.cpio.zst" > "$stage/initramfs"
	fi
	if [ -n "${KDEV_UNLOCK_PIN:-}" ]; then
		mkdir -p "$stage/unlock/hooks-cleanup"
		install -m 755 "$REPO/scripts/q25/kdev-unlock-hook.sh" "$stage/unlock/hooks-cleanup/60-kdev-unlock.sh"
		(cd "$stage/unlock" && echo hooks-cleanup/60-kdev-unlock.sh | cpio -o -H newc --owner=0:0 2>/dev/null) |
			zstd -q -19 >> "$stage/initramfs"
	fi
	cp "$OUT/arch/arm64/boot/vmlinuz.efi" "$stage/linux.efi"
	cp "$OUT/arch/arm64/boot/dts/$DTB" "$stage/q25.dtb"
	sed -e 's#^title .*#title Kernel dev build#' -e 's#^linux .*#linux /q25-oneshot/kdev.efi#' \
		-e 's#^initrd .*#initrd /q25-oneshot/kdev-initramfs#' \
		-e 's#^devicetree .*#devicetree /q25-oneshot/kdev.dtb#' -e '/^sort-key/d' -e '/^version/d' \
		-e "s#^options .*#& ${KDEV_CMDLINE:-}#" \
		"$stage/installed.conf" > "$stage/q25test-kdev.conf"
	python3 -c "import sys; open(sys.argv[1],'wb').write('q25test-kdev.conf\0'.encode('utf-16-le'))" "$stage/entry-kdev.utf16"
	# Each stage leaves a mark in misc block 0x7f for kdev.sh check:
	# Q25ONCE1 again before the hand-off, Q25OGOT1 when the restarted U-Boot
	# takes the test, Q25OSET1 once it has set LoaderEntryOneShot.
	cat > "$stage/env.txt" <<-'EOF'
	oneshot_mark=part start scsi 2 misc misc_lba && setexpr oneshot_lba ${misc_lba} + 7f && mw.b ${oneshot_buf} 0 0x1000 && mw.l ${oneshot_buf} 0x4f353251 && setexpr q25_m2 ${oneshot_buf} + 4 && mw.l ${q25_m2} ${q25_mark} && scsi write ${oneshot_buf} ${oneshot_lba} 1
	oneshot_boot=if mtk_sip 0xc200040b; then setenv q25_mark 0x3145434e && run oneshot_mark && run handoff; else setenv q25_mark 0x31544f47 && run oneshot_mark; load blkmap 0:1 0x40000000 /q25-oneshot/entry-kdev.utf16 && setenv -e -bs -rt -guid 4a67b082-0a4c-41cf-b6c7-440b29bb8c4f -i 0x40000000:${filesize} LoaderEntryOneShot && setenv q25_mark 0x31544553 && run oneshot_mark && bootefi bootmgr; fi
	EOF
	tar -C "$stage" -cf - linux.efi initramfs q25.dtb entry-kdev.utf16 env.txt q25test-kdev.conf modules.tar |
		ssh_ 'rm -rf /tmp/kdev && mkdir /tmp/kdev && tar -C /tmp/kdev -xf -'
	sudo_ "set -e; rm -rf /usr/lib/modules/$rel; tar -C /usr/lib/modules --no-same-owner -xf /tmp/kdev/modules.tar"
	sudo_ 'set -e; mount -o remount,rw /boot; d=/boot/q25-oneshot; install -d -m 700 $d
		install -m 600 /tmp/kdev/linux.efi $d/kdev.efi; install -m 600 /tmp/kdev/initramfs $d/kdev-initramfs
		install -m 600 /tmp/kdev/q25.dtb $d/kdev.dtb; install -m 600 /tmp/kdev/entry-kdev.utf16 /tmp/kdev/env.txt $d/
		install -m 600 /tmp/kdev/q25test-kdev.conf /boot/loader/entries/
		sync; cmp /tmp/kdev/linux.efi $d/kdev.efi; mount -o remount,ro /boot
		printf Q25ONCE1 | dd of=/dev/sdc1 bs=4096 seek=127 conv=notrunc,fsync status=none
		systemd-run --on-active=2 systemctl reboot >/dev/null'
	echo "kdev: rebooting $Q25_HOST into the dev build ($(wc -l < "$stage/modules") initramfs modules from the build)"
	if [ -n "${KDEV_UNLOCK_PIN:-}" ]; then
		# The boot's initramfs listens on the USB network for the PIN.
		i=0
		until printf %s "$KDEV_UNLOCK_PIN" | nc --send-only -w 3 172.16.42.1 4444 2> /dev/null; do
			i=$((i + 1))
			[ $i -lt 120 ] || { echo "kdev: the boot never asked for the PIN" >&2; exit 1; }
			sleep 2
		done
		echo "kdev: sent the /home PIN over USB"
	fi
	;;
check)
	: "${Q25_HOST:?set Q25_HOST}" "${SSHPASS:?set SSHPASS}"
	built=$(sed -n 's/^#define UTS_VERSION "\(.*\)"$/\1/p' "$OUT/include/generated/utsversion.h")
	running=$(ssh_ 'uname -v')
	if [ "$running" = "$built" ]; then
		echo "kdev: the phone runs the build ($built)"
		exit 0
	fi
	echo "kdev: the phone runs $running, not the build ($built): the one-shot fell back" >&2
	case $(sudo_ 'dd if=/dev/disk/by-partlabel/misc bs=4096 skip=127 count=1 status=none | head -c 8 | tr -c "[:alnum:]" .') in
	Q25ONCE1) echo "kdev: the hand-off failed before the restarted U-Boot" >&2 ;;
	Q25OGOT1) echo "kdev: the restarted U-Boot could not load the entry or set LoaderEntryOneShot" >&2 ;;
	Q25OSET1) echo "kdev: LoaderEntryOneShot was set; systemd-boot booted the default anyway" >&2 ;;
	*) echo "kdev: the restarted U-Boot never saw the marker" >&2 ;;
	esac
	exit 1
	;;
export)
	n=${2:?usage: kdev.sh export N}
	last=$(patches | tail -1 | sed 's#.*/0*\([0-9]*\)-.*#\1#')
	git_ format-patch -"$n" --start-number "$((last + 1))" -o "$PKG"
	echo "kdev: add the new patches to $PKG/APKBUILD (source + sha512sums) and bump pkgrel"
	;;
*)
	sed -n '2,20s/^# \{0,1\}//p' "$0"
	exit 1
	;;
esac
