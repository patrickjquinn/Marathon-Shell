#!/bin/sh
# marathon-wifi-country against a stub iw, a fake zoneinfo and profile.
# Usage: test-wifi-country.sh <path to marathon-wifi-country>
set -eu

script=$1
STUB=$(mktemp -d)
export STUB
trap 'rm -rf "$STUB"' EXIT
mkdir -p "$STUB/bin" "$STUB/zoneinfo/Europe"

cat > "$STUB/bin/iw" <<'STUBEOF'
#!/bin/sh
case "$*" in
"reg get") printf 'global\ncountry %s: DFS-UNSET\n' "$(cat "$STUB/now")" ;;
*) echo "$*" >> "$STUB/iw.log" ;;
esac
STUBEOF
chmod +x "$STUB/bin/iw"
printf '# comment\tline\nIE\t+5320-00615\tEurope/Dublin\nGB\t+513030-0000731\tEurope/London\n' > "$STUB/zone.tab"
: > "$STUB/zoneinfo/Europe/Dublin"
: > "$STUB/zoneinfo/UTC"
ln -s Europe/Dublin "$STUB/zoneinfo/Eire"

PATH="$STUB/bin:$PATH"
MARATHON_DEVICE_PROFILE="$STUB/profile"
MARATHON_LOCALTIME="$STUB/localtime"
MARATHON_ZONETAB="$STUB/zone.tab"
export PATH MARATHON_DEVICE_PROFILE MARATHON_LOCALTIME MARATHON_ZONETAB

fail() {
	echo "FAIL: $*" >&2
	exit 1
}

# zone, profile line, current country; prints what iw was told to set.
run() {
	rm -f "$STUB/localtime" "$STUB/iw.log"
	[ -z "$1" ] || ln -s "$STUB/zoneinfo/$1" "$STUB/localtime"
	printf 'DEVICE_ID=test\n%s\n' "$2" > "$STUB/profile"
	echo "$3" > "$STUB/now"
	sh "$script" > /dev/null || fail "exited non-zero for zone '$1'"
	cat "$STUB/iw.log" 2> /dev/null || true
}

on=WIFI_COUNTRY_FROM_TIMEZONE=1

[ "$(run Europe/Dublin "$on" 00)" = "reg set IE" ] || fail "Dublin did not set IE"
[ -z "$(run Europe/Dublin "$on" IE)" ] || fail "set IE again while on IE"
[ "$(run Europe/Dublin "$on" GB)" = "reg set IE" ] || fail "GB to Dublin did not set IE"
[ "$(run Eire "$on" 00)" = "reg set IE" ] || fail "the Eire link did not resolve to IE"
[ "$(run UTC "$on" IE)" = "reg set 00" ] || fail "UTC did not set the world rules"
[ -z "$(run UTC "$on" 00)" ] || fail "set 00 again while on 00"
[ -z "$(run "" "$on" 00)" ] || fail "set a country with no /etc/localtime"

# Devices whose driver is not known to take a country change are left alone.
[ -z "$(run Europe/Dublin "" 00)" ] || fail "ran without the profile flag"
[ -z "$(run Europe/Dublin WIFI_COUNTRY_FROM_TIMEZONE=0 00)" ] || fail "ran with the flag off"
rm -f "$STUB/profile"
ln -sf "$STUB/zoneinfo/Europe/Dublin" "$STUB/localtime"
rm -f "$STUB/iw.log"
sh "$script" || fail "exited non-zero without a profile"
[ ! -e "$STUB/iw.log" ] || fail "ran without a profile"

echo "PASS: marathon-wifi-country"
