#!/usr/bin/env bash
# marathon.d/phase1.sh — daily-drivers.
#
# Subcommands: status, deploy, reset, wake, unlock, snap, logs, apps, launch.
# Each is a Bash function named cmd_<verb>; the dispatcher in
# scripts/marathon looks them up.

# shellcheck source=common.sh
# shellcheck disable=SC2154  # common.sh sets _marathon_*
# common.sh already sourced by dispatcher; declarations available.

# ── sh — arbitrary command over the muxed connection ────────────────
# The escape hatch for novel probes that don't (yet) have a verb. Runs
# on the current --device using the same ControlMaster mux + host
# resolution as every other command, so ad-hoc investigation gets the
# fast persistent connection instead of a fresh SSH login each time.
#
#   marathon sh 'cat /proc/interrupts'         # one command
#   marathon sh                                 # read a script from stdin
#   marathon sh <<'EOF' ... EOF                 # heredoc
#   echo '...' | marathon sh                    # piped script
cmd_sh() {
    if [ $# -gt 0 ]; then
        marathon::ssh "$*"
    elif [ ! -t 0 ]; then
        # No args + stdin is a pipe/heredoc: forward it to a remote shell.
        marathon::ssh 'sh -s'
    else
        marathon::error "usage: marathon sh '<command>'   (or pipe a script to stdin)"
        return 2
    fi
}

# ── push / pull — scp over the muxed connection ─────────────────────
cmd_push() {
    [ $# -lt 2 ] && { marathon::error "usage: marathon push <local> <remote-path>"; return 2; }
    marathon::scp "$1" "$2"
}

cmd_pull() {
    [ $# -lt 2 ] && { marathon::error "usage: marathon pull <remote-path> <local>"; return 2; }
    marathon::debug "scp $MARATHON_HOST:$1 -> $2"
    # shellcheck disable=SC2154  # _marathon_ssh_opts is set in common.sh
    marathon::sshpass scp "${_marathon_ssh_opts[@]}" "$MARATHON_HOST:$1" "$2"
}

# ── status ──────────────────────────────────────────────────────────
cmd_status() {
    marathon::info "device: $MARATHON_DEVICE ($MARATHON_DEVICE_KIND) → $MARATHON_HOST"
    if ! marathon::ssh::alive; then
        marathon::error "unreachable"
        return 1
    fi
    # One SSH round-trip to gather everything.
    marathon::ssh "$_marathon_sysfs"'echo "=== shell ==="
pid=$(pidof marathon-shell-bin 2>/dev/null || echo none)
if [ "$pid" != "none" ]; then
  hash=$(sha256sum /usr/bin/marathon-shell-bin | cut -c1-16)
  uptime_s=$(awk "{print int(\$1)}" /proc/uptime)
  echo "  pid=$pid  hash=$hash  boot-uptime=${uptime_s}s"
else
  echo "  NOT RUNNING"
fi
echo "=== display ==="
if [ -n "$BL" ]; then
  echo "  bl_power=$(cat $BL/bl_power) brightness=$(cat $BL/brightness)/$(cat $BL/max_brightness) actual=$(cat $BL/actual_brightness)"
fi
echo "=== cpu ==="
gov=$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null || echo ?)
cur=$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq 2>/dev/null || echo ?)
load=$(awk "{print \$1}" /proc/loadavg)
echo "  gov=$gov  cur=${cur}kHz  load=$load"
echo "=== battery ==="
if [ -n "$BAT" ]; then
  status=$(cat $BAT/status)
  cap=$(cat $BAT/capacity)
  volt=$(cat $BAT/voltage_now 2>/dev/null || echo 0)
  temp=$(cat $BAT/temp 2>/dev/null) && temp=$(awk -v t=$temp "BEGIN{printf \"%.1f°C\", t/10}")
  echo "  ${cap}%  ${status}  ${temp}  $(awk -v v=$volt "BEGIN{printf \"%.2fV\", v/1000000}")"
fi'
}

# ── deploy ──────────────────────────────────────────────────────────
cmd_deploy() {
    local mode="hot"
    local skip_build=0
    while [ $# -gt 0 ]; do
        case "$1" in
            --hot)  mode=hot; shift ;;
            --full) mode=full; shift ;;
            --skip-build) skip_build=1; shift ;;
            *) marathon::error "deploy: unknown flag $1"; return 2 ;;
        esac
    done

    marathon::askpass::ensure || return 1

    local pkgrel
    pkgrel="$(grep -oE '^pkgrel=[0-9]+' \
        "$MARATHON_IMAGE/packages/marathon-shell/APKBUILD" | cut -d= -f2)"
    marathon::info "target: r$pkgrel · $mode deploy · device $MARATHON_DEVICE"

    local apk
    apk="$(ls -t "$HOME/.local/var/pmbootstrap-work/packages/edge/aarch64/marathon-shell-1.0.0_"*"-r${pkgrel}.apk" 2>/dev/null | head -1)"

    if [ "$skip_build" = "0" ] && [ -z "$apk" ]; then
        marathon::step "no APK for r$pkgrel — building"
        cmd_build_shell || return 1
        apk="$(ls -t "$HOME/.local/var/pmbootstrap-work/packages/edge/aarch64/marathon-shell-1.0.0_"*"-r${pkgrel}.apk" 2>/dev/null | head -1)"
    fi
    [ -n "$apk" ] || { marathon::error "no APK found for r$pkgrel"; return 1; }
    marathon::debug "apk: $apk"

    # Extract to scratch.
    local extract="$MARATHON_SCRATCH/apk-r$pkgrel"
    if [ ! -f "$extract/usr/bin/marathon-shell-bin" ]; then
        mkdir -p "$extract"
        tar -xzf "$apk" -C "$extract" 2>/dev/null || true
    fi
    local local_bin="$extract/usr/bin/marathon-shell-bin"
    [ -f "$local_bin" ] || { marathon::error "APK extract missing binary"; return 1; }
    local local_hash
    local_hash="$(sha256sum "$local_bin" | cut -c1-16)"

    marathon::step "push binary to device (r$pkgrel · $local_hash)"
    marathon::scp "$local_bin" '/tmp/marathon-shell-bin.new' >/dev/null

    marathon::step "atomic replace + restart greetd"
    # Let the compositor run its normal app shutdown before greetd tears the
    # session down.  The session entry point also retires frozen Flatpak scopes
    # as a hard backstop for clients that cannot acknowledge the close.
    marathon::ssh::root 'mv /tmp/marathon-shell-bin.new /usr/bin/marathon-shell-bin && chmod 755 /usr/bin/marathon-shell-bin || exit; marathon-remote close >/dev/null 2>&1 || true; systemctl restart greetd' >/dev/null

    marathon::step "wait for shell up"
    local deadline=$(( $(date +%s) + 30 ))
    while [ "$(date +%s)" -lt "$deadline" ]; do
        if marathon::ssh 'pidof marathon-shell-bin' >/dev/null 2>&1; then
            local remote_hash
            remote_hash="$(marathon::ssh 'sha256sum /usr/bin/marathon-shell-bin | cut -c1-16' 2>/dev/null)"
            if [ "$remote_hash" = "$local_hash" ]; then
                marathon::success "deployed r$pkgrel · hash $local_hash · shell up"
                return 0
            fi
        fi
        sleep 1
    done
    marathon::error "shell didn't come up cleanly"
    return 1
}

