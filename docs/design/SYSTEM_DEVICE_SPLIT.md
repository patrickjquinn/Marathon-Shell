# One system image, one device layer per device

Status: proposed, 2026-12-18. Stage 1 (Q25 and MP01, offline only) is in
review; nothing here has run on a phone.

## Why

Every device gets its own whole-root update, built, tested and published
on its own, though about 95% of each root is the same packages. A change to
the shell is built three times and shipped three times.

Split each phone's OS in two:

- **The system image**: the shell, apps, services, Qt, Mesa with every GPU
  driver, systemd, the userland. One arm64 build, read-only and verified,
  published once to one feed that every device reads.
- **The device layer**: the kernel and its modules, the DTB, the
  initramfs, firmware, the device's config and its update definitions. One
  per device, published only when that device's support changes.

The phone stacks the device layer over the system image at boot. Each is
updated, kept and rolled back on its own, with a rule (below) for which
pairs may boot together.

## What goes where

| | System image | Device layer |
|---|---|---|
| Kernel, modules, DTBs, initramfs | | yes |
| Firmware (`linux-firmware-*`, `*-connsys-firmware`, modem images) | | yes |
| `device-<id>`, `device-<id>-marathon`, the SoC platform package (`mt6789-platform`, `mt6858-platform`) | | yes |
| Hardware helpers that link only libc or nothing (`q25-modem`, `jp2601-modem`) | | yes |
| The storage and boot runtime: `marathon-carrier`, `carrier.conf`, the update transfers | | yes |
| Device-specific userland that links system libraries (`upower-q25`, `modemmanager-mtk-ccci`, `libfprint` with goodixmilan, `marathon-gnssd`, `marathon-tohd`, `tensorflow-lite`) | yes, gated at runtime | |
| Mesa, every GPU's driver | yes | |
| Everything else | yes | |

A manifest's `[layer] packages` lists what its device layer carries;
`devices.py check` requires the kernel, the device packages and the
firmware the manifest names to be in it. Everything else the device's
build installs is the system's.

Four rules keep a device layer safe over a system it was not built with.
The split tool enforces each one and names the file that breaks it:

1. **No ELF that links a system library.** A device-layer binary may need
   `libc.musl-aarch64.so.1` and libraries in the layer itself, nothing
   else; Alpine edge moves the rest under it. Kernel modules and firmware
   are not checked. Today's device helpers already pass: `q25-modem`'s and
   `jp2601-modem`'s are static, `mt6789-wmt` needs only libc.
   `upower-q25` fails, so it moves to the system.
2. **No changes to system-owned files.** A device package's install
   script that adds a user or group rewrites `/etc/passwd` and `/etc/group`,
   and the layer's copies would hide the system's next change. Device
   accounts go in `sysusers.d`.
3. **Its dependencies on system packages hold.** The layer records every
   versioned dependency its packages have on the system
   (`/usr/lib/marathon/layer/requires`). The split checks them against the
   system image it will run on, and so does `marathon-ota` when a system
   is published. `q25-gpu-render` and the MP01 overlay pin
   `mesa=26.2.8-r100` so that a build takes Marathon's Mesa, not Alpine's
   newer one. While they do, every Mesa update needs new device layers.
   The pins become `>=` once Mesa is one set (stage 2).
4. **Device-specific userland in the system starts only on its device.**
   #589's rule: every unit of such a package carries
   `ConditionFirmware=device-tree-compatible(<board>)`, or is started by a
   device-layer drop-in.

## The image format

Both parts use one format, a layer image:

```
0                      erofs, 4 KiB blocks (its superblock gives its size D)
D                      4 KiB trailer: "MARATHON-LAYER 1" and KEY=VALUE lines
D + 4096               dm-verity hash area (veritysetup format) over [0, D)
```

The trailer holds `KIND` (`system` or `device`), `ID`, `VERSION`,
`ARCH`, `PLATFORM_LEVEL`, `SYSTEM_MIN` and `REQUIRES` (device only), `ROOT_HASH`,
`HASH_OFFSET` and `DATA_BLOCKS`. Code that boots or pairs layers reads
the trailer and needs no erofs tools. `mount -t erofs` still mounts the
file as it is, for debugging, because erofs ignores what follows its last
block. The same bytes work as a file on a carrier and as a raw partition.

