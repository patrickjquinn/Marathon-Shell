#!/bin/sh
# scripts/marathon against stub ssh, scp and sshpass: what it runs on a
# phone, and how it reaches it.
# Usage: test-marathon-cli.sh <path to scripts/marathon>
set -eu

cli=$1
STUB=$(mktemp -d)
export STUB
trap 'rm -rf "$STUB"' EXIT
mkdir -p "$STUB/bin" "$STUB/cfg/marathon-dev"

# Logs each call's arguments to calls, the script it was given on stdin
# to stdin, and answers busctl's LaunchApp with $REPLY.
cat > "$STUB/bin/ssh" <<'STUBEOF'
#!/bin/sh
printf '%s\n' "ssh $*" >> "$STUB/calls"
cat >> "$STUB/stdin"
case "$*" in *LaunchApp*) echo "$REPLY" ;; esac
exit 0
STUBEOF
cat > "$STUB/bin/scp" <<'STUBEOF'
#!/bin/sh
printf '%s\n' "scp $*" >> "$STUB/calls"
STUBEOF
cat > "$STUB/bin/sshpass" <<'STUBEOF'
#!/bin/sh
case "$1" in
-f) printf 'sshpass -f %s\n' "$2" >> "$STUB/calls"; shift 2 ;;
-e) printf 'sshpass -e %s\n' "${SSHPASS:+set}" >> "$STUB/calls"; shift ;;
*) printf 'sshpass %s\n' "$1" >> "$STUB/calls"; shift ;;
esac
exec "$@"
STUBEOF
chmod +x "$STUB/bin/"*

printf 'hunter2\n' > "$STUB/pw"
cat > "$STUB/cfg/marathon-dev/devices.conf" <<EOF
mp01   mp01    root@172.16.42.1    iface=enu1u1 drm=/dev/dri/mp01-display  Minimal Phone
q25    q25     user@172.16.42.1    iface=enu1u2 pass=$STUB/pw  Zinwa Q25
EOF

PATH="$STUB/bin:$PATH"
XDG_CONFIG_HOME="$STUB/cfg"
MARATHON_SCRATCH="$STUB/scratch"
REPLY="b true"
export PATH XDG_CONFIG_HOME MARATHON_SCRATCH REPLY
unset MARATHON_HOST MARATHON_DEVICE MARATHON_PASSWORD MARATHON_PASSWORD_FILE MARATHON_IFACE MARATHON_DRM

fail() {
	echo "FAIL: $*" >&2
	echo "--- what the CLI ran:" >&2
	cat "$STUB/calls" >&2
	echo "--- its stderr:" >&2
	cat "$STUB/err" >&2
	exit 1
}

# Runs the CLI with a fresh log; its exit status is in $rc.
run() {
	: > "$STUB/calls"
	: > "$STUB/stdin"
	rc=0
	bash "$cli" "$@" < /dev/null > /dev/null 2> "$STUB/err" || rc=$?
}

called() { grep -qF -- "$1" "$STUB/calls"; }
given() { grep -qF -- "$1" "$STUB/stdin"; }

# Phones on USB share an address: each is reached by its own link and
# keeps its own connection.
run --device q25 sh true
called "ProxyCommand=socat - TCP:%h:%p,so-bindtodevice=enu1u2" || fail "q25 not bound to its link"
called "enu1u2-%r@%h:%p" || fail "q25's connection not keyed on its link"
called "user@172.16.42.1" || fail "q25 not reached as user@"
run --device mp01 sh true
called "so-bindtodevice=enu1u1" || fail "mp01 not bound to its link"
called "enu1u1-%r@%h:%p" || fail "mp01's connection not keyed on its link"

# The password comes from its file or the environment, never argv.
run --device q25 sh true
called "sshpass -f $STUB/pw" || fail "password file not used"
! called hunter2 || fail "password on a command line"
export MARATHON_PASSWORD=hunter2
run --host root@marathon.local sh true
unset MARATHON_PASSWORD
called "sshpass -e set" || fail "password not given through SSHPASS"
! called hunter2 || fail "password on a command line"

# --device wins over a host inherited from a parent run.
export MARATHON_HOST=root@elsewhere
run --device q25 sh true
unset MARATHON_HOST
called "user@172.16.42.1" || fail "--device kept an inherited host"

# Root work goes through sudo on a user@ login, the password first.
run --device q25 reset
called 'sudo -k -S -p "" sh -s' || fail "reset not run through sudo"
[ "$(head -n 1 "$STUB/stdin")" = hunter2 ] || fail "sudo not given the password first"
given "systemctl restart greetd" || fail "reset does not restart greetd"
run --device mp01 reset
called "root@172.16.42.1 sh -s" || fail "reset on root@ not run directly"
! given hunter2 || fail "password sent to a root@ login"

# The shell's D-Bus API, not icon or keypad taps.
run --device q25 launch settings
[ "$rc" = 0 ] || fail "launch failed on b true"
called "org.marathonos.Shell.Navigation1 LaunchApp s settings" || fail "launch did not call LaunchApp"
! called marathon-touchctl || fail "launch tapped"
REPLY="b false"
run --device q25 launch settings
REPLY="b true"
[ "$rc" = 1 ] || fail "launch succeeded on b false"
run --device q25 launch "x; reboot"
[ "$rc" = 2 ] || fail "launch took a bad app id"
[ ! -s "$STUB/calls" ] || fail "launch called the phone with a bad app id"
run --device q25 unlock 027602
called "org.marathonos.Shell.Security1 AuthenticateQuickPIN s 027602" || fail "unlock did not call AuthenticateQuickPIN"
run --device mp01 qs show
called "su user -c" || fail "qs from root not run as the shell's user"
called "org.marathonos.Shell.Navigation1 ShowQuickSettings" || fail "qs did not call ShowQuickSettings"

# snap reads the panel from the device's DRM node with kmsgrab.
run --device mp01 snap shot
given "DRM='/dev/dri/mp01-display'" || fail "snap ignored drm="
given "-f kmsgrab" || fail "snap did not use kmsgrab"
called "root@172.16.42.1:/tmp/marathon-cli-kms.png" || fail "snap did not fetch the grab"

echo "PASS: marathon CLI"
