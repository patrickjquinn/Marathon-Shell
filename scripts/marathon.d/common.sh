#!/usr/bin/env bash
# marathon.d/common.sh — shared helpers for the marathon CLI.
#
# All phase modules source this. It provides:
#   marathon::{info,success,warn,error,step,debug}   — colored stderr
#   marathon::config::load                           — config + devices
#   marathon::ssh / marathon::scp                    — device SSH wrappers
#   marathon::device::pick / current / list          — multi-device
#   marathon::wait_reachable                         — post-suspend etc.
#   marathon::askpass::ensure                        — restore /tmp/askpass
#   marathon::usage                                  — help text

# ── Colored output ───────────────────────────────────────────────────
if [ -t 2 ] && [ -z "${NO_COLOR:-}" ]; then
    _c_reset=$'\e[0m'
    _c_bold=$'\e[1m'
    _c_dim=$'\e[2m'
    _c_red=$'\e[31m'
    _c_green=$'\e[32m'
    _c_yellow=$'\e[33m'
    _c_blue=$'\e[34m'
    _c_cyan=$'\e[36m'
else
    _c_reset=""; _c_bold=""; _c_dim=""; _c_red=""; _c_green=""; _c_yellow=""; _c_blue=""; _c_cyan=""
fi

marathon::info()    { [ "${MARATHON_QUIET:-0}" = "1" ] && return; echo "${_c_blue}▸${_c_reset} $*" >&2; }
marathon::step()    { [ "${MARATHON_QUIET:-0}" = "1" ] && return; echo "${_c_cyan}→${_c_reset} $*" >&2; }
marathon::success() { echo "${_c_green}✓${_c_reset} $*" >&2; }
marathon::warn()    { echo "${_c_yellow}⚠${_c_reset} $*" >&2; }
marathon::error()   { echo "${_c_red}✗${_c_reset} $*" >&2; }
marathon::debug()   { [ "${MARATHON_VERBOSE:-0}" = "1" ] && echo "${_c_dim}·${_c_reset} $*" >&2; return 0; }

# ── Config ───────────────────────────────────────────────────────────
MARATHON_CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/marathon-dev"
MARATHON_CONFIG_FILE="$MARATHON_CONFIG_DIR/config"
MARATHON_DEVICES_FILE="$MARATHON_CONFIG_DIR/devices.conf"

marathon::config::load() {
    # Repo roots — assume the CLI lives at <shell>/scripts/marathon.
    export MARATHON_SRC="${MARATHON_SRC:-$(cd "$MARATHON_CLI_DIR/.." && pwd)}"

    # Load config file (env var overrides win).
    if [ -f "$MARATHON_CONFIG_FILE" ]; then
        # shellcheck disable=SC1090
        . "$MARATHON_CONFIG_FILE"
    fi

    # Defaults.
    export MARATHON_PASSWORD="${MARATHON_PASSWORD:-marathon}"
    export MARATHON_PIN="${MARATHON_PIN:-027602}"
    export MARATHON_IMAGE="${MARATHON_IMAGE:-$(cd "$MARATHON_CLI_DIR/.." && pwd)/packaging}"
    export MARATHON_SCRATCH="${MARATHON_SCRATCH:-${TMPDIR:-/tmp}/marathon-cli}"

    marathon::device::resolve
    marathon::ssh::setup
}

# ── Multi-device support ─────────────────────────────────────────────
#
# Devices are declared in ~/.config/marathon-dev/devices.conf, one per
# line: `name kind host [key=value ...] [notes]`. Example:
#   jolla  jp2601     user@192.168.68.73  drm=/dev/dri/card2 pass=~/.jp
#   mp01   mp01       root@172.16.42.1    iface=enu1u1 drm=/dev/dri/mp01-display
#   q25    q25        user@172.16.42.1    iface=enu1u2 pass=~/.jp
#
# iface=  the host's USB network link to reach it by: USB phones all
#         answer at 172.16.42.1, so the link tells them apart.
# drm=    the display's DRM node, for `snap` (else the connected card).
# pass=   a file holding the password, for login and for sudo when the
#         host is not root@.
# MARATHON_IFACE, MARATHON_DRM and MARATHON_PASSWORD_FILE set the same
# for a --host.
#
# --device NAME picks one; env MARATHON_DEVICE also works.
# MARATHON_HOST overrides host directly.
# If neither is set, first entry in devices.conf is used, else marathon.local.