The verity root hash in the trailer catches corruption on flash, not
tampering: these phones have no verified boot, so nothing signs the ESP.
The update itself is signed: sysupdate checks each file against the GPG
signature over `SHA256SUMS` before it lands. The arm step then copies
the root hash into the boot entry, and the initramfs refuses a layer
whose trailer no longer matches it.

Compression is lz4hc with 64 KiB clusters and fragments (`mkfs.erofs
-zlz4hc -C65536 -Eall-fragments,dedupe`): it decompresses with the least
CPU. lzma is 25% smaller and slower to read. The storage roadmap notes
that the kernel turned off erofs LZ4 rolling decompression in September
2026; the first image build checks the current guidance, and the choice
is one constant in the tool.

The system image holds the whole OS tree: `/usr`, `/etc` as packages
install it, and the skeleton of `/var`. It does not use the hermetic
`/usr` duranium designs for. Every image that updates over the air today
(the Q25, the Jolla, the Pi) ships a whole root with its own `/etc`, and
carries a fixed list of state into the next one. Keeping that model makes
the split a change of packaging, not of behaviour. Hermetic `/usr` with
a confext `/etc` can follow later, inside the same two layers.

## How a phone builds its root

The initramfs puts the root together before `/sbin/init` runs:

```
/sysroot = overlay
  lowerdir = device layer (erofs on dm-verity on a read-only loop)
           : system image (erofs on dm-verity on a read-only loop)
  upperdir = /var/lib/marathon/state/<system>_<device>/upper   (on the carrier)
  workdir  = /var/lib/marathon/state/<system>_<device>/work
```

The device layer sits on top. Each bootable pair gets its own upper
directory, as each root file gets its own writable ext4 today. Arming a
pair copies the phone's state (the `CARRY` list in
`marathon-carrier-root-install`: identity, connections, pairings, journal,
passwords) into its new upper, so `/etc` and `/var` behave across an
update as they do now. The two lower mounts move under
`/.marathon/system` and `/.marathon/device` on the new root, as Ubuntu's
casper moves its read-only layers, so they can be inspected.

Doing this in the initramfs, not with `systemd-sysext.service`, matters.
`systemd-sysext.service` merges after `local-fs.target`, while udev
coldplug, `systemd-modules-load` and the generators (#589's
`mt6789-board` among them) run before it. Modules and udev rules from a
late-merged layer miss the boot that needs them. A layer merged in the
initramfs is there from PID 1's first instruction. The device layer still
carries an `extension-release` file (`ID=marathon`, `ARCHITECTURE=arm64`)
so `systemd-dissect` can inspect it.

Files that no package owns stay in the system image: the build's
presets, `/etc/machine-info`, and what install scripts create. A device
package's install script must not make anything the device needs. The
stage 1 layer packages have three such scripts, and all three are safe:
- the kernel modules' `depmod` writes under `/usr/lib/modules`, which the
  layer carries;
- `q25-gpu-render` removes a link;
- `device-zinwa-q25-marathon` arms `/var/lib/q25-modem/md-off.armed`.
  That file lands in the shared system image, where only Q25 units read
  it.

The split tool should check install scripts against an allowlist. That
is stage 2 work for the image pipeline.

## Layout per device class

### Userdata carrier: Jolla, Q25, MP01

The MP01 boots this way too: LK, then U-Boot in `boot_b`, then
systemd-boot from the ESP inside userdata, then a root file on the
carrier. It is not a raw-GPT device.

```
carrier (ext4, partition 2 of the nested GPT in userdata)
  /var/lib/marathon/images/
    marathon-system_marathon_edge_<sv>.erofs      host target, InstancesMax=2
    <id>-device_marathon_edge_<dv>.erofs          device component, InstancesMax=2
    <legacy root>.ext4                            until the phone has moved
    home.luks
  /var/lib/marathon/state/<sv>_<dv>/{upper,work}  one per bootable pair
ESP
  <name>-boot/<dv>/{linux.efi,initramfs,<name>.dtb}    from the device layer's /boot
  loader/entries/marathon-<name>-b-<sv>_<dv>+3.conf    counted, as today
  loader/entries/marathon-<name>-a-fallback.conf       the pair that booted before
```

