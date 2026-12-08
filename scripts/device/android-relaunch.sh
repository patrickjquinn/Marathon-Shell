#!/bin/sh
# Run as root on the phone. An Android app whose process dies under it
# (LMK, simulated with am force-stop) must come back on the next icon tap,
# and again on a tap after going home. The user's actions go through the
# shell: LaunchApp is the icon tap, a swipe up from the pill is home.
#   android-relaunch.sh [package] [seconds before going home]
PKG=${1:-com.zhiliaoapp.musically}
WAIT=${2:-50}
APP=deckard.$PKG
uid=$(id -u user)
bus() {
	runuser -u user -- env XDG_RUNTIME_DIR=/run/user/$uid \
		DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$uid/bus \
		busctl --user call org.marathonos.Shell /org/marathonos/Shell/Navigation \
		org.marathonos.Shell.Navigation1 "$@"
}
android() {
	lxc-attach -P /var/lib/deckard/lxc -n deckard --clear-env -- \
		/system/bin/sh -c "export PATH=/system/bin; $1"
}
front() { bus GetForegroundApp | cut -d'"' -f2; }
check() {
	if [ "$(front)" = "$APP" ] && ! journalctl --since "-$2s" --no-pager | grep -q "The mapped surface has no view\|Launch timeout for $APP"; then
		echo "ok: $1"
	else
		echo "FAIL: $1 (front: $(front))"
		fail=1
	fi
}
read -r w h <<-EOF2
	$(cat /sys/class/drm/card*-DSI-1/modes 2>/dev/null | head -1 | tr x ' ')
EOF2
fail=0
bus LaunchApp s "$APP" >/dev/null; sleep 12
check "first launch" 12
android "am force-stop $PKG"
bus LaunchApp s "$APP" >/dev/null; sleep "$WAIT"
check "relaunch after the process died" "$WAIT"
printf 'swipe %d %d %d %d 25\nsleep 1500\n' $((w / 2)) $((h - 10)) $((w / 2)) $((h * 4 / 7)) | marathon-touchctl
sleep 3
bus LaunchApp s "$APP" >/dev/null; sleep 8
check "launch from home" 8
exit $fail
