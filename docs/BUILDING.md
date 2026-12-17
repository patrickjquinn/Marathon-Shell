# Building a Marathon OS image

Every image is built by one orchestrator, `scripts/build-image.sh <target>`.
The `scripts/build-<device>-image.sh` wrappers call it with the right target
and do the device's own packing (U-Boot, the `userdata` carrier, boot
images). Never run mkosi or duranium's `build-image.py` by hand: the
orchestrator does partition and boot work they don't.

Host setup: [FEDORA_SETUP.md](FEDORA_SETUP.md). How the pipeline fits
together: [IMAGE_BUILD_ARCHITECTURE.md](IMAGE_BUILD_ARCHITECTURE.md).

## Quick start

```sh
git clone https://github.com/patrickjquinn/Marathon-Shell.git
cd Marathon-Shell
./scripts/build-qemu-image.sh --boot
```

| Device | Command | Output |
|---|---|---|
| QEMU simulator | `scripts/build-qemu-image.sh [--boot\|--verify]` | `~/.cache/marathon-build/duranium/mkosi.output/qemu-aarch64_marathon_edge/` |
| Zinwa Q25 | `scripts/build-zinwa-q25-image.sh` | root, `userdata` image, U-Boot, `SHA256SUMS` |
| Jolla Phone (2026) | `scripts/build-jolla-jp2601-image.sh` | root, `userdata` image, `boot-uboot-jp2601.img`, `SHA256SUMS` (`$JP2601_IMAGE_OUT`) |
| Minimal Phone MP01 | `scripts/build-minimal-mp01-image.sh` | root, `userdata` image, `boot-uboot-mp01.img`, `SHA256SUMS` |
| HackberryPi CM5 | `scripts/build-hackberry-cm5-image.sh` | `.raw` for the SD card or eMMC |
| Librem 5 | `scripts/build-librem5-image.sh` | `.raw` |
| PinePhone | `scripts/build-pinephone-image.sh` | `.raw` for the SD card |
| OnePlus 6 (dormant) | `scripts/build-oneplus6-image.sh` | |

Each device's manifest (`devices/<vendor>/<codename>/device.toml`) names its
build target and wrapper, and picks the layers its image carries
([PORTING.md](PORTING.md)). Flashing scripts are in `scripts/flash/`; the
phones have install guides in [install/](install/) and
`devices/minimal/mp01/FLASHING.md`.

## What build-image.sh does

1. Runs `scripts/ci/check-power-regressions.py` and stops if the tree lost
   a power fix.
2. Checks the host tools (`scripts/qemu/lib/check-host.sh`).
3. Runs `packaging/pipeline-patches/bootstrap.sh`: it clones
   `postmarketos/duranium` at `PINNED_COMMIT` and mkosi at its pinned
   commit into `~/.cache/marathon-build/`, and applies the numbered patch
   series. The duranium tree there is generated; change it with a new patch.
4. Builds the local apks in rootless podman, skipping any whose cached
   version matches its APKBUILD, then the device's layers, overlay and any
   kernel, firmware or U-Boot fork it depends on.
5. Bakes the image with mkosi into
   `~/.cache/marathon-build/duranium/mkosi.output/<target>_marathon_edge/`.
6. For QEMU, `--boot` and `--verify` boot it.

Options (`scripts/build-image.sh --help` has them all):

| | |
|---|---|
| `FORCE_REBUILD=1` | drop the cached apks |
| `--packages-only`, `MARATHON_ONLY_PACKAGES="<label>..."` | build the apks (or only those) and stop before the bake |
| `--bump` | give the image a new `IMAGE_VERSION`; an update must be newer than what devices run |
| `MARATHON_DEV_SSH_KEY="$(cat ~/.ssh/id_ed25519.pub)"` | a developer image that key can log in to as root and user. Without it the image has no remote login, as one for other people must; `scripts/ota/marathon-ota publish` refuses one with a key |
| `MARATHON_IMAGE_LAYOUT=ab` | A/B slots with signed updates and rollback on QEMU and the Pi ([OTA.md](OTA.md)) |
| `MARATHON_OTA_CHANNEL=stable\|test` | which update feed the image follows |
| `MARATHON_BUILD_DIR` | the build cache root (default `~/.cache/marathon-build`) |

## CI images

`.github/workflows/image.yml` builds the Jolla, Q25 and MP01 images on
GitHub's runners, from the branch it is dispatched on: all three in one run
by default, or one device's:

```sh
gh workflow run image.yml --ref main
gh workflow run image.yml --ref my-branch -f device=minimal-mp01 \
    -f dev_ssh_key="$(cat ~/.ssh/id_ed25519.pub)"
```

With all, a device is skipped when nothing its image is built from changed
since its last published image (its newest `<device>-<IMAGE_VERSION>` tag)
and Alpine and postmarketOS would install the same versions as that image
did (its record in the `ci-images` release); `skip_unchanged=false` builds it
anyway.

Packages build in groups (`scripts/ci/packages.py`), each once for all the
devices, and are cached in a package store under a key of the files the
group's build reads; `rebuild` ignores it. A run that needs a group another
run is building waits for that build, and each image starts as soon as its
own device's groups are stored. Each week `prune-store.yml` deletes the
stored groups that are over a week old and that neither main nor the last
five published images of each device use. A run with `dev_ssh_key` makes a
developer image that is never released. Publishing is in [RELEASING.md](RELEASING.md).

## Wi-Fi on first boot (development only)

Copy `scripts/qemu/wifi-preset.conf.example` to
`scripts/qemu/wifi-preset.conf` (gitignored) with your SSID and passphrase,
and the next build bakes a NetworkManager profile for it, so a test device
joins Wi-Fi without going through setup. Never build an image for other
people with it present.

## Refreshing the patch series

When `bootstrap.sh` fails because upstream duranium has moved past
`PINNED_COMMIT`:

```sh
cd ~/.cache/marathon-build/duranium
git fetch origin
git rebase origin/main          # resolve conflicts as usual
cd ~/Developer/Marathon-Shell
rm packaging/pipeline-patches/00*.patch
git -C ~/.cache/marathon-build/duranium format-patch \
    -o "$PWD/packaging/pipeline-patches" origin/main..HEAD
# then set PINNED_COMMIT in packaging/pipeline-patches/bootstrap.sh to
# `git merge-base origin/main HEAD` in the duranium tree
```

Bump mkosi the same way: its pinned commit is `MKOSI_COMMIT` in
`bootstrap.sh`.

## Notes for porters

- A new device starts with `tools/devices/devices.py new-port
  <vendor>/<codename>`; see [PORTING.md](PORTING.md).
- **Pi enclosures:** the HackberryPi's `usercfg-hackberrypi.txt` sets its
  panel, battery and USB OTG host mode. Another Pi 5 enclosure gets a
  sibling aport with its own `usercfg-<board>.txt` and DT overlay;
  `device-raspberry-pi5-marathon`'s `usercfg.txt` includes it, and Pi
  firmware skips missing includes.
- **`cgroup_enable=memory`** on the kernel command line is needed for PSI
  memory pressure and the app freezer; it is set in the patch series.