# Build the shell APK via pmbootstrap. Called by deploy when needed.
cmd_build_shell() {
    marathon::askpass::ensure || return 1
    local pkgrel
    pkgrel="$(grep -oE '^pkgrel=[0-9]+' \
        "$MARATHON_IMAGE/packages/marathon-shell/APKBUILD" | cut -d= -f2)"
    marathon::info "build shell r$pkgrel from $MARATHON_SRC"
    # Keep pmbootstrap's aports in sync with ours.
    cp "$MARATHON_IMAGE/packages/marathon-shell/APKBUILD" \
       "$HOME/pmaports-upstream/main/marathon-shell/APKBUILD"
    pmbootstrap -y build --force marathon-shell \
        --arch=aarch64 --src="$MARATHON_SRC" 2>&1 | tail -5
}

# ── reset ───────────────────────────────────────────────────────────
cmd_reset() {
    marathon::info "restart greetd (safer than pkill)"
    marathon::ssh::root 'marathon-remote close >/dev/null 2>&1 || true; systemctl restart greetd'
    marathon::step "wait for shell"
    marathon::wait_reachable 30 || return 1
    local deadline=$(( $(date +%s) + 20 ))
    while [ "$(date +%s)" -lt "$deadline" ]; do
        marathon::ssh 'pidof marathon-shell-bin' >/dev/null 2>&1 && \
            { marathon::success "shell back up"; return 0; }
        sleep 1
    done
    marathon::error "shell didn't respawn"
    return 1
}