marathon::device::resolve() {
    if [ -n "${MARATHON_HOST:-}" ]; then
        # --host / MARATHON_HOST override bypasses devices.conf lookup,
        # but downstream code (phase1 status header, phase6 device list)
        # still reads MARATHON_DEVICE and _KIND, so publish sane defaults.
        export MARATHON_DEVICE="${MARATHON_DEVICE:-adhoc}"
        export MARATHON_DEVICE_KIND="${MARATHON_DEVICE_KIND:-unknown}"
        marathon::debug "host from env: $MARATHON_HOST (device=$MARATHON_DEVICE)"
        return
    fi
    local name="${MARATHON_DEVICE:-}"
    if [ -z "$name" ] && [ -f "$MARATHON_DEVICES_FILE" ]; then
        name="$(grep -vE '^\s*(#|$)' "$MARATHON_DEVICES_FILE" | awk 'NR==1 {print $1}')"
    fi
    if [ -n "$name" ] && [ -f "$MARATHON_DEVICES_FILE" ]; then
        local line
        line="$(grep -vE '^\s*(#|$)' "$MARATHON_DEVICES_FILE" | awk -v n="$name" '$1==n {print; exit}')"
        if [ -n "$line" ]; then
            local host kind
            host="$(echo "$line" | awk '{print $3}')"
            kind="$(echo "$line" | awk '{print $2}')"
            export MARATHON_HOST="$host"
            export MARATHON_DEVICE="$name"
            export MARATHON_DEVICE_KIND="$kind"
            MARATHON_IFACE="" MARATHON_DRM=""
            local field
            for field in $(echo "$line" | awk '{for (i = 4; i <= NF; i++) print $i}'); do
                # shellcheck disable=SC2034  # phase1 snap reads MARATHON_DRM
                case "$field" in
                    iface=*) MARATHON_IFACE="${field#iface=}" ;;
                    drm=*)   MARATHON_DRM="${field#drm=}" ;;
                    pass=*)  field="${field#pass=}"; MARATHON_PASSWORD_FILE="${field/#\~/$HOME}" ;;
                esac
            done
            marathon::debug "device=$name kind=$MARATHON_DEVICE_KIND host=$MARATHON_HOST"
            return
        fi
        marathon::warn "device '$name' not in $MARATHON_DEVICES_FILE — falling back to marathon.local"
    fi
    export MARATHON_HOST="root@marathon.local"
    export MARATHON_DEVICE="${MARATHON_DEVICE:-default}"
    export MARATHON_DEVICE_KIND="${MARATHON_DEVICE_KIND:-unknown}"
}

marathon::device::list() {
    if [ ! -f "$MARATHON_DEVICES_FILE" ]; then
        echo "no $MARATHON_DEVICES_FILE — using default host root@marathon.local" >&2
        return
    fi
    printf '  %-10s %-10s %-30s %s\n' NAME KIND HOST NOTES
    grep -vE '^\s*(#|$)' "$MARATHON_DEVICES_FILE" | \
        awk '{name=$1; kind=$2; host=$3; notes=""; for(i=4;i<=NF;i++) notes=notes" "$i;
              printf "  %-10s %-10s %-30s%s\n", name, kind, host, notes}'
}

# ── SSH ──────────────────────────────────────────────────────────────
#
# ControlMaster/ControlPath multiplex every `marathon` command over a
# single persistent SSH connection to a device. Without it, each
# invocation opens a new SSH login: pam auth → logind session-start →
# systemd user-manager touch → dbus session-registered signal →
# eventually the shell + oom sidecar all wake and chew CPU. Dogfooding
# measured that overhead at ~20 % of one CPU sustained just from
# session churn (systemd 6.5 % + logind 4.2 % + sshd 3.0 % + dbus 2.2 %
# + journal 1.8 % + shell wake 3.6 %). ControlPersist=60 keeps the
# muxed socket for a minute after the last command — enough to reuse
# across a typical dev workflow — then reaps.
#
# Socket path is per-host so multi-device (`marathon --device cm5`)
# works, and per link, as phones on USB share one address. Path is
# under /tmp so it dies on reboot without cleanup.
_marathon_ssh_ctl_dir="/tmp/marathon-cli-ssh-$UID"
mkdir -p "$_marathon_ssh_ctl_dir" 2>/dev/null || true
chmod 700 "$_marathon_ssh_ctl_dir" 2>/dev/null || true

