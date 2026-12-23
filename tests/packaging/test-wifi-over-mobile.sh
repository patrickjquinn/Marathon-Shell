#!/bin/sh
# 50-marathon-wifi-over-mobile against a stub busctl and ip.
# Usage: test-wifi-over-mobile.sh <path to 50-marathon-wifi-over-mobile>
set -eu

script=$1
STUB=$(mktemp -d)
export STUB
trap 'rm -rf "$STUB"' EXIT
mkdir "$STUB/bin"
printf '#!/bin/sh\n[ -s "$STUB/primary" ] && cat "$STUB/primary"\n' > "$STUB/bin/busctl"
printf '#!/bin/sh\necho "$*" >> "$STUB/ip.log"\n' > "$STUB/bin/ip"
chmod +x "$STUB/bin/busctl" "$STUB/bin/ip"
PATH="$STUB/bin:$PATH"
export PATH

# action, NetworkManager's answer, what ip must be told
check() {
	: > "$STUB/ip.log"
	printf '%s' "$2" > "$STUB/primary"
	sh "$script" wlan0 "$1"
	if [ "$(cat "$STUB/ip.log")" != "$3" ]; then
		echo "FAIL: $1 with $2: $(cat "$STUB/ip.log")" >&2
		exit 1
	fi
}

add="-6 route replace unreachable default metric 650"
del="-6 route del unreachable default metric 650"
check up 's "802-11-wireless"' "$add"
check connectivity-change 's "802-3-ethernet"' "$add"
check connectivity-change 's "gsm"' "$del"
check down 's ""' "$del"
check hostname 's "802-11-wireless"' ""
# NetworkManager did not answer: leave the routes as they are.
check up "" ""
echo ok