# ── wake ────────────────────────────────────────────────────────────
# The power key, as a person wakes it: the shell owns the display, so
# writing the backlight behind it lit nothing while the panel was off.
cmd_wake() {
    if [ "$(marathon::ssh "$_marathon_sysfs"'echo $PANEL')" = On ]; then
        marathon::success "screen already on"
        return 0
    fi
    cmd_power
}

# ── unlock ──────────────────────────────────────────────────────────
# shellcheck disable=SC2120  # called with 0 or 1 arg (PIN override)
cmd_unlock() {
    local pin="${1:-$MARATHON_PIN}"
    case "$pin" in ""|*[!0-9]*) marathon::error "PIN must be digits"; return 2 ;; esac
    marathon::info "unlock (PIN len=${#pin})"
    local out
    out="$(marathon::bus call org.marathonos.Shell /org/marathonos/Shell/Security org.marathonos.Shell.Security1 AuthenticateQuickPIN s "$pin" 2>&1)" || {
        marathon::error "unlock failed: ${out:-<no reply>}"
        return 1
    }
    marathon::success "PIN sent — verify with 'marathon snap'"
}

# ── snap ────────────────────────────────────────────────────────────
# What the panel shows, read from the display's DRM node (drm=, else the
# card with a connected connector) by kmsgrab, which needs root. --shell
# has the shell draw its own scene instead (SIGUSR1, marathon-remote).
cmd_snap() {
    local shell=0
    if [ "${1:-}" = --shell ]; then shell=1; shift; fi
    local label="${1:-snap-$(date +%H%M%S)}"
    local out="$MARATHON_SCRATCH/$label.png"
    local remote=/tmp/marathon-cli-kms.png
    mkdir -p "$MARATHON_SCRATCH"
    if [ "$shell" = 1 ]; then
        remote=/tmp/marathon-cli-shell.png
        marathon::ssh "marathon-remote screenshot $remote" >/dev/null || return 1
    else
        marathon::ssh::root "DRM='${MARATHON_DRM:-}'"'
if [ -z "$DRM" ]; then
  for c in /sys/class/drm/card*-*; do
    [ "$(cat "$c/status")" = connected ] && { c=${c##*/}; DRM=/dev/dri/${c%%-*}; break; }
  done
fi
rm -f '"$remote"'
ffmpeg -nostdin -hide_banner -loglevel error -device "$DRM" -f kmsgrab -i - -frames:v 1 -vf hwdownload,format=bgr0 '"$remote"' && chmod 644 '"$remote" || {
            marathon::error "kmsgrab failed (screen off? try 'marathon snap --shell')"
            return 1
        }
    fi
    local raw="$MARATHON_SCRATCH/.$label.raw.png"
    marathon::sshpass scp "${_marathon_ssh_opts[@]}" "$MARATHON_HOST:$remote" "$raw"
    magick "$raw" -strip -define png:color-type=6 "$out" 2>/dev/null \
        || convert "$raw" -strip "$out" 2>/dev/null
    rm -f "$raw"
    if [ -f "$out" ]; then
        marathon::success "$out ($(stat -c %s "$out") B)"
    else
        marathon::error "snap failed"
        return 1
    fi
}

# ── logs ────────────────────────────────────────────────────────────
cmd_logs() {
    local follow=0
    local grep_pattern=""
    while [ $# -gt 0 ]; do
        case "$1" in
            -f|--follow) follow=1; shift ;;
            --warnings) grep_pattern="WARNING"; shift ;;
            *) grep_pattern="$1"; shift ;;
        esac
    done

    local cmd='cat /home/user/.marathon/crash.log 2>/dev/null | grep -vE "\\[AppRunner stderr\\]"'
    [ -n "$grep_pattern" ] && cmd="$cmd | grep -iE \"$grep_pattern\""
    if [ "$follow" = "1" ]; then
        cmd='tail -Fn 20 /home/user/.marathon/crash.log 2>/dev/null | grep -vE "\\[AppRunner stderr\\]"'
        [ -n "$grep_pattern" ] && cmd="$cmd | grep -iE \"$grep_pattern\" --line-buffered"
        marathon::info "tailing shell log (Ctrl-C to stop)"
        marathon::ssh "$cmd"
    else
        marathon::ssh "$cmd | tail -30"
    fi
}

