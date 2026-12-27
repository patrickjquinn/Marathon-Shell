#!/bin/sh
# The session script's Secret Service block: a keyring is made when there is
# none and when a power cut left empty files; one in use is left alone.
set -eu
script=$1
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir "$dir/bin"
for c in gnome-keyring-daemon busctl sync; do
	printf '#!/bin/sh\nexit 0\n' >"$dir/bin/$c"
	chmod +x "$dir/bin/$c"
done
sed -n '/^if command -v gnome-keyring-daemon/,/^fi$/p' "$script" >"$dir/block"
grep -q login.keyring "$dir/block" || { echo "FAIL: no keyring block in $script"; exit 1; }

keys="$dir/.local/share/keyrings"
run() { HOME=$dir PATH=$dir/bin:$PATH DBUS_SESSION_BUS_ADDRESS=x sh -eu "$dir/block"; }
usable() {
	[ "$(cat "$keys/default")" = login ] && grep -q '^display-name=Login$' "$keys/login.keyring" ||
		{ echo "FAIL: $1"; exit 1; }
}

run
usable "none yet"
: >"$keys/default"
: >"$keys/login.keyring"
run
usable "both files empty"
: >"$keys/login.keyring"
run
usable "an empty keyring under a good default"

echo secret >>"$keys/login.keyring"
: >"$keys/default"
run
usable "an empty default"
grep -q secret "$keys/login.keyring" || { echo "FAIL: a keyring in use was replaced"; exit 1; }

echo other >"$keys/Other.keyring"
printf Other >"$keys/default"
run
[ "$(cat "$keys/default")" = Other ] || { echo "FAIL: another default was replaced"; exit 1; }
echo ok
