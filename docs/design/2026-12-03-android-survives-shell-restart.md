# Android survives a shell restart

**Status:** design. No code yet; implementation follows 26120202.

## Problem

Every shell restart stops Android. That includes a crash, an update that restarts greetd, and `systemctl restart greetd`. The user's open Android apps are killed, and the next Android launch is a cold start: about 9 s on the Jolla, and the boot that could hang until Deckard#20.

Measured on the Jolla on 2026-12-03: after each of 5 `systemctl restart greetd`, Android was `STOPPED` and the next launch booted it. On Q25 phone 1, the 10:09 restart stopped Android, and the F-Droid launch at 10:18 cold-booted it and hit the boot hang.

Two separate things cause it:

1. **The units.** `deckard-session`, `deckard-bridge`, `deckard-camera` and `deckard-sensors` are `PartOf=graphical-session.target`. Stopping the graphical session at a shell restart stops them, and stopping the session stops the container.
2. **The socket.** Even without (1), Android cannot reconnect. The shell creates `$XDG_RUNTIME_DIR/marathon-wayland-0` when it starts and removes it when it exits. Deckard bind-mounts that socket *file*, pinned by descriptor, into the container as `/run/xdg/wayland-0` (`session_config.rs`). When a new shell creates a new socket inode, the container still sees the old, dead one. deckard-runtime notices the inode change and ends the session with exit 75 so systemd restarts it. That is a whole new Android, by design.

The composer HAL can already reconnect. When its connection drops, `wl_conn_thread` parks, and the compose thread reconnects with backoff (`reconnect_display`, patch 0016). It just never gets a socket it can reach again.

## Design: one listening socket for the whole user session

The compositor's listening socket should outlive the compositor. This is the arrangement KWin uses: `kwin_wayland_wrapper` owns the socket and restarts KWin behind it, and clients reconnect to the same socket. Here the owner is a small user service rather than a wrapper, because greetd's login session ends at a shell restart, while the user manager (`systemd --user`) carries on, as it did on every restart in the 12-03 journals.

```
systemd --user
 ├─ marathon-wayland-socket.service   owns %t/marathon-wayland-0 for the whole user session
 │      ▲ hands the listening fd (SCM_RIGHTS) to the shell, same uid only
 ├─ marathon-shell (greetd session)   addSocketDescriptor(fd), never unlinks it
 └─ deckard-session / bridge / camera / sensors   no longer PartOf graphical-session.target
        └─ container: /run/xdg/wayland-0 → the same inode for ever
               composer HAL: connection drops → backoff → reconnects → same socket, new shell
```

### 1. Marathon-Shell: socket holder and shell

- **`marathon-wayland-socket`**, a new small Rust binary in this repo, run as a user service and WantedBy `default.target`:
  - It binds `%t/marathon-wayland-0` (mode 0700) once and keeps the listener open.
  - On `%t/marathon-wayland-socket.ctl` it sends the listener to a peer with the same uid (`SO_PEERCRED`) over `SCM_RIGHTS`.
  - It never accepts on the listener itself, so pending connections queue in the backlog while no shell runs. The composer's backoff keeps retrying anyway.
- **`WaylandCompositor`:**
  - If the holder answers, the shell calls `QWaylandCompositor::addSocketDescriptor(fd)` for the holder's `marathon-wayland-0`.
  - It also sets its own `socketName` to a private, per-instance name, `marathon-wayland-shell-<pid>`, which the apps it launches use as `WAYLAND_DISPLAY`.
  - It needs that name because Qt 6.10's `QWaylandCompositorPrivate::init()` calls `wl_display_add_socket_auto()` whenever no socket name is set, even if descriptors were added. Setting `marathon-wayland-0` as the name would `qFatal`, since the holder already owns that name's lock.
  - `addSocketDescriptor` works before or after `create()`, and does not take ownership of the fd.
  - Clients reach the same compositor through either socket, so nothing else changes for them. Marathon's own apps die with the shell anyway.
  - If the holder is absent (QEMU, tests, an older image), the shell binds `marathon-wayland-0` itself, as it does today.
  - The holder takes libwayland's `marathon-wayland-0.lock` as well as the socket, so nothing else can claim the name.
  - The shell won't unlink the holder's socket on exit. Checked in libwayland's `wayland-server.c`: `wl_display_add_socket_fd` leaves `s->addr` empty, and `wl_socket_destroy` unlinks only when `addr.sun_path` is set. It closes only the shell's own copy of the fd.