# ── apps ────────────────────────────────────────────────────────────
cmd_apps() {
    marathon::ssh 'echo "  APP-ID       PID       UCLAMP  FREEZE  PROCS  STATE"
for CG in /sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service/marathon.slice/marathon-apps/marathon-app-*/; do
  a=$(basename "$CG" | sed s/marathon-app-//)
  u=$(cat "$CG"/cpu.uclamp.min 2>/dev/null | cut -d. -f1)
  f=$(cat "$CG"/cgroup.freeze 2>/dev/null)
  procs=$(cat "$CG"/cgroup.procs 2>/dev/null)
  pid="-"
  n=0
  if [ -n "$procs" ]; then
    pid=$(echo "$procs" | head -1)
    n=$(echo "$procs" | wc -l)
  fi
  state="idle"
  if [ "$n" != "0" ]; then
    if [ "$f" = "1" ]; then state="frozen"
    elif [ "${u:-0}" -ge 30 ]; then state="foreground"
    else state="background"
    fi
  fi
  printf "  %-12s %-9s %-7s %-7s %-6s %s\n" "$a" "$pid" "${u:-0}" "${f:-0}" "$n" "$state"
done'
}

# marathon qs [show|hide|toggle] — drive the Quick Settings shade over D-Bus.
# Top-edge touch injection never reaches the shell's statusBarDragArea, so the
# shade is otherwise undriveable from the host. Calls the shell's NavigationObject
# on the user session bus (org.marathonos.Shell.Navigation1). Default: show.
cmd_qs() {
    local action="${1:-show}"
    local method
    case "$action" in
        show)   method="ShowQuickSettings" ;;
        hide)   method="HideQuickSettings" ;;
        toggle) method="ToggleQuickSettings" ;;
        *) marathon::error "usage: marathon qs [show|hide|toggle]"; return 2 ;;
    esac
    marathon::info "qs $action → $method"
    local out
    out="$(marathon::bus call org.marathonos.Shell /org/marathonos/Shell/Navigation org.marathonos.Shell.Navigation1 "$method" 2>&1)"
    # NavigationObject returns a bool; busctl prints 'b true' on success.
    if printf '%s' "$out" | grep -q 'b true'; then
        marathon::success "quick settings: $action"
    else
        marathon::error "qs $action failed: ${out:-<no reply>}"
        return 1
    fi
}

# ── launch APPID ───────────────────────────────────────────────────
# Navigation1.LaunchApp, as a tap on the app's icon. It does not unlock.
cmd_launch() {
    local app="${1:-}"
    case "$app" in
        ""|*[!A-Za-z0-9._-]*) marathon::error "usage: marathon launch <appId>"; return 2 ;;
    esac
    marathon::info "launch $app"
    local out
    out="$(marathon::bus call org.marathonos.Shell /org/marathonos/Shell/Navigation org.marathonos.Shell.Navigation1 LaunchApp s "$app" 2>&1)"
    if [ "$out" = "b true" ]; then
        marathon::success "$app launched"
    else
        marathon::error "launch $app failed: ${out:-<no reply>}"
        return 1
    fi
}