The entry's options are the device layer's kernel command line plus
`<name>.system=`, `<name>.device=`, `<name>.state=`,
`<name>.system_hash=` and `<name>.device_hash=` (each `ROOT_HASH:HASH_OFFSET`
from the trailer). With `<name>.rootfs_file=`
instead, the same hook boots a legacy root file, so a fallback to the
root a phone had before still works.

Space: `home.luks` is made 32 GiB short of the carrier, room kept for the
roots. A pair takes about 2.3 GB (Size, below); two pairs and two legacy
roots (3.5 GB each, sparse 8 GiB files) take under 12 GB, so 32 GiB of free
blocks leaves room for the grown 32 GiB root and its OTA copies.

### GPT A/B: Raspberry Pi 5, HackberryPi CM5, the QEMU dev-sim

The slots stay where they are. The root slot partition (`marathon_<v>_root`,
6 GiB) takes the system image, which is a layer image the same size as
the file, written raw. The boot slot (`marathon_<v>_boot`, FAT, 512 MiB)
takes the device layer's boot files, and the device layer itself as
`device.erofs` beside them. The boot slot's `cmdline.txt` names the
system slot by label. `marathon_data` holds the uppers. Partition labels
carry each part's own version. This is stage 4, below.

The QEMU dev-sim gets a device layer of its own (`linux-virt`, the virtio
config), so every system build can boot in QEMU before a phone sees it.

### Single root: Librem 5, PinePhone, OnePlus 6

These have no over-the-air updates yet. They take the split when their
boot chain can count and fall back (OTA.md, Per-device status). Until
then they keep building whole images.

## Updates: sysupdate components

sysupdate makes every transfer in a target share one version. So the two
parts are two targets:

| Part | sysupdate target | Transfers | `ProtectVersion` |
|---|---|---|---|
| System image | host (`/usr/lib/sysupdate.d`) | `marathon-10-system.transfer` | `%A`, the system's `IMAGE_VERSION` |
| Device layer | component `device` (`/usr/lib/sysupdate.device.d`) | `marathon-10-device.transfer` | the layer's own version, written in at build time |

The **device layer ships both sets of transfers**. Where the system image
lands is a storage question, a file on the carrier or a partition, and
storage is the device's business. The system image ships the signing
keyring and no transfers.

Settings drives the host target as it does today, so system updates work
from day one. Device-layer updates need the shell to drive the `device`
component too (stage 2), through the same sysupdated D-Bus API: check
both, download both, install the device layer first, then arm the pair.
Until then a test phone takes a device layer with
`systemd-sysupdate --component=device update`.

`marathon-update-channel` makes the test-channel copies for
`sysupdate.device.d` as it does for `sysupdate.d`.

## Feeds on marathon-updates

| Release tag | Holds |
|---|---|
| `<channel>/marathon-system_marathon_edge` | `marathon-system_marathon_edge_<sv>.erofs.zst`, `SHA256SUMS(.gpg)`, `marathon-os.metainfo.xml` |
| `<channel>/<id>-device_marathon_edge` | `<id>-device_marathon_edge_<dv>.erofs.zst`, the same three |
| `<channel>/<id>_marathon_edge` | the legacy whole roots; only the migration release goes here |

The system image's `os-release` says `IMAGE_ID=marathon-system`, so the
existing `%M_%W_%w` pattern names the system feed. Each catalog release
carries its levels as AppStream custom values on the component, one per
release (`marathon:platform-level:<version>`, and
`marathon:system-min:<version>` for a device layer). The trailer itself is
published beside each image as `<stem>.layer`, covered by `SHA256SUMS`. The shell reads them to tell whether a system needs a device
layer first, before it downloads anything. The repository's `validate`
CI checks the new feeds as it checks the old.

## Versions and compatibility

Each part keeps its own `IMAGE_VERSION`-style version (`YYMMDDNN`). One
integer ties them together, the **platform level** (`packaging/layers/platform-level`).
Bump it when the system starts to need something every device layer must
provide: a kernel option or uAPI, a firmware, a change in the
initramfs-to-system contract.

- The system records the level it needs: `PLATFORM_LEVEL` in its trailer
  and `MARATHON_PLATFORM_LEVEL=` in `os-release`.
- A device layer records the level it provides, and `SYSTEM_MIN`, the
  system version it was built against. By default that is its own build's
  version.

A pair (system *s*, device *d*) may boot only if
`PLATFORM_LEVEL(d) >= PLATFORM_LEVEL(s)` and `VERSION(s) >= SYSTEM_MIN(d)`.

