<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/assets/png/marathon-lockup-horizontal-1200.png">
    <img src="docs/brand/assets/png/marathon-lockup-horizontal-ink-1200.png" alt="Marathon" width="360">
  </picture>

  # Marathon Shell

  **A Wayland compositor and mobile shell for Linux phones**

  [Watch Demo Video](github-media/Screencast%20From%202025-11-09%2004-01-02.mp4)
</div>

---

Marathon Shell is the compositor, shell and app platform of Marathon OS, a
touch-first Linux phone OS built on postmarketOS. One Qt 6 process is both
the Wayland compositor and the shell UI. Marathon's own apps are written
against Keel (Sailfish Silica for Qt 6); native GTK, libadwaita and KDE apps,
usually Flatpaks, run beside them and follow the same theme, scale and
gestures. Android apps run through Deckard as Marathon apps, with microG in
place of Google Play services. The repository also holds the Rust services
and the image pipeline under `packaging/`.

**New here?** [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) goes from
download to a working phone. Zinwa Q25 images are on
[the Releases page](https://github.com/patrickjquinn/Marathon-Shell/releases).

## Gallery

| | |
|:---:|:---:|
| <img src="screenshots/screen0.png" width="400" alt="App grid"> | <img src="screenshots/screen1.png" width="400" alt="Task switcher with live covers"> |
| <img src="screenshots/screen2.png" width="400" alt="Hub: notifications and weather"> | <img src="screenshots/screen3.png" width="400" alt="Hub weather sheet"> |
| <img src="screenshots/screen4.png" width="400" alt="Quick settings"> | <img src="screenshots/screen5.png" width="400" alt="Lock screen"> |
| <img src="screenshots/screen6.png" width="400" alt="Pacific browser"> | <img src="screenshots/screen7.png" width="400" alt="Native app (Shortwave, a Flatpak)"> |
| <img src="screenshots/screen8.png" width="400" alt="Android app (F-Droid) through Deckard"> | <img src="screenshots/screen9.png" width="400" alt="Phone: the dialer"> |
| <img src="screenshots/screen10.png" width="400" alt="Settings: Android apps"> | |

Screenshots are from the Zinwa Q25 (720x720).

## Architecture

| Part | Where | What it is |
|---|---|---|
| Compositor and shell | `shell/` | Qt 6 (QtWaylandCompositor) compositor and the QML shell UI in one process. Owns the gestures, Hub, task switcher, lock screen, quick settings, keyboard and the shell's D-Bus services (`org.marathonos.Shell`). |
| UI framework | `marathon-silica/`, `packaging/packages/keel-silica` | Keel, Shipwright's Sailfish Silica for Qt 6, used unmodified, plus `Marathon.Silica`: accessibility, keyboard operation and the components Silica lacks. The shell and every bundled app use it. |
| App runner | `tools/marathon-app-runner/` | `marathon-app-runner` and `marathon-keel-host` run each app in its own process and bubblewrap sandbox, with `Marathon.Platform` exposing the shell's services. |
| App platform | `crates/marathon-apps/` (and its `marathon-dev`) | `.marathon` packages: packaging, minisign signing, verification, install, discovery. |
| Data services | `crates/` | `marathon-telephonyd` (calls, SMS/MMS, call history), `marathon-davd` (contacts, CalDAV/CardDAV sync), `marathon-medialibd` (media library), `marathon-maild` (mail, with OAuth). |
| Android apps | [Marathon-Deckard](https://github.com/patrickjquinn/Marathon-Deckard), `packaging/packages/deckard` | Deckard: an Android runtime written in Rust that replaces Waydroid's Python tools and its C++ bridge. `deckard-containerd` runs the LXC container, `deckard-runtime` the session, and `deckard-bridge` joins Android to the shell (windows, keyboard, notifications, media, permissions, sharing). It runs LineageOS 20 (Android 13) today; its own LineageOS 23.2 image is being built. The aport pins a Marathon-Deckard commit. |
| Rust services | `crates/` | `marathon-audiod`, `marathon-weatherd`, `marathon-store-handler`, `marathon-apps`, `marathon-gnssd`, `marathon-power-profiles` and the data services above. |
| Image pipeline | `packaging/`, `scripts/build-image.sh` | Alpine/postmarketOS aports and the duranium/mkosi pipeline that builds device images. |

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for more.

## Features

**Shell**
- Gestures from the bottom pill: swipe left for back, right for forward,
  a short swipe up for home, a long swipe up for the task switcher, a pull
  down for quick settings. A swipe in from the left edge peeks at the Hub.
- Hub: notifications and messages in one place, with a weather card and a
  weather sheet (hourly chart, places).
- Task switcher with live app covers (Silica `CoverBackground`).
- The status bar and the gesture bar sample the pixels under them and
  switch to dark icons over light content and light icons over dark. The
  GPU readback is asynchronous and runs only on frames the shell draws
  anyway, at most four rounds a second.
- Ambience: scheme, accent and wallpaper-derived colours, applied to the
  shell, Keel apps and native apps.
- Built-in keyboard (not Qt VirtualKeyboard) with Hunspell prediction,
  autocorrect and layouts per input type. Marathon.Silica adds keyboard operation for hardware keyboards.
- Hardware keyboards: speed keys open an app from a letter (Settings ›
  Keyboard › Speed keys), and Settings › Keyboard › Key remapping gives any
  key another key's job, an app or an action, everywhere including Android
  apps. On the Q25 the trackpad steps through Marathon apps and leaves any
  app for Active Frames and the Hub.
- Touch and frame timing after Android's Project Butter: the compositor
  latches each frame 8 ms after the vblank and calls clients back at it,
  the shell and apps resample touch at frame time, input raises a CPU
  floor for 1.5 s, and flings follow Pacific's physics (release speed over
  the last 50 ms, carried flings). See
  [docs/perf/SCROLLING.md](docs/perf/SCROLLING.md).
- Per-device profiles (DPI, panel, quirks) from
  `/etc/marathon/device-profile.conf`; see
  [docs/DEVICE_OVERLAYS.md](docs/DEVICE_OVERLAYS.md).

**Apps** (`apps/`): Browser, Calculator, Calendar, Camera, Clock, Email,
Gallery, Maps, Messages, Music, Notes, Phone, Settings, Store, Terminal.
Images also ship Pilot, Marathon's assistant (`apps/pilot`, `crates/pilotd`),
Reef, the store that will replace Store (`apps/reef`, `crates/reef-backend`;
it browses Reef's catalogue and does not install yet), and Pacific (Shipwright's WPE-based browser, the default for web links when
installed). The Store installs
Flatpaks from Flathub through `marathon-store-handler`.

**App lifecycle**
- A warm runner pool keeps pre-initialised `marathon-app-runner`
  spares, with and without the user directories, so a launch adopts one
  instead of starting cold (`RUNNER_POOL` in the device profile).
- Background apps are frozen with the cgroup v2 freezer and thawed when
  brought back; memory pressure (PSI) drives OOM priority and
  kill-oldest-frozen.
- Apps cannot starve the shell of memory or disk: the shell's cgroup has
  a 400 MB `memory.low` floor, SD and eMMC use the BFQ scheduler (under a
  heavy app writer the shell's fsyncs take about 0.5 s instead of 10 s),
  and crash dumps are capped at 64 MB and written at idle priority.
- Native apps get back and forward from the gesture bar through the input
  their toolkit already handles. See
  [docs/NATIVE_APP_LIFECYCLE.md](docs/NATIVE_APP_LIFECYCLE.md).

**Native apps**
- GTK 3, GTK 4/libadwaita and KDE apps, Flatpak or not, take the ambience
  through the xdg-desktop-portal Settings backend the shell implements,
  plus toolkit files exposed to Flatpaks by override. See
  [docs/NATIVE_APP_THEMING.md](docs/NATIVE_APP_THEMING.md).
- They are drawn at the panel's physical scale through
  `wp_fractional_scale_v1` and `wl_output.scale`. See
  [docs/NATIVE_APP_SCALE.md](docs/NATIVE_APP_SCALE.md).
- QML-only Sailfish OS apps run on Keel through `sailfish-qml`;
  `marathon-sailfish-install` installs their RPMs. This is tested on a host
  only, not yet on a device.

**Android apps** (Deckard)
- Each Android task is its own Marathon window and switcher card, with no
  Android chrome; back, the keyboard, the ambience colours and media
  controls are Marathon's.
- Notifications arrive in the Hub, with inline reply. Permission prompts
  are drawn by Marathon; each Android app's permissions, notifications and
  special access are in Settings > Android apps.
- microG (GmsCore and its Play Store stub) gives apps Google push (FCM)
  without a Google account, and location comes from Marathon's GeoClue.
  It costs about 120 MB of memory and no boot time; it can be turned off
  in Settings, and the Store warns about apps that need it.
- The Store says before install whether an Android app will run here (for
  example, "Needs a phone radio"). Gallery shows the photos Android apps
  save to the shared folders.
- On the HackberryPi the host side uses 7 MB (bridge) and 2.5 MB each
  (container manager, session) of proportional memory, against 14 MB for
  the C++ bridge and 23 MB for each Python Waydroid process it replaced.
  All three daemons sleep at idle (0 wakeups per second).
- Android apps are known to the shell as `deckard.<package>`; an upgrade
  from a Waydroid install moves Android's data with `deckard-migrate`,
  which can be rolled back.
- See [docs/ANDROID_APPS.md](docs/ANDROID_APPS.md) and the
  [Marathon-Deckard docs](https://github.com/patrickjquinn/Marathon-Deckard/tree/main/docs).

**System services**
- Network (NetworkManager), power and battery (UPower), Bluetooth (BlueZ),
  modem, calls and SMS (ModemManager, mmsd-tng), audio (PipeWire), sensors
  (iio-sensor-proxy), mail (`marathon-maild`, with OAuth).
- Location: the shell is GeoClue's agent
  (`crates/marathon-shell-native/src/location.rs`). The shell, the weather service and
  the portal locate freely; any other app needs the location permission.
- Audio: `marathon-audiod` (Rust) serves `org.marathonos.Audio` on the
  session bus, a PipeWire client for volume, mute, default devices and
  per-app streams. Routing, call audio included, is WirePlumber's policy
  (`crates/marathon-audiod/data/wireplumber/`). Each media role (media,
  notifications, alarms, ringtones, calls, alerts) plays through its own
  WirePlumber loopback with its own level; the media volume is the
  Multimedia role's, and the device stays at full level.
- Weather: `marathon-weatherd` (Rust) serves `org.marathonos.Weather` on the
  session bus, with forecasts from MET Norway, place names from OpenStreetMap
  Nominatim and the position from GeoClue.
- Pilot: the shell's `PilotClient` talks to pilotd (`crates/pilotd`), Pilot's
  session service (`org.shipwright.Pilot`, packaged as `shoal-pilotd`), which
  answers with a model on the phone (`marathon-llm`); the Pilot app
  (`apps/pilot`, `shoal-pilot`) opens over the app on screen. `keel-mcp`
  (`crates/keel-mcp`) exposes the apps' Keel Actions to it.
- Push through UnifiedPush; doze turns the display off and cuts standby
  power.

## Devices

| Device | Build | Status |
|---|---|---|
| Zinwa Q25 | `scripts/build-zinwa-q25-image.sh` | Released: flashable images on [Releases](https://github.com/patrickjquinn/Marathon-Shell/releases), over-the-air updates from [marathon-updates](https://github.com/patrickjquinn/marathon-updates/releases). MediaTek Helio G99 (MT6789), 720x720 panel, QWERTY keyboard. Install with [docs/install/ZINWA_Q25.md](docs/install/ZINWA_Q25.md). |
| Jolla Phone (2026) | `scripts/build-jolla-jp2601-image.sh` | Developer builds on [Releases](https://github.com/patrickjquinn/Marathon-Shell/releases) and the developer update channel. MediaTek MT6858, Mali-G610 (Panthor). Install with [docs/install/JOLLA_JP2601.md](docs/install/JOLLA_JP2601.md). |
| Minimal Phone MP01 | `scripts/build-minimal-mp01-image.sh` | Bring-up. MediaTek Helio G99 (MT6789) like the Q25, with an e-paper panel and a keyboard. See [devices/minimal/mp01/README.md](devices/minimal/mp01/README.md) and [FLASHING.md](devices/minimal/mp01/FLASHING.md). |
| Purism Librem 5 | `scripts/build-librem5-image.sh` | Primary phone. U-Boot boot script path; flash with `scripts/flash/flash-librem5.sh`. |
| PINE64 PinePhone | `scripts/build-image.sh pine64-pinephone` | Boots through U-Boot on the Librem 5's path, with an MBR image and U-Boot at 8 KiB; write the `.raw` to an SD card. |
| HackberryPi CM5 | `scripts/build-hackberry-cm5-image.sh` | Raspberry Pi CM5 with a 720x720 panel and a physical keyboard. The test device for Android apps and the scrolling work. Layers `device-hackberrypi-cm5-marathon` on the Pi 5 base. Flash with `scripts/flash/flash-hackberry-cm5.sh`. |
| Raspberry Pi 5 / CM5 | `scripts/build-image.sh raspberry-pi5` | Base port without the HackberryPi enclosure. |
| QEMU aarch64 | `scripts/build-qemu-image.sh` | Developer simulator with GL (virgl). |
| OnePlus 6 (enchilada) | `scripts/build-oneplus6-image.sh` | Dormant: the overlay is kept but not maintained or tested. |

Each device is described by `devices/<vendor>/<codename>/device.toml`, which
picks its layers from the shared base; its `packaging/packages/device-*-marathon`
package holds only hardware. See [docs/PORTING.md](docs/PORTING.md) and
[docs/DEVICE_SUPPORT.md](docs/DEVICE_SUPPORT.md).

## Building an image

Every image is built by `scripts/build-image.sh <device>`; the
`scripts/build-<device>-image.sh` wrappers call it with the right device.
Never run mkosi directly: the orchestrator does partition and boot work
that mkosi alone does not.

```bash
git clone https://github.com/patrickjquinn/Marathon-Shell.git
cd Marathon-Shell
./scripts/build-qemu-image.sh --boot
```

In order, `build-image.sh`:

1. Checks host tools (podman, qemu, EFI firmware) and prints install hints.
2. Clones `postmarketos-duranium` and a pinned mkosi into
   `~/.cache/marathon-build/`, and applies the patch series in
   `packaging/pipeline-patches/` through its `bootstrap.sh`.
   The duranium tree there is generated; change it with a new patch.
3. Builds the local apks in rootless podman, skipping any whose cached
   version matches its APKBUILD: marathon-base-config,
   marathon-plymouth-theme, keel-silica, wpewebkit, keel-mcp, shoal-pilotd,
   shipwright-reef, marathon-keyboard-words, marathon-llm, pacific,
   marathon-shipwright-apps, deckard, marathon-shell, marathon-mobile-config,
   postmarketos-ui-marathon, then the device's layers and overlay (chosen by
   its `devices/<vendor>/<codename>/device.toml`, see
   [docs/PORTING.md](docs/PORTING.md)) and any kernel or U-Boot fork it
   depends on. Pilot, Reef and keel-mcp build from this tree;
   Pacific from the Shipwright commit its APKBUILD pins, or from
   `~/Developer/Shipwright` when present.
4. Bakes the image with duranium's `scripts/build-image.py`. Output lands
   in `~/.cache/marathon-build/duranium/mkosi.output/<device>_marathon_edge/`.
5. For QEMU only, `--boot` / `--verify` boot it.

QEMU modes:

- no flag: build only.
- `--boot`: build, then boot with GL. A GTK window when a display is
  available, otherwise VNC on `127.0.0.1:5905`.
- `--boot-only`: boot the last image without rebuilding.
- `--verify`: headless boot plus the mail verification harness; exits with
  its result.

SSH into the guest with `sshpass -p marathon ssh -p 2233 root@127.0.0.1`.
`FORCE_REBUILD=1` drops the cached apks; `--help` lists the other
overrides. Full recipe: [docs/BUILDING.md](docs/BUILDING.md) and
[docs/IMAGE_BUILD_ARCHITECTURE.md](docs/IMAGE_BUILD_ARCHITECTURE.md).

## Developing on a host

The shell also runs nested on a Linux desktop for development.

### Dependencies

- CMake, Ninja, a C++ compiler, and Rust (`cargo`; `crates/` is part of the
  build).
- Qt 6 (devices run 6.11): Base (with private headers), Declarative,
  Wayland (compositor), Multimedia, Svg, Sensors, Positioning, WebSockets,
  Speech; Location optional. Mail and Maps run Pacific's WPE WebKit
  view (`Shipwright.Pacific.WebView`) on the device.
- Keel: the `keel-silica` package, or a Shipwright build named by
  `KEEL_QML` (for example `KEEL_QML=$HOME/Developer/Shipwright/build/keel/qml`).
- linux-pam, hunspell, PipeWire (and libclang for its Rust bindings),
  wayland, libdrm, libinput, eudev, D-Bus.

The canonical list is the `makedepends` of
[packaging/packages/marathon-shell/APKBUILD](packaging/packages/marathon-shell/APKBUILD).
[docs/FEDORA_SETUP.md](docs/FEDORA_SETUP.md) covers host setup.

### Build and run

```bash
./scripts/build-all.sh install   # shell, then apps into ~/.local/share/marathon-apps
./run.sh                         # incremental build and run
CLEAN=1 ./run.sh                 # clean rebuild
./scripts/build-apps.sh          # apps only
cmake --build build              # shell only
```

The shell binary is `build/shell/marathon-shell-bin`.

### System setup

`./scripts/setup-system.sh` (sudo) installs runtime packages, the PAM file,
the backlight udev rule, an rtprio limit, a `marathon-shell.service` and
group memberships. The rtprio limit is what grants real-time scheduling;
the script does not `setcap` the shell (see the warning below).
`./scripts/install-pam-config.sh`
installs only the PAM file (`/etc/pam.d/marathon-shell`: pam_unix; the
shell does fingerprint and lockout itself); without it the lock screen
cannot authenticate.

For kernel wakelocks on a host, make `/sys/power/wake_lock` and
`/sys/power/wake_unlock` writable with a udev rule; `run.sh` offers to do it
for the current boot. Alarms wake a suspended device through systemd timers
(`docs/BACKGROUND_WORK.md`), not by writing the RTC. Without wakelocks the shell falls back to
systemd-logind inhibitors. Do not `setcap` the shell binary: file
capabilities make the process AT_SECURE and break its session-bus D-Bus.

### Logs and debugging

- On a device the session runs the shell under `systemd-cat`, so its log is
  in the journal: `journalctl -t marathon-shell`.
- Release builds (the device packages) compile out `qDebug` and `qInfo`,
  so only warnings and errors reach the journal. In a non-Release build
  `MARATHON_DEBUG=1` turns on debug output; `QT_LOGGING_RULES` works as
  usual.
- The shell also appends to `~/.marathon/crash.log`.
- `scripts/marathon` drives a device over SSH (see
  [docs/DEV_CLI.md](docs/DEV_CLI.md)); `scripts/hot-deploy.sh` pushes shell
  changes without a reflash.

Checks: `./scripts/lint.sh`, `./scripts/validate-qml.sh`,
`tests/lint/check-silica-imports.sh`, and the tests under `tests/` and
`apps/*/tests/`.

## Writing apps

Apps are QML on Keel. Start from `apps/template` (page, pulley menu, list
with context menu, cover, `Nemo.Configuration` storage, tests); `apps/notes`
is a fuller example. Every QML file imports `Sailfish.Silica 1.0` then
`Marathon.Silica 1.0`; the shell's services come from
`import Marathon.Platform 1.0`. Rules and the old MarathonUI-to-Keel
mapping: [docs/KEEL_APP_MIGRATION.md](docs/KEEL_APP_MIGRATION.md).

```qml
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0

ApplicationWindow {
    appId: "myapp"
    initialPage: Component {
        Page {
            PageHeader { title: qsTr("My App") }
        }
    }
}
```

Each app has a `manifest.json` (id, name, version, icon, entryPoint,
permissions; JSON Schema in `schemas/`, explained in
[docs/APP_MANIFEST_SCHEMA.md](docs/APP_MANIFEST_SCHEMA.md)).
Permissions are granted per app by the shell (`org.marathonos.Shell.Permissions1`)
and can be reviewed in Settings; see [docs/PERMISSION_GUIDE.md](docs/PERMISSION_GUIDE.md).

### marathon-dev

```bash
marathon-dev init myapp                    # new app from the template
marathon-dev package apps/myapp --key ~/.minisign/minisign.key
                                           # build and sign a .marathon package
marathon-dev sign myapp.marathon [key]     # sign an existing package
marathon-dev verify myapp.marathon         # check its signature
marathon-dev lint apps/myapp               # check the manifest contract
marathon-dev install myapp.marathon        # install locally
```

A `.marathon` package is a ZIP with the app files and `manifest.json`, and
needs a minisign signature over the whole archive beside it
(`myapp.marathon.minisig`). The installer checks it before opening the
archive and refuses unsigned packages unless `MARATHON_ALLOW_UNSIGNED=1` is
set for development. At install time every declared permission is shown, and
an update that adds permissions waits for the user's consent. See
[docs/CODE_SIGNING_GUIDE.md](docs/CODE_SIGNING_GUIDE.md) and
[docs/PUBLISHING_GUIDE.md](docs/PUBLISHING_GUIDE.md).

## Native apps

Native apps connect to the compositor's Wayland socket and are shown
through `WaylandShellSurfaceItem`. The shell finds them from `.desktop`
files in the standard locations, including Flatpak exports. Native
packages run unconfined, as trusted system software; Flatpaks keep
Flatpak's sandbox ([docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md)).
GApplication `.desktop` entries are rewritten to run the binary
directly. Snaps may need
`snap connect APP:wayland :wayland`. XWayland is not supported.

## Project structure

```
Marathon-Shell/
├── shell/              compositor + shell (C++ in src/, QML in qml/)
├── marathon-silica/    Marathon.Silica, on top of Keel's Sailfish.Silica
├── crates/             Rust: shell core, data services (telephony, DAV, media,
│                       mail), apps (packages, install, marathon-dev), audiod, ...
├── keel-silica/        Keel: Sailfish Silica for Qt 6
├── apps/               bundled apps (+ template/)
├── tools/              app runner, update channel, bug report, devices.py,
│                       sailfish-qml, sailfish-install
├── devices/, socs/     device and SoC manifests
├── marathon-icon-theme/, marathon-fonts/
├── packaging/          aports, pipeline patches, device overlays
├── platforms/          per-platform session files and drivers
├── scripts/            image build, flash, device CLI, dev helpers
├── tests/              shell, core, keyboard, ui, e2e, lint
└── docs/
```

## Documentation

- [Getting started](docs/GETTING_STARTED.md), [Installing on the Zinwa Q25](docs/install/ZINWA_Q25.md), [Over-the-air updates](docs/OTA.md)
- [Building](docs/BUILDING.md), [Image build architecture](docs/IMAGE_BUILD_ARCHITECTURE.md), [Device support](docs/DEVICE_SUPPORT.md), [Device overlays](docs/DEVICE_OVERLAYS.md)
- [Architecture](docs/ARCHITECTURE.md), [UI design system](docs/UI_DESIGN_SYSTEM.md), [Coding rules](docs/CODING_RULES.md)
- [App development](docs/APP_DEVELOPMENT.md), [Keel app migration](docs/KEEL_APP_MIGRATION.md), [Permissions](docs/PERMISSION_GUIDE.md)
- [Native app theming](docs/NATIVE_APP_THEMING.md), [scale](docs/NATIVE_APP_SCALE.md), [lifecycle](docs/NATIVE_APP_LIFECYCLE.md)
- [Android apps](docs/ANDROID_APPS.md), [Scrolling and frame pacing](docs/perf/SCROLLING.md)
- [Developer CLI](docs/DEV_CLI.md), [Testing on device](docs/TESTING_ON_DEVICE.md), [RT scheduling](docs/RT_SCHEDULING.md)

## Contributing

Follow [docs/CODING_RULES.md](docs/CODING_RULES.md) and
[CONTRIBUTING.md](CONTRIBUTING.md). Edit sources in the repo, never the
installed copies under `~/.local/share/marathon-apps/`, and never the
generated duranium tree under `~/.cache/marathon-build/`.

## License

Apache License 2.0. See [LICENSE](LICENSE). Some apps carry their own: Maps is GPL-3.0-or-later ([apps/maps/LICENSE.GPL-3.0-or-later](apps/maps/LICENSE.GPL-3.0-or-later)), and the Camera's capture, settings and gallery QML is BSD-3-Clause ([apps/camera/LICENSE.BSD-3-Clause](apps/camera/LICENSE.BSD-3-Clause)).

The Jolla Phone's CONNSYS firmware in [packaging/packages/jp2601-connsys-firmware](packaging/packages/jp2601-connsys-firmware) is proprietary MediaTek/Jolla firmware, redistributed unmodified from the phone's stock vendor partition so its own radios work; see [LICENSE.firmware](packaging/packages/jp2601-connsys-firmware/LICENSE.firmware).

## Acknowledgments

Inspired by BlackBerry 10 and Sailfish OS. Built on Qt 6, Keel and
postmarketOS.