- **Android windows on reconnect:** they arrive as windows nobody launched. In `window_mapped` they take the "nobody launched it: a card" path, so they come back as switcher cards without taking the front. `stopped_android_session_discards_only_its_old_surfaces` already covers dropping the old session's surfaces. Nothing new should be needed, but the implementation has to check it on a device.
- **Marathon's own apps:** native and Keel runners exit with the shell, as today. Only Android, which has its own process tree, outlives it.

### 2. Marathon-Deckard

- **Units:** `deckard-session`, `deckard-bridge`, `deckard-camera` and `deckard-sensors` drop `PartOf=graphical-session.target`.
  - `After=graphical-session.target` stays for ordering at first start.
  - They are now WantedBy `default.target`, plus `After=marathon-wayland-socket.service`, so the socket exists before Android starts.
  - They still stop with the user manager at logout and shutdown.
- **deckard-runtime:**
  - The inode check stays as the fallback, and with the holder present the inode no longer changes.
  - If it does change, there is no holder, so the current behaviour (exit 75, new session) is still correct.
  - No container or binder changes.
- **Composer HAL:** no change expected. It reconnects through `wl_conn_reconnect_backoff`. Task connections (`open_task_conn`) are torn down when their connection dies, and open again when the task composites. Verify that a background task that does not composite still gets its card back. If not, the bridge can ask Android to re-post its task list after a reconnect.

### 3. State after the shell comes back

- **Freezer:** the shell freezes Android in the background through the container manager (Phase A/B). A shell that crashed while Android was frozen must not leave it frozen. On start, the shell should apply its current policy: home is in front, so Android is background, its normal state, rather than assuming RUNNING.
- **Display power:** the composer's doze and deactivate state follows `xdg_toplevel` activated states, which a new shell sends afresh. No carried-over state.
- **Launch bookkeeping:** a new shell starts with no pending launches. An Android launch in flight when the shell died is lost, as any app launch is today.

## What is not in scope

- Surviving a reboot or a logout: Android stops with the user manager, as it should.
- Marathon's own apps surviving a shell restart. Their runners are the shell's children, and keeping them is a different problem.

## Testing

On the Jolla and on Q25 phone 1:

1. Open an Android app, `systemctl restart greetd`, and check that Android stays `RUNNING` (`lxc-info`) with the same container init PID. The app's process should be alive, and its card should be back in the switcher within a few seconds. Opening it should be a warm switch (under 1 s), not a 9 s cold start.
2. Kill the shell's process instead of restarting greetd, the way a crash would. The result should be the same.
3. Run 20 rounds of restart then open, recording success and latency, with the 12-03 scripts (`jlaunch`, `jrapid`).
4. Stop the holder (as if there were no holder), and check that the shell binds its own socket and Deckard falls back to a new session (exit 75), as today.
5. Leave the shell restarted while Android is frozen: Android must thaw when its app is opened.

## Risks

- **Backlog:** pending connections in the listener's backlog can overflow if the shell stays down for a long time. The composer retries, so this only costs a retry.
- **The ctl socket:** a client that is not the shell could ask the holder for the fd and serve Wayland itself. Same-uid peers only, and anything running as the user could already bind its own socket and set `WAYLAND_DISPLAY`. So the holder is no new exposure, but the implementation should note it in `docs/SECURITY_MODEL.md`.
- **Checked from source:** Qt's socket setup (qtwayland 6.10) and libwayland's socket cleanup, as described above. What a device still has to show:
  - the composer reconnecting through a backlog;
  - its task connections coming back.