This is not sysext's `SYSEXT_LEVEL`, which must match exactly. An exact
match would force every device to republish on every bump; a newer kernel
under an older system is what Linux's uAPI promises to support.

The rule is checked in three places:

1. **The arm** pairs the newest system with the newest device layer that
   fits it, and boots nothing else. A system that no installed device
   layer fits is not armed. It writes `reason=device` to
   `/run/marathon-update-arm-failed`, and Settings says the phone is
   waiting for its device update.
2. **The shell** (stage 2) reads the levels from both catalogs and installs
   the device layer first, or does not offer the system at all.
3. **`marathon-ota publish`** refuses a system that would leave a device
   feed in that channel with no layer that fits it. "Fits" covers the
   platform level, `SYSTEM_MIN`, and the layer's recorded package
   requirements against the system's apk database. So a level bump goes
   out device layers first, then the system. The check sees only the
   device feeds in the local feed directory, so publish from a directory
   that holds every device feed of the channel.

A phone never pairs a stale kernel with a system that needs a newer one.
The arm will not build such a pair, and the publish check makes sure one
that fits exists.

## Build pipeline

**Stage 1 (this work).** Builds stay as they are: one full root per device,
from the same packages. `scripts/layers/marathon-layer split` then turns
the device's root into its device layer (the `[layer]` packages' files,
`/boot`, `/usr/lib/modules`) and the system image (the rest). It runs the
four rules, writes `os-release` and `extension-release`, renders the
transfers, and makes both layer images. CI's `image.yml` does this with
`layers=true`.

The Q25's root is the stage-1 system image for both the Q25 and the MP01.
#589 already showed that the two share their userland, gated by DT. CI
checks that the MP01's system part holds no package the Q25's lacks.

**Stage 2.** A `system` build target: the base layers plus every device's
userland, from a `marathon-system` meta package, and no kernel. Every
device build then reuses that one system tree, and its device layer is
what installing its `[layer]` packages over it adds. This is duranium's
three-tier extension pattern. It needs the userland to be one set first:

| Today | One set |
|---|---|
| Q25 and MP01: Marathon's Mesa 26.2.8-r100 (Panfrost import fix); Jolla: Alpine's 26.3.2 | Marathon's Mesa for all, rebased on 26.3, or the fix upstream |
| Q25: `upower-q25`; Jolla: `upower` | one UPower with the Q25 change behind config |
| Jolla: Marathon's `libfprint` r110; Q25: Alpine's | Marathon's for all |
| Q25: `unl0kr-fbforcerefresh`; Jolla: plain buffybox | one, chosen by the device layer's initramfs |
| Jolla: `pipewire-filter-graph`, `mesa-vulkan-panfrost`, `tensorflow-lite`, `marathon-tohd` | in the system for all |

## Release process

1. **One build.** One system image, and a device layer only for the
   devices whose `[layer]` inputs changed (`packages.py changed` already
   tells).
2. **QEMU first.** The system image boots with the dev-sim's device layer
   (stage 3) and passes its headless checks before a phone sees it.
3. **Smoke every device.** The RELEASING.md checklist still runs on every
   device with the exact payload, installed over the air from a local
   feed. A common change can still break one device: the etnaviv MSAA trap
   and the Jolla DIS0 regression were both device-specific. What changes
   is one build and one publish, not one test.
4. **Publish** the device layers that changed, then the system once. The
   publish check stops a system whose platform level a device feed lacks.
5. **Promote** to stable as today: system and device layers in the same
   sitting, device layers first.

## Migration

**Carrier phones, over the air.** Each carrier device gets one last
whole-root release, the bridge, on its legacy feed. It contains:

- the hook that boots either layout;
- the arm that pairs layers;
- the split transfers in place of the root transfer.