marathon::ssh::setup() {
    _marathon_ssh_opts=(
        -o StrictHostKeyChecking=accept-new
        -o UserKnownHostsFile=/dev/null
        -o LogLevel=ERROR
        -o ConnectTimeout=5
        -o ServerAliveInterval=15
        -o ServerAliveCountMax=3
        -o ControlMaster=auto
        -o "ControlPath=$_marathon_ssh_ctl_dir/${MARATHON_IFACE:+$MARATHON_IFACE-}%r@%h:%p"
        -o ControlPersist=60
    )
    if [ -n "${MARATHON_IFACE:-}" ]; then
        _marathon_ssh_opts+=(-o "ProxyCommand=socat - TCP:%h:%p,so-bindtodevice=$MARATHON_IFACE")
    fi
}

# The password, from the environment so it stays out of `ps`.
marathon::sshpass() {
    if [ -n "${MARATHON_PASSWORD_FILE:-}" ]; then
        sshpass -f "$MARATHON_PASSWORD_FILE" "$@"
    else
        SSHPASS="$MARATHON_PASSWORD" sshpass -e "$@"
    fi
}

marathon::ssh() {
    marathon::debug "ssh $MARATHON_HOST -- $*"
    marathon::sshpass ssh "${_marathon_ssh_opts[@]}" "$MARATHON_HOST" "$@"
}

# marathon::ssh::root SCRIPT — runs SCRIPT as root: directly on a root@
# login, else through sudo, which reads the password from the line ahead
# of the script.
marathon::ssh::root() {
    if [ "${MARATHON_HOST%%@*}" = root ]; then
        printf '%s\n' "$1" | marathon::ssh 'sh -s'
        return
    fi
    local password="$MARATHON_PASSWORD"
    if [ -n "${MARATHON_PASSWORD_FILE:-}" ]; then
        IFS= read -r password < "$MARATHON_PASSWORD_FILE" || [ -n "$password" ]
    fi
    printf '%s\n%s\n' "$password" "$1" | marathon::ssh 'sudo -k -S -p "" sh -s'
}

# marathon::bus ARGS — busctl --user ARGS on the shell's session bus.
marathon::bus() {
    local call="XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus busctl --user $*"
    marathon::ssh "if [ \"\$(id -u)\" = 1000 ]; then $call; else su user -c '$call'; fi"
}

