# packaging/

Everything needed to turn this repo into a bootable Marathon image.
Merged in from `MarathonOS/Marathon-Image` on 2026-08-31; see
[`docs/MONOREPO_MIGRATION.md`](../docs/MONOREPO_MIGRATION.md) for the
history.

| Path | What |
|---|---|
| `packages/` | Alpine aports (below) |
| `pipeline-patches/` | The numbered patch series against upstream postmarketOS duranium, plus `bootstrap.sh` to stage a patched tree. Index: [`pipeline-patches/README.md`](pipeline-patches/README.md) |
| `ota/` | OTA update feed config for A/B images: sysupdate transfer templates and the update signing key's public half (see [`docs/OTA.md`](../docs/OTA.md)) |
| `duranium-overlay-extras/` | Non-patch files the duranium tree needs (the snapshot repo public key, a repack helper) |
| `devices/` | Kernel-config fragments read by `packages/linux-marathon/APKBUILD` (OnePlus 6 / SDM845, generic) |
| `scripts/` | `setup-librem5-recovery.sh` (Librem 5 uuu recovery rig), and the older pmbootstrap CM5 path (`build-cm5-pmbootstrap.sh`, `push-cm5.sh`), superseded by `scripts/build-hackberry-cm5-image.sh` |
| `tools/` | `simg2img.py`, an Android sparse-to-raw converter |

## Aports

| Group | Packages |
|---|---|
| Shell and system | `marathon-shell`, `postmarketos-ui-marathon`, `marathon-base-config`, `marathon-mobile-config`, `marathon-plymouth-theme`, `marathon-boot-logo`, `marathon-keyboard-words`, `marathon-llm`, `marathon-llm-runtime`, `umtp-responder`, `xdg-dbus-proxy` |
| Layers (picked by each device's manifest; [`docs/PORTING.md`](../docs/PORTING.md)) | `marathon-phone`, `marathon-android`, `marathon-carrier` |
| UI framework | `keel-silica` (Sailfish Silica components for Qt 6), `keel-mcp` (MCP server for apps' Keel Actions) |
| Apps and services | `pacific` (browser), `wpewebkit`, `shoal-pilotd` (Pilot's daemon; the app is `marathon-shell`'s `shoal-pilot` subpackage), `shipwright-reef` (Reef, the store), `marathon-shipwright-apps`, `marathon-gnssd`, `marathon-tohd`, `deckard`, `deckard-images` |
| Device overlays | `device-zinwa-q25-marathon`, `device-jolla-jp2601-marathon`, `device-minimal-mp01-marathon`, `device-purism-librem5-marathon`, `device-pine64-pinephone-marathon`, `device-raspberry-pi5-marathon`, `device-hackberrypi-cm5-marathon` (layers on the Pi 5 overlay), `device-oneplus-enchilada-marathon` (dormant) |
| Kernels and boot | `linux-zinwa-q25`, `linux-minimal-mp01`, `linux-mt6858`, `linux-rpi-marathon`, `linux-purism-librem5-marathon`, `linux-postmarketos-allwinner-marathon`, `u-boot-pinephone-marathon`, `linux-marathon` (SDM845) |
| Device support | `device-zinwa-q25`, `device-jolla-jp2601`, `device-minimal-mp01`, `mt6789-platform`, `mt6858-platform`, `q25-connsys-firmware`, `q25-gnss-firmware`, `q25-gpu-render`, `q25-modem`, `upower-q25`, `jp2601-connsys-firmware`, `jp2601-modem`, `librem5-vivante-blobs`, `callaudiod`, `pinephone-callaudiod-marathon` |

`shoal-pilotd`, `shipwright-reef` and `keel-mcp` build from this tree
(`scripts/qemu/lib/build-pilot-apk.sh`), and so does `pacific`
(`scripts/qemu/lib/build-pacific-apk.sh`, from `apps/pacific`).

## Building

Nothing here is invoked directly. The orchestrator is
[`scripts/build-image.sh`](../scripts/build-image.sh), usually through a
wrapper:

```sh
./scripts/build-qemu-image.sh           # qemu-aarch64
./scripts/build-librem5-image.sh        # purism-librem5
./scripts/build-hackberry-cm5-image.sh  # raspberry-pi5 + HackberryPi overlay
./scripts/build-oneplus6-image.sh       # oneplus-enchilada
./scripts/build-image.sh pine64-pinephone
```

It finds this directory itself; `MARATHON_IMAGE_SRC` points a build at an
external packaging tree. It builds the apks in dependency order (cached by
`pkgver-pkgrel`), then the target's `device-<target>-marathon` overlay and
any `*-marathon` kernel or U-Boot fork the overlay depends on, then bakes the
image. Bump `pkgrel` in an aport for the change to reach the next image.

Per-aport builders live in `scripts/qemu/lib/`, e.g.
`./scripts/qemu/lib/build-marathon-shell-apk.sh`.

See [`docs/BUILDING.md`](../docs/BUILDING.md) for a cold-clone walkthrough
and [`docs/IMAGE_BUILD_ARCHITECTURE.md`](../docs/IMAGE_BUILD_ARCHITECTURE.md)
for how the pipeline is shaped.