A phone updates to the bridge the old way, a root file armed from the
root before it. The bridge then installs a system image and a device
layer, and its arm boots the pair, counted, with the bridge root as the
fallback. If the first split boot fails its tries, the phone is back on
the bridge root, which retries at the next update. Once a pair is
blessed, the next arm removes the bridge root and its entries. Space is
ample (above). The Q25 can take this only after it moves to
`marathon-carrier` (#589, stage 2): it still runs its own
`q25-root-install`.

How the bridge works (stage 3):

- **The build.** Any layered build's whole root is a bridge.
  `build-image.sh` writes the build's version into its device transfer.
- **The system image** comes through Settings, as any host update does:
  with its download conditions, notes, restart, and rollback notice. So
  the pair must be a newer build than the bridge; `marathon-ota` refuses
  a bridge without one in the feeds beside it.
- **The device layer** comes through `marathon-carrier-bridge.timer`,
  which runs only on a root file with `CARRIER_LAYER`, because Settings
  does not drive the `device` component until stage 2.
- **The arm** pairs the two at the restart after the system install.
  - Arming a pair removes every root file that no entry boots.
  - Once the fallback is a pair, it also removes our entries that still
    boot a root file.
- **Publishing.** `marathon-ota` refuses a root with the split transfers
  but no `marathon-carrier-bridge`, which keeps the Q25 out.

[RELEASING.md](../RELEASING.md#bridge-release-a-carrier-phone-onto-layers)
says how to cut one. `BridgeTest` in `scripts/ota/test_marathon_ota.py`
runs the whole path offline: host systemd-sysupdate against a signed
local feed, and the real arm against verity-sealed layers.

**New installs** flash a userdata image whose carrier already holds a
pair: `carrier-userdata-image.sh` takes a system image and a device
layer.

**Pi and HackberryPi** move by reflash, as they did to A/B. The slots
can take the new payloads in place, so an over-the-air move is possible
later, but it rewrites a boot slot's contents under the firmware.

## Rollback

| What failed | What happens |
|---|---|
| A new pair fails its tries | systemd-boot falls back to `marathon-<name>-a-fallback`, the pair that booted before, as with a root file today. Settings says the version didn't start; it is never armed again. |
| A device layer alone, system unchanged | The same: the fallback is (same system, old device). The old layer is kept because it was running when the new one downloaded (`ProtectVersion`). |
| A system alone | The same, with the old system and the same device layer. |
| A device layer fits no installed system, or a system fits no device layer | Nothing is armed; Settings says why. |
| Power lost while a layer downloads | sysupdate's `.partial` file; the next install vacuums it, as today. |

Two pairs at most are bootable: the running one and the fallback. The arm
prunes every other entry, its boot directory and its state directory.

## Size

Measured on 2026-12-18 from CI's packages for the 26121801 images, with
erofs-utils 1.9.4. The initramfs is not counted: mkinitfs makes it at
build time, about 15 MB.

| | Files | erofs lz4hc | erofs lzma | Download (zstd) |
|---|---|---|---|---|
| Q25 device layer | 117 MB | 72 MB | 56 MB | 55 to 59 MB |
| MP01 device layer | 114 MB | 71 MB | 55 MB | 54 to 59 MB |
| Jolla device layer | 225 MB | 114 MB | 84 MB | 67 to 74 MB |
| Shell packages (sample of the system) | 199 MB | 127 MB | 97 MB | 95 to 107 MB (ext4.zst today: 103 MB) |

- **A device-only update** downloads about 60 MB instead of a 1.8 GB root.
- **The system image** downloads about what a root does today: 1.6 to 1.75
  GB. On the carrier it takes about 2.2 GB with lz4hc (the ext4 root uses
  3.5 GB).
- **Every GPU in the system costs about 10 MB.** All the GL drivers
  (etnaviv, lima, panfrost, v3d, vc4, freedreno, virgl, llvmpipe) are one
  library, `libgallium`, which every image already ships: 36.6 MB of files,
  15.6 MB as erofs. Vulkan is a library per driver. Adding v3dv (Pi),
  turnip (Adreno) and venus (QEMU) to Mali's panvk adds 41.6 MB of files,
  10.4 MB as erofs and 5.7 MB to download, under 1% of the system.

## Risks

- **A system change breaks one device.** Still possible; the per-device
  smoke test stays, and QEMU catches the generic ones first.
- **Device-specific userland in a shared image.** A unit that starts on
  the wrong board can touch hardware. Rule 4 and `devices.py check`
  (#589) cover units; scripts that probe hardware by path are reviewed per
  package as they move.
- **Platform level bumped too rarely.** A kernel dependency nobody
  declared shows up as a feature failing on a phone with an older layer.
  `check-power-regressions.py` already names kernel options a feature
  needs; the same list, by platform level, makes the bump checkable.
- **Overlay as `/`.** Copy-up on first write of a big lower file (none
  expected: databases live in `/var` and `/home`), and `findmnt /` no
  longer names a loop device: `marathon-carrier-root-dio` and `-root-grow`
  skip it.
- **The bridge release** is a one-off code path. It is tested in QEMU,
  then on one phone of each kind before it is published.
- **Initramfs and system drift.** The initramfs comes from the device
  layer's build, so its Plymouth and cryptsetup are older than the
  system's. The interface between them (the hook's command line, the
  Plymouth hand-over) is part of the platform level.

## Alternatives rejected

- **`systemd-sysext.service` merging the device layer.** It merges too late
  for modules, udev rules and generators.
- **Hermetic `/usr` with a confext `/etc` now.** It is duranium's design,
  but every shipping update path, and every carrier, masks the confext
  and keeps a whole root. Changing packaging and `/etc` semantics in the
  same step doubles the risk.
- **One sysupdate target, two transfers.** It needs one version for both,
  so the device layer would be republished, and downloaded, under every
  system version.
- **Per-device roots built from a shared base.** This is today's model,
  with less rebuilding. It saves CI time but still means one publish and
  one 1.8 GB download per device.
- **systemd DDIs (GPT with data and verity partitions) as the file
  format.** A carrier file would need a partition scan in the initramfs,
  and a Pi slot would hold a GPT inside a partition. The trailer format
  is a dozen lines to make and to read, and the bytes are the same as a
  file or as a partition.
- **OSTree, RAUC bundles.** OTA.md's reasons stand: sysupdate is already
  the stack, signed, and drives Settings.

## Stages

| Stage | Work | Owner, next step |
|---|---|---|
| 1 | Layer images and the split tool, with `[layer]` in manifests (#669). The carrier hook, pair arming and a userdata image for pairs (#670). The transfers (#671). `marathon-ota` publishing layers, with the compatibility check (#672). `image.yml layers=true` (#673). | in review; offline proofs below |
| 2 | Shell: the `device` component in Settings' update flow; the levels from the catalogs | shell updates owner; spec in this doc |
| 2 | Q25 on `marathon-carrier` | #589 stage 2, Q25 boot agent |
| 2 | One userland set (the table above) | per package; Mesa first |
| 2 | `system` build target and `marathon-system` meta package | image pipeline; after the userland is one set |
| 3 | Bridge releases: MP01, then Q25, then Jolla | bridge mechanism proven offline; MP01 device test step 9 next, then the release owner cuts it |
| 3 | QEMU dev-sim device layer | image pipeline |
| 4 | Pi and HackberryPi on layers (reflash) | Pi owner |

## What stage 1 proved offline

- **The real kernel boots a pair.** `scripts/layers/qemu-boot-test.py`
  boots Alpine's linux-virt 7.3.9 in QEMU/KVM with the real carrier hook,
  against an ext4 carrier that holds a system image and a device layer.
  The root comes up as their overlay, with the device layer on top. The
  system's data reads back through dm-verity, and writes land in the
  pair's upper. A corrupted image is not read, and a wrong root hash
  leaves the carrier as it was.
- **The split works on real packages.** It ran on CI's packages for the
  Q25 26121801 image. The device layer is 54 MB without the initramfs,
  and every device binary passed the ELF rule. The split recorded the
  real pins, such as `mesa=26.2.8-r100`.
- **sysupdate installs the two parts separately.** Host systemd-sysupdate
  259 ran the rendered transfers against a signed local feed. It installed
  the system image as the host target, and the device layer separately
  with `--component=device`. A new device layer replaced the never-booted
  one, never the running one.
- **The arm pairs layers.** Pair arming, the refused pair, the passed-over
  device layer, re-arming and state pruning are unit-tested.
  - The upper keeps the running root's directory owners and modes, so
    `/root` and `/var/lib/bluetooth` stay private.
  - `/etc/shadow` comes from the new layers, with the phone's passwords
    merged in.

Not proven: a full image build with `MARATHON_LAYERS=1`. The wrapper path
that mounts the ext4 runs only in CI, which waits for the maintainer's go.
Also not proven: anything on a phone.

## Device test plan (stage 1, needs the maintainer)

Nothing in stage 1 has touched a phone. Run these steps, in this order,
on a phone with its PIN. MP01 first, because it already runs
`marathon-carrier`. The Q25 runs steps 1 to 3 only, from a fresh install,
until it moves to `marathon-carrier`.

1. **Build** (on the maintainer's go):
   `gh workflow run image.yml -f device=all -f layers=true -f dev_ssh_key="$(cat ~/.ssh/id_ed25519.pub)"`.
   The `layers` job must pass. From the `<name>.layers` artifact, take:
   - `marathon-system_marathon_edge/*.erofs`;
   - `minimal-mp01-device_marathon_edge/*.erofs`;
   - `<name>.userdata.img.zst`, checked against its `SHA256SUMS`.

   For the Q25, take its artifact instead. In stage 1 both phones run the
   Q25 job's system image. The MP01's own split userdata image holds the
   MP01 job's system image, which the `layers` job showed to be a subset.
   For a test of the shipped pairing, rebuild the MP01's userdata image:
   `scripts/carrier/carrier-userdata-image.sh <Q25 system>.erofs <MP01 device>.erofs out.img`.
2. **Fresh install, split layout.** Flash the split userdata image:
   `zstd -d` it, then run `scripts/flash/flash-minimal-mp01.sh` with it in
   place of the usual one. Then check:
   - `findmnt /` is `overlay`;
   - `/.marathon/system` and `/.marathon/device` are mounted;
   - `dmsetup table` shows two `verity` targets;
   - `cat /proc/cmdline` has `mp01.system=`, `mp01.device=` and both hashes;
   - `systemctl --failed` is empty.

   Then the regression pass from #589 for the board: e-paper session,
   front lights, keyboard, sensors, last page on shutdown, Deckard
   density. On the Q25: modem, LTE, SMS and calls, GNSS, camera,
   haptics, the keyboard in Plymouth's PIN prompt, Deckard.
3. **State.** Add a Wi-Fi network, pair Bluetooth, set the remote-login
   password, put a file in `~`. Reboot twice: everything is unchanged,
   and `/var/lib/marathon/state/<sv>_<dv>/upper` holds the changes.
4. **System-only update.** Build a second time (`after=` the first
   version) and publish only the system image to a local feed that also
   holds the device feed. Run
   `scripts/ota/marathon-ota publish --image-dir <artifact>/minimal-mp01-device_marathon_edge --version <v1> --feed <feeds>/test`,
   then the same with `marathon-system_marathon_edge` and `<v2>`. Point the
   phone at it (RELEASING.md step 5), then install from Settings and
   restart. Check:
   - the pair is `<v2>_<v1>` and blessed;
   - step 3's state carried over;
   - `<v1>_<v1>` is the fallback.
5. **Device-only update.** Publish a rebuilt device layer, then run
   `systemd-sysupdate --component=device update` and restart. The pair is
   `<v2>_<dv2>`, and the fallback is `<v2>_<v1>`.
6. **Refused pair.** Publish a system whose platform level is above the
   device layer's. To build one, bump `packaging/layers/platform-level`
   for a system-only build. `marathon-ota` refuses it beside a device feed
   with no fitting layer, so publish it from a feed directory without the
   device feed, then copy its feed in. Install it: nothing is armed, and
   `/run/marathon-update-arm-failed` says `reason=device`. Then publish a
   device layer at that level. Both arm together, as one pair.
7. **Rollback.** Publish a system that never starts a shell (the OTA.md
   QEMU step 8 drop-ins). After three tries the phone is back on the
   previous pair. Settings says the version didn't start.
8. **Power check**, unplugged, screen off: `scripts/power/power-check
   <phone> --minutes 10`. The result must be within the device's budget:
   an overlay root must not cost standby power.
9. **Bridge** (stage 3 gate): from the device's current release, install
   the bridge root the old way, then the split pair over the air. Expect
   one counted boot into the pair. A forced failure falls back to the
   bridge root. Build and feed as RELEASING.md's bridge section says.
   Then check:
   - on the bridge, `marathon-carrier-bridge.service` fetched the device
     layer;
   - Settings offered the pair's system, newer than the bridge;
   - after the restart, the pair is booted, with the bridge as the
     fallback;
   - the root before the bridge is gone, and step 3's state carried over;
   - a pair whose shell never starts falls back to the bridge, and Settings
     says it didn't start;
   - the next pair's arm drops the bridge root.