# Remote sh that sets BL to the panel's backlight, BAT to the battery
# that reports a charge and PANEL to the display's power, On or Off: the
# backlight can be off on a lit e-paper panel.
# shellcheck disable=SC2016  # expanded on the device
_marathon_sysfs='BL=$(ls -d /sys/class/backlight/* 2>/dev/null | head -1)
BAT=$(for p in /sys/class/power_supply/*; do [ "$(cat "$p/type")" = Battery ] && [ -e "$p/capacity" ] && echo "$p" && break; done)
PANEL=$(for c in /sys/class/drm/card*-*; do [ "$(cat "$c/status")" = connected ] && cat "$c/dpms" && break; done)
'

# Interactive / long-lived SSH — allocates a remote TTY so that when
# this SSH channel closes (Ctrl-C locally, network drop, script exit),
# the remote TTY closes and SIGHUP kills the entire remote process
# group. Use for `while true` loops (monitors, taillers, benches).
# Without -t, the remote `sh -c` loop becomes an orphan and keeps
# spinning at ~5-10 % CPU forever — a real bug we hit in dogfooding.
marathon::ssh::interactive() {
    marathon::debug "ssh -t $MARATHON_HOST -- $*"
    marathon::sshpass ssh -tt "${_marathon_ssh_opts[@]}" "$MARATHON_HOST" "$@"
}

marathon::scp() {
    # marathon::scp <local> <remote-path>
    marathon::debug "scp $1 -> $MARATHON_HOST:$2"
    marathon::sshpass scp "${_marathon_ssh_opts[@]}" "$1" "$MARATHON_HOST:$2"
}

marathon::ssh::alive() {
    marathon::sshpass ssh -o ConnectTimeout=3 -o BatchMode=no \
        "${_marathon_ssh_opts[@]}" "$MARATHON_HOST" 'echo ok' >/dev/null 2>&1
}

marathon::wait_reachable() {
    local timeout="${1:-90}"
    local deadline=$(( $(date +%s) + timeout ))
    while [ "$(date +%s)" -lt "$deadline" ]; do
        marathon::ssh::alive && return 0
        sleep 2
    done
    marathon::error "device not reachable within ${timeout}s"
    return 1
}

# ── Askpass ─────────────────────────────────────────────────────────
marathon::askpass::ensure() {
    if [ -x /tmp/askpass.sh ]; then
        export SUDO_ASKPASS=/tmp/askpass.sh
        return 0
    fi
    if [ -x "$HOME/.marathon-secrets/askpass.sh" ]; then
        cp "$HOME/.marathon-secrets/askpass.sh" /tmp/askpass.sh
        chmod 700 /tmp/askpass.sh
        export SUDO_ASKPASS=/tmp/askpass.sh
        marathon::debug "restored /tmp/askpass.sh from ~/.marathon-secrets/"
        return 0
    fi
    marathon::error "no askpass — put askpass.sh at ~/.marathon-secrets/ (0700)"
    return 1
}

# ── Help ────────────────────────────────────────────────────────────
marathon::usage() {
    cat >&2 <<'HELP'
marathon — dev CLI for Marathon Shell.

USAGE
  marathon [FLAGS] <verb> [ARGS]

GLOBAL FLAGS
  --device, -d NAME     target device (see 'marathon device list')
  --host, -H HOST       override SSH host (root@marathon.local etc.;
                        MARATHON_IFACE, MARATHON_DRM, MARATHON_PASSWORD_FILE)
  --verbose, -v         debug output
  --quiet, -q           suppress info/step lines
  --help, -h            this help
  --version             tool version

DAILY-DRIVERS (Phase 1)
  status                shell state + hash + device state at a glance
  deploy [--hot|--full] build shell (if src changed) + push binary + verify
  reset                 restart greetd cleanly (sudo on a user@ login)
  wake                  press the power key if the screen is off
  unlock [PIN]          unlock with the quick PIN over D-Bus (default 027602)
  snap [--shell] [LABEL] screenshot the panel (kmsgrab; --shell: the
                        shell's own SIGUSR1 capture)
  logs [-f] [GREP]      tail shell log
  apps                  running app-runners + their cgroup state
  launch APPID          open an app over D-Bus (unlock first)
  qs [show|hide|toggle] drive Quick Settings shade over D-Bus (default show)
  sh '<cmd>'            run any command on device over the muxed conn
                        (also reads a script from stdin / heredoc)
  push <local> <remote> / pull <remote> <local>   scp over the mux

INTERACTION + MEASUREMENT (Phase 2)
  monitor <what>        cgroup | logs | wifi | modem | freq | bl | wakeups
  tap X Y               synthetic tap
  swipe X1 Y1 X2 Y2     synthetic swipe
  power                 synthetic KEY_POWER (test wake path)
  doze enter|exit|status
  freq [--sample N]     cpufreq time-in-state histogram over N seconds
  irqs                  /proc/interrupts delta over 2 seconds
  wakeups               /sys/kernel/debug/wakeup_sources sorted
  cgroup APPID          full per-app cgroup state

SPECIALIST PROBES (Phase 3)
  modem <at CMD|psm|edrx|info|reset>
  wifi <psm|scan>
  gov <ondemand|schedutil|conservative|performance>
  scheduler <disk> <sched>
  fuel-gauge            current, voltage, charge, temp, health
  backlight <val>       set brightness

APP-DEV LIFECYCLE (Phase 4)
  app new NAME          scaffold app from template
  app run [--hot] DIR   local + on-device run
  app package [--sign] DIR
  app validate DIR
  app install FILE
  app watch DIR         auto-repackage + hot-swap on file change
  app registry          list installed marathon apps

DOCTOR (Phase 5)
  doctor [--fix]        check env + auto-heal known failures

DEVICES
  device list           list configured devices
  device current        show active device

  Devices file: ~/.config/marathon-dev/devices.conf
    <name>  <kind>  <ssh-host>  [iface=LINK] [drm=NODE] [pass=FILE] [notes]
    jolla   jp2601  user@192.168.68.73  drm=/dev/dri/card2 pass=~/.jp
    mp01    mp01    root@172.16.42.1    iface=enu1u1 drm=/dev/dri/mp01-display
    q25     q25     user@172.16.42.1    iface=enu1u2 pass=~/.jp
  iface= picks the USB link (phones on USB all answer at 172.16.42.1);
  pass= is a password file, also given to sudo on a user@ login.
HELP
}

cmd_device_list()    { marathon::device::list; }
cmd_device_current() { echo "$MARATHON_DEVICE ($MARATHON_DEVICE_KIND) → $MARATHON_HOST"; }
