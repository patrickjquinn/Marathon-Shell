# Over-the-air updates

Marathon OS updates as whole images: a signed feed, two `/usr` slots, a boot
counter that tries a new image a few times, and a health check that only
marks a boot good once the shell has drawn a frame. A bad image rolls back by
itself.

Two targets build this way with `MARATHON_IMAGE_LAYOUT=ab`: the QEMU dev-sim,
and the Raspberry Pi 5 / HackberryPi CM5, which has no boot counter and uses
the Pi firmware's one-shot tryboot instead ([Raspberry Pi](#raspberry-pi-5--hackberrypi-cm5)).
Every Zinwa Q25 image updates too: its root is a file, so the next root is
written beside it ([Zinwa Q25](#zinwa-q25)). Every other device keeps its
single-root image and Settings says it can't install updates.
[Per-device status](#per-device-status) lists what each one still needs.

## Choice: systemd-sysupdate

| | systemd-sysupdate | RAUC | SWUpdate / Mender | OSTree | btrfs + apk snapshots |
|---|---|---|---|---|---|
| Already in the stack | yes. The image's systemd (262 and later) is built with `-Dsysupdate -Dsysupdated`, and duranium is designed around it | Alpine ships rauc 1.10, but nothing uses it | no | no | apk, yes. btrfs, no |
| Signing | GPG detached signature over `SHA256SUMS`, and every payload is checked against it | X.509 / CMS bundles | CMS/RSA / server-side | GPG commits | apk index signatures only, no image-level signature |
| A/B with verity | partitions matched by GPT label; mkosi puts `usrhash=` in each UKI | slots + verity bundles | slots | file-level deployments, not verity | snapshots |
| Rollback | systemd-boot boot counting + `boot-complete.target` + `systemd-bless-boot` | U-Boot/barebox/GRUB/EFI backends; RPi firmware backend is only a PR | U-Boot bootcount | ostree-boot integration | needs grub-btrfs-style boot integration we don't have |
| Unprivileged UI client | `org.freedesktop.sysupdate1` (systemd-sysupdated) with polkit, active session allowed | `de.pengutronix.rauc.Installer` | daemon-specific | rpm-ostree D-Bus | none |
| Delta / streaming | no, full images (zstd) | adaptive and streaming updates | SWUpdate: rdiff/zchunk deltas; Mender: deltas in its commercial tier | object-level deltas | per-package |

systemd-sysupdate wins on fit. It is what duranium, Marathon's image base, is
built for. It needs no new daemon. Its D-Bus API was written for this exact
client, a session UI behind polkit. Boot assessment is part of the boot chain
the QEMU image already runs: UEFI → systemd-boot → UKI.

RAUC is the strongest alternative. It has X.509 signing, adaptive updates, and
the most bootloader backends. Its Raspberry Pi firmware/tryboot backend is still
an open PR, though, so the Pi needs custom code under either tool. Choosing it
would also mean a second update stack beside duranium's. The real cost of
sysupdate is that it sends full images. Downloads are therefore blocked on
metered networks, and delta updates are the first thing to revisit if image size
becomes a problem.

Sources: duranium `DESIGN.md` (in the generated tree), [sysupdate.d(5)](https://www.freedesktop.org/software/systemd/man/latest/sysupdate.d.html),
[org.freedesktop.sysupdate1(5)](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.sysupdate1.html),
[Automatic Boot Assessment](https://systemd.io/AUTOMATIC_BOOT_ASSESSMENT/),
[systemd-bless-boot.service(8)](https://www.freedesktop.org/software/systemd/man/latest/systemd-bless-boot.service.html),
[AppStream bundles for sysupdate](https://systemd.io/APPSTREAM_BUNDLE/),
[RAUC](https://rauc.readthedocs.io/),
[Bootlin: safe updates with RAUC on the Pi 5](https://bootlin.com/?p=19769),
[Pi `autoboot.txt` / tryboot](https://www.raspberrypi.com/documentation/computers/config_txt.html#autoboot-txt),
[U-Boot boot count limit](https://docs.u-boot-project.org/en/latest/api/bootcount.html).

## How it fits together

```
 build host                              github.com/patrickjquinn/marathon-updates
 ──────────                              ───────────────────────────────────
 build-image.sh MARATHON_IMAGE_LAYOUT=ab  release <channel>/<image-id> (MARATHON_OTA_URL/<image-id>/)
   └ mkosi: ESP + erofs /usr + verity       <id>_<v>.usr-arm64.<uuid>.raw.zst
 marathon-ota publish ─ gh release ──────►  <id>_<v>.usr-arm64-verity.<uuid>.raw.zst
   zstd, SHA256SUMS, gpg --detach-sign      <id>_<v>.efi
                                            SHA256SUMS, SHA256SUMS.gpg
                                            marathon-os.metainfo.xml
 device
 ──────
 Settings ─ UpdateClient ─(session bus)─► shell UpdateService ── gate: NM Metered, UPower ≥30 %/charging
                                            └ SysupdateBackend ─(system bus)─► systemd-sysupdated
                                                 CheckNew / GetAppStream / Install / Job.Progress
 systemd-sysupdate: verify SHA256SUMS.gpg with /usr/lib/systemd/import-pubring.pgp,
   write the free /usr + verity slot (label duranium_<v>_usr/_vty), then EFI/Linux/<id>_<v>+3-0.efi
 reboot → systemd-boot boots the newest entry with tries left, renaming it +2-1, +1-2, +0-3
   → marathon-boot-health waits for $XDG_RUNTIME_DIR/marathon-shell-ready (shell's first frame)
       ok:   boot-complete.target → systemd-bless-boot drops the counter, the entry is good
       fail: no blessing; reboot if that leads somewhere; at +0-3 systemd-boot boots the previous good entry
```

### Image layout (`MARATHON_IMAGE_LAYOUT=ab`)

Pipeline patch 0035 restores duranium's partitions on qemu-aarch64 (the Pi's
layout is [below](#layout-mkosirepartab-pi-pipeline-patches-0037-and-0038)):

| Partition | Created by | Size |
|---|---|---|
| ESP (`pmOS_boot`): systemd-boot, UKIs in `EFI/Linux` | mkosi | 1 GiB |
| `/usr` A, erofs lz4, label `duranium_<v>_usr` | mkosi | 5 GiB |
| `/usr` A verity, label `duranium_<v>_vty` | mkosi | 400 MiB |
| `/usr` B and its verity, label `_empty` | systemd-repart, first boot | 5 GiB + 400 MiB |
| root, ext4 on LUKS2, label `pmOS_root`: opens by itself until a quick PIN is set, then asks for it ([ENCRYPTION.md](ENCRYPTION.md)) | systemd-repart, first boot | rest of the disk |

The root partition definitions come from postmarketos-duranium's
`/usr/lib/repart.d`. Each UKI carries its own `usrhash=`, so it mounts the
`/usr` it was built with. `/etc` is duranium's mutable confext, and `/var` and
`/home` live on root, so both slots share them. `/usr` is read-only: `apk add`
on the device does not persist, and app installs belong in the home directory,
as Store installs already do.

### Feed and signing

`scripts/ota/marathon-ota` writes the feed and keeps the newest `--keep`
versions (2 by default, matching `InstancesMax=2`). It refuses a version that
is already published or older than the newest one. Payloads land first, and
`SHA256SUMS` and its signature land last, so a client never sees a version whose
files are missing. With `--github` it mirrors the feed onto a GitHub release
([Hosting](#hosting-github-releases)); with `--upload` it rsyncs the payloads,
then the manifest, then deletes pruned files.

`--notes FILE` becomes the release's AppStream description: blank lines
separate paragraphs, and lines starting `- ` or `* ` are list items, which
Settings shows as bullets.

Keys:

```sh
scripts/ota/marathon-ota keygen --gnupghome ~/.marathon-secrets/ota/gnupg \
    --export packaging/ota/marathon-ota.asc
```

The private key never leaves `~/.marathon-secrets/ota/gnupg`. Commit the
public half at `packaging/ota/marathon-ota.asc` (or point
`MARATHON_OTA_PUBKEY` at it). `build-image.sh` dearmors it into
`/usr/lib/systemd/import-pubring.pgp`, the keyring systemd-pull checks
`SHA256SUMS.gpg` against. Patch 0036 stops trusting pmOS's key and drops
postmarketos-duranium's transfers, so a Marathon image only ever updates from
Marathon's feed. To rotate keys, ship an image whose keyring holds both keys,
then start signing with the new one.

The transfers are templates in `packaging/ota/sysupdate.d/`, rendered with
`MARATHON_OTA_URL` (default
`https://github.com/patrickjquinn/marathon-updates/releases/download/$MARATHON_OTA_CHANNEL`,
channel `stable` unless set to `test`). The UKI
transfer is named last, so a new boot entry appears only after its `/usr` is
written. Its `AppStream=` points at the catalog that gives Settings each
release's download size and notes.

### Shell and Settings

`Updates` (`crates/marathon-shell-native/src/updates.rs`) is the state
machine and talks to systemd-sysupdated over D-Bus.

systemd 262's NEWS says sysupdated's D-Bus API will go, and that clients
should call systemd-sysupdate's Varlink API (`io.systemd.SysUpdate`)
instead. In 263 (rc2, 2026-12-04) the D-Bus methods the shell calls are
unchanged, and the Varlink API has only `ListTargets`, `ListFeatures` and
`CheckNew`: there is no acquire, install or progress yet (systemd PR #45083).
The shell keeps the D-Bus client until those land in a release.

The Settings page shows:

| State | Meaning |
|---|---|
| `unsupported` | no sysupdate host target (single-root image) or no `IMAGE_VERSION` |
| `idle` / `checking` / `upToDate` | checked every 6 h (first check 30 s after start) and from the pull-down menu |
| `available` | version, download size and notes from the AppStream catalog; "Download and install" |
| `downloading` | the shell's download, then `Job.Progress` of the install from it, with Cancel |
| `readyToReboot` | installed; "Restart now" goes through logind |
| `rolledBack` | an image the shell installed in an earlier boot is on disk but not running, so it failed its health check |
| `error` | the sysupdated error, e.g. a signature failure |

Downloads start only if NetworkManager's `Metered` is not yes/guess-yes and,
when UPower reports a battery, the battery is at 30 % or more or charging. A
blocked install says why: connect to Wi-Fi, or charge.

**Automatic updates** (Settings switch, on by default, as on iOS and Android):
a check that finds an update downloads it as soon as those gates allow; a
download the person cancelled is not restarted by itself. An installed
update then restarts between 02:00 and 05:00 local time, only on charge (or
with no battery) and with the screen off and no call or alarm. "Restart
tonight" (Settings, or Tonight on the notification) asks for the same with
automatic updates off. The shell re-evaluates when the screen, a call or
alarm, the charger, Wi-Fi or a resume changes, and arms a
`marathon-wake-update-restart` wake timer for the window, as alarms do.

**Notifications** come from the shell's own notification server as "Software
update" (Settings' update icon), each replacing the previous one, and a tap
opens Settings → Software updates:

| When | Notification | Buttons |
|---|---|---|
| an update is found and not downloading by itself | Update available, Marathon `<v>` | Download, Later |
| an update is installed | Restart to finish updating | Restart now, Tonight |
| the update failed its health check | Marathon `<v>` didn't start: went back to `<running>` | |
| the first boot into a new version | Updated to Marathon `<v>` | (tap: what's new) |

Each fires once per version (`notice/<kind>` in the shell's settings group
`updates`). A new version is told from `lastSeenVersion`. Settings shows
"What's new" from the running version's AppStream release notes.

**Boot splash**: `marathon-update-splash` (in marathon-plymouth-theme) shows
"Finishing update…" on the Plymouth splash while the booting `IMAGE_VERSION`
differs from the last one whose shell came up, which it records in
`/var/lib/marathon-update-splash/started-version` once
`/run/user/*/marathon-shell-ready` appears. That covers the first boot after
an update and every retry of a trial boot; a rollback or a fresh flash shows
the plain splash. It never fails a boot.

An image is built for a channel (`MARATHON_OTA_CHANNEL`, its transfers' URL).
Settings > Software update > "Developer updates" moves a phone built for
`stable` to the test feed: `marathon-update-channel` (root, polkit action
`org.marathonos.shell.update-channel`) records the choice in
`/etc/marathon/update-channel` (a Q25 update carries it into the new root),
and at every boot writes a copy of each image transfer into
`/run/sysupdate.d`, which sysupdate reads first, with `/stable/` in its URL
replaced by `/test/`. The copies come from the running image's own
transfers, so they never go stale. Images are built for one release
(`edge`), which sysupdate matches as `%w`. Staged rollout is not implemented.
Publishing a device-tested build from the test feed to stable is the manual
equivalent.

### Before publishing: the power check

Required before any publish, to `test` or `stable`. Every image build first
runs `scripts/ci/check-power-regressions.py` (CI runs it on every pull
request too), which stops it when the tree lost a kernel option, patch or
device rule that a measured power win depends on. Then, on a test phone
running the candidate, unplugged, screen off, settled for a few minutes:

```sh
scripts/power/power-check <phone> --minutes 10    # ssh host or alias
```

It judges the drain by the battery's charge counter, bus26m entries, and
interrupts a second against `scripts/power/budgets.conf`, and fails on a
performance governor or profile. Exit 0 is a pass; 1 is over budget, so do
not publish; 2 means a budget could not be judged (plugged in, Android not
running, or bus26m unreadable: load `scripts/q25/lpm-stats` and run it as
root), so fix that and run it again.

### Hosting: GitHub releases

The feeds are releases of the public repository
[patrickjquinn/marathon-updates](https://github.com/patrickjquinn/marathon-updates),
one per channel and image id, tagged `<channel>/<image id>`:
`stable/zinwa-q25_marathon_edge`, `stable/hackberrypi-cm5_marathon_edge`,
`stable/raspberry-pi5_marathon_edge` (a plain Pi 5),
`stable/qemu-aarch64_marathon_edge`, and the same under `test/` as
pre-releases. A release's download URL is
`https://github.com/patrickjquinn/marathon-updates/releases/download/<tag>/<asset>`,
so `MARATHON_OTA_URL` ends in `/releases/download/<channel>` and the
transfers' `@MARATHON_OTA_URL@/%M_%W_%w/` lands in the release for the
phone's own image id, unchanged from a plain web server. GitHub answers each
download with a 302 to its object store; systemd-pull, and the shell's
AppStream fetch (ureq), follow it. The store's URLs are signed with a key
that lasts an hour, and it ends any download still open when the key
rotates. systemd-pull cannot resume, so the shell downloads the payloads
itself (`updates/fetch.rs`): into `~/.cache/marathon-updates` with
`SHA256SUMS` and its signature, resuming with a `Range` request from the
feed URL (a fresh redirect, a fresh key) after every cut, and checking each
payload's checksum. `marathon-update-channel local` then points the
transfers' `[Source] Path=` at that directory (`file://`, in
`/run/sysupdate.d`), sysupdated installs from it, verifying the signature
as before, and `marathon-update-channel apply` puts the feed back (#483).
An install that stops part way leaves sysupdate's `.sysupdate.partial.*`
file, and sysupdate then skips that version without finishing it, so the
shell runs `marathon-update-channel vacuum` before each install and after a
failed one; the next check starts clean (#541). `systemd-sysupdate update`
run by hand still downloads through systemd-pull, which fails at the key
rotation on a slow link; install from Settings or the Hub instead.
Transfers whose sources are not one http(s) directory are left to
systemd-pull. Pages cannot serve these: it refuses files
over 100 MB, and sysupdate fetches `SHA256SUMS` and the payloads from one
base URL.

```sh
scripts/ota/marathon-ota publish --image-dir <mkosi.output>/<image id> --version <v> \
    --feed /mnt/deckard-build/marathon-feeds/test --gnupghome ~/.marathon-secrets/ota/gnupg \
    --notes notes.txt --github patrickjquinn/marathon-updates --channel test
scripts/ota/check-feed q25 <running version> --url https://github.com/patrickjquinn/marathon-updates/releases/download/test
```

`--github` creates the release when it is missing, uploads payloads the
release lacks, then uploads `marathon-os.metainfo.xml`, `SHA256SUMS` and
`SHA256SUMS.gpg` as `*.new` and renames each over the old one, deletes the
pruned versions' assets, and waits until GitHub serves the new manifest and
signature. The local feed directory is the release's mirror and decides what
is kept: keep it (`gh release download <tag> -D <dir>` restores it), and
`marathon-ota github-sync` pushes it again after a failed upload.
`scripts/ota/check-feed q25|jolla|pi|qemu <running version> [--install]` then runs
the device's own transfers, rendered with the feed's URL, through the host's
systemd-sysupdate with the image's keyring, in a user namespace.

Limits:

- An asset must be under 2 GiB; `marathon-ota --github` refuses a larger one.
  The Pi's root slot was 778 MB and its boot slot 103 MB compressed
  (26102001); the Q25's root is about 1.8 GB (1.82 GB for 26103101). Each
  `.ext4.zst` is checked at publish time, and one over the limit needs a smaller root or
  stronger compression (`zstd -19 --long=27`, which systemd-pull's default
  128 MiB window still reads), since sysupdate cannot join split files.
- Replacing an asset is not atomic, and downloads lag a replaced asset by
  about a second. A phone checking in that window sees the old manifest
  (nothing new) or a manifest and signature that don't match, a check error
  that the next check clears.
- A HackberryPi image is a Pi 5 image plus the HackberryPi overlay, but its
  image id is `hackberrypi-cm5` (`MARATHON_IMAGE_DEVICE`, set by
  `build-image.sh` when the overlay's apk is in `mkosi.packages`, and
  pipeline patch 0056), so a plain Pi 5 and a HackberryPi never read each
  other's feed. Images built before that say `raspberry-pi5`: a HackberryPi
  moves to its own feed by one reflash, as it must anyway to leave the old
  feed URL.

The repository's CI (`validate`) checks each feed on every release change
and daily: a good signature by `keys/marathon-ota.asc` (this repository's
`packaging/ota/marathon-ota.asc`), every asset listed in `SHA256SUMS` and
nothing else, the AppStream catalog's versions matching, every asset under
2 GiB, and small assets against their checksums. Signing stays on the
publisher's machine.

Proved on 2026-11-02 against the real repository with
`test/sysupdate-proof_marathon_edge` (an image id no image has, tiny
payloads): the host's systemd-sysupdate 259 with the Q25 transfer verified
`SHA256SUMS.gpg` with the OTA key through GitHub's redirect, installed
26110201 byte for byte, then 26110203 after two more publishes with
`--keep 2` had pruned 26110201's assets from the release, and kept two
roots; with the host's own keyring it refused the feed ("Signature
verification failed").

### What updates how

| | Updated by | Apps |
|---|---|---|
| system | the OS image (this document) | shell, the on-screen keyboard, Settings, Phone, Messages, Contacts, Camera, Clock, Reef, Deckard |
| Reef | Reef, from its signed catalogue | Pacific, Pilot, Maps, Music, Notes, Calendar, Mail, Gallery, and the other apps |

Every image keeps shipping the Reef-updated apps. Today an OS update is still
the only way any of them changes. The plan for Reef to update the apps the
image ships is in [Reef-updated Marathon apps](reef/marathon-catalogue.md#reef-updated-marathon-apps).
Reef installs a newer copy in the home directory, beside the image's read-only
one, and the newer of the two runs.

## Raspberry Pi 5 / HackberryPi CM5

The Pi 5 has no UEFI: its firmware loads `config.txt`, `kernel_2712.img`,
`initramfs_2712` and `cmdline.txt` from a FAT partition, and the postmarketOS
mkinitfs initramfs mounts an ext4 root. A/B follows the Raspberry Pi
[`autoboot.txt`](https://www.raspberrypi.com/documentation/computers/config_txt.html#autoboot-txt)
design: whole boot and root partitions per slot, chosen by `autoboot.txt`.
systemd-sysupdate only writes partitions on a GPT disk ("Disk … has no GPT
disk label, not suitable"), so the A/B image is GPT; the Pi 5 bootloader
reads GPT ([rpi-eeprom release notes](https://github.com/raspberrypi/rpi-eeprom/blob/master/firmware-2712/release-notes.md)).
[Bootlin's RAUC backend for the Pi 5](https://bootlin.com/?p=19769) and
[Ubuntu's piboot](https://ubuntu.com/hardware/docs/boards/explanations/piboot-ab/)
do the same swap.

### Layout (`mkosi.repart.ab-pi`, pipeline patches 0037 and 0038)

| # | GPT label | Type | Size | Holds |
|---|---|---|---|---|
| 1 | `marathon_autoboot` | ESP | 256 MiB | `autoboot.txt` only |
| 2 | `marathon_<v>_boot` | basic data | 512 MiB | the slot's whole boot partition: `config.txt`, `usercfg*.txt`, kernel, initramfs, `cmdline.txt`, DTBs, overlays |
| 3 | `_empty`, then the other boot slot | basic data | 512 MiB | |
| 4 | `marathon_<v>_root` | root (arm64) | 6 GiB | the slot's full ext4 root, `/etc` included |
| 5 | `_empty`, then the other root slot | root (arm64) | 6 GiB | |
| 6 | `marathon_data` | var | 1 GiB, grown to the end of the card on first boot | `/var`, `/home` (as `/var/home`), the `/etc` overlay's upper layer; LUKS2 from first boot on ([ENCRYPTION.md](ENCRYPTION.md)) |

The second slot pair is created empty in the image. `autoboot.txt` starts as

```
[all]
tryboot_a_b=1
boot_partition=2
[tryboot]
boot_partition=3
```

Each boot slot's `cmdline.txt` names its own root and boot partition by GPT
label, `pmos_root=/dev/disk/by-partlabel/marathon_<v>_root` and
`pmos_boot=…_boot`, so boot slot `<v>` finds root slot `<v>` wherever
sysupdate put it. It adds `panic=10` and drops `pmos.force-partition-resize`.

The mkinitfs hook `hooks-cleanup/50-marathon-ab.sh` runs after the slot's root
is mounted. On first boot it grows `marathon_data` to the end of the card,
encrypts it while it is still empty, and seeds it from the slot's `/var` and
`/home`. Every boot it unlocks it, asking for the PIN if one is set, mounts it on
`/var`, binds `/var/home` on `/home`, and mounts `/etc` as an overlay whose
upper layer is `/var/lib/marathon-ab/etc/upper`, so `/etc` changes made
before and after PID 1 starts persist across slots. Anything else written to
`/` stays in its slot. The sources are in `packaging/ota/pi/`;
`build-image.sh` installs them, and the transfers in
`packaging/ota/pi/sysupdate.d/`, for Pi A/B builds.

Settings → Erase all content empties `marathon_data` from the initramfs, in
`hooks-cleanup/40-marathon-factory-reset.sh` before this hook, and leaves
the slots and `autoboot.txt` alone ([FACTORY_RESET.md](FACTORY_RESET.md)).

### Update, trial and commit

1. sysupdate writes the root slot, then the boot slot, into the pair that
   does not hold the running version (`ProtectVersion=%A`).
2. At shutdown, `marathon-tryboot.service` runs `marathon-health --mode arm`:
   if a newer version has both slots written, it points `[tryboot]` at its
   boot partition, records the partition's start in its FAT32 hidden
   sectors, and writes `0 tryboot` to `/run/systemd/reboot-param`. Settings'
   "Restart now" (a logind reboot) then becomes `reboot '0 tryboot'`.
3. A version installed before a power-off or power loss is tried at the next
   boot: the same unit's `--mode boot` arms it and reboots before greetd.
   Each version gets two trial boots, counted once per boot, in
   `/var/lib/marathon-health/tryboot`.
4. On the trial boot `marathon-tryboot-health.service` waits for the shell's
   first frame, then swaps the two partitions in `autoboot.txt`, rewritten in
   place at the same length. Without a frame within
   `MARATHON_HEALTH_TIMEOUT_SECS` it reboots.
5. The firmware clears the tryboot flag before it starts the kernel, so any
   reboot or reset during a trial, including `panic=10`, the initramfs guard
   hook (180 s) and the 15 s systemd watchdog, boots the committed slot.

Settings shows a version that failed its trials as rolled back, from the same
`GetVersion` logic as on QEMU.

## Zinwa Q25

The Q25 boots the stock bootloader's U-Boot, then systemd-boot from an ESP
inside userdata's nested GPT. Partition 2 of that GPT is the ext4 carrier,
mounted at `/.q25-carrier/root`; the root is an ext4 image file on it,
`/var/lib/marathon/images/<name>.ext4`, which the carrier initramfs
loop-mounts as `/` from the entry's `q25.rootfs_file=`. `/home` is
`home.luks` in the same directory and outlives every root. Each root
carries its own kernel, initramfs, DTB and command line: `arm` copies the new
root's `/boot` to the ESP's `q25-boot/<name>` and boots its counted entry from
there, and the fallback keeps the old root's. A root armed by an older
`q25-root-install`, which copied the booted entry, starts once on the older
kernel; its `sync-boot` (in `q25-root-arm.service`, before `arm`) then points
that counted entry at its own files and restarts. U-Boot in `lk_a` follows
the root ([U-Boot](#u-boot)). Ubuntu Touch on Android hardware kept its root the same way, as a
`system.img` on userdata, and Android's Virtual A/B stages an update's
copy-on-write images as files in `/data`.

### Update, trial and commit

1. `marathon-10-q25-root.transfer` (`packaging/ota/q25/sysupdate.d`, which
   `build-image.sh` installs in every Q25 image) is a sysupdate
   `regular-file` target. It downloads
   `zinwa-q25_marathon_edge_<v>.ext4.zst`, checks it against the signed
   `SHA256SUMS`, unpacks it sparse into the images directory as
   `zinwa-q25_marathon_edge_<v>.ext4`, mode 0600, and keeps two such roots,
   never the running one (`InstancesMax=2`, `ProtectVersion=%A`). Roots
   flashed by hand under other names are not sysupdate's and stay. The
   carrier keeps room for two 32 GiB roots beside `/home`.
2. At shutdown, `q25-root-arm.service` runs `q25-root-install arm` once
   NetworkManager, BlueZ, ModemManager and sysupdated have stopped. For the
   newest installed root that is newer than `IMAGE_VERSION` and has no boot
   entry yet, it loop-mounts the new root, copies this phone's state into
   it (below), and writes `marathon-q25-b-<name>+3.conf`, a copy of the
   booted entry with only `q25.rootfs_file` changed;
   `marathon-q25-a-fallback.conf`, the booted entry itself; and
   `default marathon-q25-*` in `loader.conf`, backed up once as
   `loader.conf.before-<name>`. Other `marathon-q25-b-*` entries go. A root
   installed before a power loss is armed at the next boot, which then
   restarts before greetd.

   Before it copies anything, `arm` drops the `marathon-q25-*` entries whose
   root sysupdate has deleted, and the `q25-boot/<name>` directories that
   only they booted. A fallback whose root is gone becomes a copy of the
   booted entry, so it boots again even if the arm then fails. The booted
   entry, entries that are not `marathon-q25-*`, and everything on the ESP
   outside `q25-boot/` and those entries (firmware, U-Boot, hand-placed
   kernels) are left alone; `q25-boot/` is the updater's. An arm that still
   fails, for want of ESP space or otherwise, writes the version and the
   reason (`space` or `failed`) to `/run/marathon-update-arm-failed`. The
   boot-time arm runs before greetd, so the shell reads it at start:
   Settings > Software updates says the version couldn't be installed and
   why, a notification says so once, and the next restart tries again.
   The Jolla and the other carrier phones do the same with
   `marathon-carrier-root-install` (marathon-carrier r12,
   device-zinwa-q25-marathon r87).
3. systemd-boot boots the newest `marathon-q25` entry with tries left,
   renaming it `+2-1`, `+1-2`, `+0-3` (U-Boot has `CONFIG_FAT_WRITE` and
   renames files). Once `q25-boot-check` passes (greetd and the GPU guard
   active, and the shell drawing on the panel's own DRM driver, steady for
   20 s past a minute of uptime), `q25-boot-bless` drops the counter. An entry at `+0-3` sorts
   last and the fallback boots; Settings shows the version as rolled back,
   and it is never armed again.

The booted entry is found as `q25-boot-bless` finds it: the one whose
`options` equal `/proc/cmdline` less systemd-boot's `initrd=` words. When
several match (the fallback has the same options as the hand-made entry it
was copied from), ours wins, then the loader default. This firmware has
EFI runtime services off, so there is no `LoaderEntrySelected` or
`LoaderBootCountPath`, and `marathon-boot-health` does not run.

### State carried into a new root

Each root is a whole image, so the phone's own state in `/etc` and `/var`
is copied into the new one at arm time, in the spirit of Ubuntu Touch's
`writable-paths` and Alpine's `lbu`, as a fixed list in `q25-root-install`
taken from `scripts/q25/explain/per-phone-state.toml`: `machine-id`,
`hostname`, `machine-info`, `locale.conf`, `localtime`, `adjtime`, the SSH
host keys, NetworkManager's connections and `/var/lib/NetworkManager`, the
APN in `/etc/q25-modem/modem.conf`, `/var/lib/bluetooth`,
`/var/lib/q25-modem` (the modem's NV overlay), systemd's rfkill and
timesync state, the journal, crash dumps and battery history, and remote
login: sshd enablement, `/root/.ssh`, and each password in `/etc/shadow`,
moved onto the same account in the new root's own `/etc/shadow`.
Everything else comes fresh from the image, including the accounts
themselves, `/var/lib/deckard` (Android's data is in `/home`) and
system-wide Flatpaks in `/var/lib/flatpak` (Reef installs per user, in
`/home`). The running root arms the update, so an update from 26120301 or
earlier drops the password: with Remote connection on, save it again in
Settings > Developer tools afterwards.

When systemd-sysupdate finishes, systemd's `systemd-sysupdate-notify-sysext`
merges duranium's confext over `/etc`, and its `/etc/shadow`, with every
account locked, hides the one that holds the password. sudo and new SSH
logins then fail, and the arm carries the locked lines. Carrier roots and
the Q25 mask that unit and its loader twin, `systemd-sysupdate-notify-bootctl`
(marathon-carrier r9, device-zinwa-q25-marathon r84). A Jolla root without
the mask (26120601 and earlier) still drops the password on its way to the
next image: save it again in Settings before restarting, which writes it
into the merged `/etc`. Q25 26120501 kept its password across its update.

### U-Boot

U-Boot is the first part ("lk") of the `lk_a` partition; MediaTek's
`bl2_ext`, `aee`, `lk_main_dtb` and their certificates follow it, are the
phone's own and cannot be shipped. `scripts/build-zinwa-q25-image.sh`
builds U-Boot (`scripts/q25/build-q25-uboot.sh`, byte for byte the tested
binary) and writes it into the root as `/usr/lib/q25/u-boot-q25.bin`.
After `q25-boot-bless` on every boot that reached `boot-complete.target`,
`q25-lk-update.service` compares it with the U-Boot in `lk_a` and, if they
differ:

1. rebuilds the lk image as `gimme-uboot.py` does (new U-Boot padded to
   16 bytes under the old lk header and certificates, the other parts
   verbatim; checked byte-equal with `gimme-uboot.py` for three U-Boots);
2. saves the current `lk_a` as
   `/var/lib/marathon/lk/lk_a-<sha256 prefix>.img` on the carrier (the
   three newest are kept);
3. writes `lk_a` with `fsync`, reads it back and compares the hash; on a
   mismatch it writes the saved image back.

It leaves an `lk_a` alone that holds no Marathon U-Boot (stock LK) or whose
part list does not parse, and a U-Boot too big for the hand-off below
(0x120 4 KiB blocks). So an update brings its U-Boot only after a boot of
the new root was blessed, and a rollback brings the older root's U-Boot
back the same way. `lk_b` keeps the U-Boot it was installed with.

U-Boot has no fastboot (its USB gadget does not start on the Q25, and
`devices/zinwa/q25/u-boot/0005` dropped the step). It runs a one-shot test
boot if Linux armed one (`Q25ONCE1` in `misc`'s block
0x7f, cleared and read back before it runs `/q25-oneshot/env.txt` from the
ESP), then the CPU0 hand-off: it sets the modem bank remaps and EMI MPU
regions 22-27 for CONNSYS and the modem, and restarts itself from `lk_a`
through BL31's `MTK_SIP_KERNEL_BOOT`, the way LK starts Linux. Without it
CPU0 corrupts memory. The restarted U-Boot adds
`/chosen/marathon,mtk-kernel-boot` to the DT; `q25-platform-prepare`
takes CPU0 offline before udev starts unless that property is there.
It also passes the preloader's boot tags on as `/chosen/marathon,boot-reason`
and `marathon,boot-mode` (MediaTek's numbers: reason 1 is a charger); a
charger-started phone boots `marathon-charging.target`, the battery on the
splash, instead of the session (`marathon-charger`).
`/loader/q25-no-handoff` on the ESP skips the hand-off (CPU0 then stays
offline); a failed hand-off step falls back to the same path.

To put back a saved `lk_a`: `dd` it to `/dev/disk/by-partlabel/lk_a` from
a running Marathon, or write it with mtkclient in download mode if U-Boot
does not start.

### Publishing

```sh
MARATHON_OTA_CHANNEL=test scripts/build-zinwa-q25-image.sh --bump
# on a test phone running it (Before publishing: the power check, above)
scripts/power/power-check <phone> --minutes 10
scripts/ota/marathon-ota publish --image-dir ~/.cache/marathon-build/q25/zinwa-q25_marathon_edge \
    --version <IMAGE_VERSION> --feed /mnt/deckard-build/marathon-feeds/test --gnupghome ~/.marathon-secrets/ota/gnupg \
    --notes notes.txt --github patrickjquinn/marathon-updates --channel test
```

The whole release, with the install images and app updates that go out
with it, is in [RELEASING.md](RELEASING.md).

A phone running a root flashed by hand under its old name updates the same
way: that root is the fallback of the first update, and stays on the
carrier until removed by hand.

## Per-device status

| Device | Boot chain | Rollback today | Needed |
|---|---|---|---|
| QEMU dev-sim (qemu-aarch64) | UEFI (AAVMF) → systemd-boot → UKI | yes, with `MARATHON_IMAGE_LAYOUT=ab` | validation on an image build (below); then make `ab` the QEMU default |
| Librem 5 | U-Boot `boot.scr` → kernel + initramfs from ext4 partition 1 | no | either U-Boot's EFI loader → systemd-boot (duranium's plan; FAT write and EFI variables at runtime to verify), or U-Boot `bootcount`/`bootlimit`/`altbootcmd` choosing the slot, with marathon-health clearing `bootcount`/`upgrade_available` via `fw_setenv` |
| PinePhone | U-Boot (our `u-boot-pinephone-marathon` fork) `boot.scr` | no | same as the Librem 5; we already build its U-Boot, so `CONFIG_BOOTCOUNT_LIMIT` is in reach |
| Raspberry Pi 5 / HackberryPi CM5 | Pi firmware → `autoboot.txt` (`tryboot_a_b=1`) → the slot's FAT boot partition → mkinitfs → ext4 root slot by GPT label | yes, with `MARATHON_IMAGE_LAYOUT=ab` (GPT) | validated on the HackberryPi 2026-10-17 ([results](#hackberrypi-validation)). One failed trial falls back; each version gets two |
| Zinwa Q25 | U-Boot (lk) → systemd-boot on the nested-GPT ESP → carrier initramfs → root file `q25.rootfs_file=` | yes, every image ([Zinwa Q25](#zinwa-q25)) | on-device validation; systemd-boot's counter renames on this U-Boot are unproven |
| Jolla Phone (2026) | LK → U-Boot in `boot_b` → systemd-boot on the ESP inside `userdata` → carrier initramfs → root file | yes, every image (`marathon-carrier`, `packaging/ota/carrier`) | developer feed `test/jolla-jp2601_marathon_edge` is published; no stable release yet |
| Minimal Phone MP01 | LK → U-Boot in `boot_b` → systemd-boot on the ESP inside `userdata` → carrier initramfs → root file | yes: boot-counted entries, blessed by `marathon-carrier-boot-bless` (the firmware has no EFI variables) | no published feed yet; U-Boot updates from the root wait on #540 |
| OnePlus 6 | Android boot.img → U-Boot → EFI | untested | the EFI path should work as on QEMU; needs a device |

`AB_DEVICES` in `mkosi-configure.py` (`qemu-aarch64`, `raspberry-pi5`), with
each device's repart directory, and its device branches are the per-device
hooks. A device joins once its boot chain can try a slot and fall back.

## QEMU validation

No step here has been run yet: the pieces are unit-tested, and
`scripts/ota/test_marathon_ota.py` runs the real `systemd-sysupdate` against a
published feed (UKI transfer only, since partitions need a disk).

Disk: about 30 GB free. Each A/B build leaves about 5 GB in `mkosi.output`
(the raw disk plus split partitions), and a build needs about 8 GB more while it
runs. The device disk copy grows to about 6 GB once its root and second slot
are written. Each published version is about 2 GB.

1. **Trees.** The existing duranium tree predates 0035/0036, and bootstrap.sh
   refuses to update it. Restore the locally rewritten `mkosi.conf`
   (setup-trees.sh redoes its RootPassword edit), then apply:
   ```sh
   D=~/.cache/marathon-build/duranium
   git -C $D checkout -- mkosi.conf
   git -C $D am $PWD/packaging/pipeline-patches/0035-*.patch $PWD/packaging/pipeline-patches/0036-*.patch
   ```
   Drop the cached shell and base-config apks, since their pkgrel did not
   change: `rm $D/mkosi.packages/marathon-shell-1*.apk $D/mkosi.packages/marathon-base-config-*.apk`.
2. **Key.** `scripts/ota/marathon-ota keygen --gnupghome ~/.marathon-secrets/ota/gnupg --export packaging/ota/marathon-ota.asc`
3. **Image N.** `MARATHON_IMAGE_LAYOUT=ab MARATHON_OTA_URL=http://10.0.2.2:8080 scripts/build-qemu-image.sh --bump`
   (10.0.2.2 is the host as QEMU's user network sees it). Copy it out as the
   device disk: `mkdir -p ~/ota-qemu-test && cp --sparse=always $D/mkosi.output/qemu-aarch64_marathon_edge/qemu-aarch64_marathon_edge_<N>.raw ~/ota-qemu-test/device.raw`
4. **First boot.** `MARATHON_QEMU_IMAGE=~/ota-qemu-test/device.raw scripts/qemu/lib/boot-image.sh`
   (UEFI, because the image has a `/usr` partition; VNC on :5905, SSH on
   :2233, root password `marathon`). Check:
   - `lsblk -o NAME,PARTLABEL,SIZE` shows `duranium_<N>_usr`, `duranium_<N>_vty`, two `_empty` partitions, and `pmOS_root` (LUKS)
   - `systemctl status marathon-boot-health systemd-bless-boot` both succeeded, and `bootctl list` shows the `<N>` entry with no tries left/done (blessed)
   - `busctl call org.freedesktop.sysupdate1 /org/freedesktop/sysupdate1 org.freedesktop.sysupdate1.Manager ListTargets` lists `host`
   - Settings → Software updates: "Not checked yet", Marathon OS `<N>`
5. **Image N+1 and publish.** `MARATHON_IMAGE_LAYOUT=ab MARATHON_OTA_URL=http://10.0.2.2:8080 scripts/build-qemu-image.sh --bump`, then
   ```sh
   scripts/ota/marathon-ota publish --image-dir $D/mkosi.output/qemu-aarch64_marathon_edge \
       --version <N+1> --feed ~/ota-qemu-test/feed --gnupghome ~/.marathon-secrets/ota/gnupg --notes notes.txt
   python3 -m http.server 8080 --bind 127.0.0.1 --directory ~/ota-qemu-test/feed
   ```
6. **Gating.** In the guest, `nmcli connection modify "Wired connection 1" connection.metered yes`.
   Settings → pull down → Check now → "Marathon OS <N+1> is available" with its
   size and notes. Tap Download and install → "Connect to Wi-Fi…", with nothing
   downloaded (the http.server log shows only `SHA256SUMS*` and the catalog).
   Set `connection.metered no`.
7. **Update.** Download and install → progress → "ready to install" →
   Restart now. `bootctl list` shows `<N+1>` booted and blessed. `IMAGE_VERSION`
   in `/etc/os-release` is `<N+1>`, and Settings shows Up to date after a check.
   The splash says "Finishing update…" on that boot, the Hub then has
   "Updated to Marathon `<N+1>`" (and no "Restart to finish updating" left
   over), and a second reboot shows the plain splash.
   Negative check: re-sign `SHA256SUMS` with another key and Check now gives an
   error naming the signature.
8. **Forced failure → rollback.** Build N+2 with a shell that never starts and a
   short health timeout. These are one-off files in the generated tree's
   `mkosi.extra`; remove them right after the build:
   ```sh
   mkdir -p $D/mkosi.extra/usr/lib/systemd/system/greetd.service.d $D/mkosi.extra/usr/lib/systemd/system/marathon-boot-health.service.d
   printf '[Unit]\nConditionPathExists=/ota-test-never\n' > $D/mkosi.extra/usr/lib/systemd/system/greetd.service.d/ota-test.conf
   printf '[Service]\nEnvironment=MARATHON_HEALTH_TIMEOUT_SECS=60\n' > $D/mkosi.extra/usr/lib/systemd/system/marathon-boot-health.service.d/ota-test.conf
   MARATHON_IMAGE_LAYOUT=ab MARATHON_OTA_URL=http://10.0.2.2:8080 scripts/build-qemu-image.sh --bump
   rm -r $D/mkosi.extra/usr/lib/systemd/system/greetd.service.d $D/mkosi.extra/usr/lib/systemd/system/marathon-boot-health.service.d
   scripts/ota/marathon-ota publish --image-dir $D/mkosi.output/qemu-aarch64_marathon_edge --version <N+2> --feed ~/ota-qemu-test/feed --gnupghome ~/.marathon-secrets/ota/gnupg
   ```
   On the guest (still on N+1), install `<N+2>` from Settings and restart. Expect
   three boots of `<N+2>`, each about 60 s after boot with no shell, then a
   reboot (`journalctl -b -1 -u marathon-boot-health` shows "no shell frame
   within 60s"). The fourth boot is `<N+1>`. Settings then shows "Marathon OS
   <N+2> didn't start" and "Your phone went back to <N+1>", and `bootctl list`
   shows the `<N+2>` entry with 0 tries left.
9. Clean up: `rm -rf ~/ota-qemu-test`, and delete the extra builds from `$D/mkosi.output`.

## HackberryPi validation

Run on 2026-10-17 (images 26101702 → 26101705 → 26101706), all steps passed:

| Step | Result |
|---|---|
| 3. Image N (26101702), flashed in place over SSH from RAM | boots GPT on EEPROM 2025-06-13; six partitions, data grown to 16.5 GiB; tryboot 0, partition 2; `/etc` overlay and `/var`, `/home` on data |
| 4. N+1 (26101705) | automatic check found it, downloaded in the background with progress and notes, "Restart to finish updating" notification; Restart now → one reboot (31 s) to tryboot 1, partition 3; "partition 3 committed"; `[all]` 3 / `[tryboot]` 2; Bluetooth pairing, files, settings and Wi-Fi kept; "Updated to Marathon 26101705" on the lock screen |
| 5. Bad N+2 (26101706, no shell) | two trials on partition 2, each falling back after 60 s, the second armed by the early-boot catch-all; then "26101706 failed its trial boots; staying on 26101705"; `[all]` still 3; lock screen and Settings say it didn't start and went back |
| Later: 26101709 → 26101801 (2026-10-18) | Check now → download and install in under 5 min with bulleted notes → Restart now → one reboot, no firmware stall; "partition 2 committed" 9 s after boot; `/etc` upper layer kept, the image's new `device-profile.conf` took effect |
| 26101802 (bad splash hand-off) | greetd hung in VT_WAITACTIVE, no shell frame; two trials fell back, "26101802 failed its trial boots; staying on 26101801" — a real-world fallback |
| 26101803 → 26101804 (2026-10-18) | the download showed in the Hub as "Downloading update · NN%" with a bar, then "Restart to finish updating" with Restart now / Tonight; Restart now from the Hub → one reboot, "partition 2 committed" |

Found and fixed on the way: A/B builds never reached mkosi's configure
script (patch 0039); systemd 262's sysupdate1 has `Acquire` + `Install`, not
`Update`; duranium's first-boot `systemd-repart` ran on the Pi. One
post-fallback boot stalled 90 s in `plymouth show-splash`, and the firmware
sometimes stops at its "loading … starting" handoff; both predate A/B and are
tracked in docs/testing/OEM_TEST_HACKBERRYPI_2026-10-17.md.

The host serves the feed at 192.168.68.78; the device is
`root@192.168.68.79`. Reading the tryboot flag and booted partition:
`printf '%d\n' 0x$(od -An -tx1 -v /proc/device-tree/chosen/bootloader/tryboot | tr -d ' \n')`
(likewise `partition`).

1. **Before.** On the device: `du -sh /boot; du -sxh /; df -h /` (the slots
   are 512 MiB and 6 GiB). Power it off and back up the
   card with the USB reader: `sudo dd if=/dev/sdX of=~/hackberry-backups/pre-ab.img bs=4M`.
2. **Trees.** As in [QEMU validation](#qemu-validation) step 1, apply
   0035–0038 to the existing duranium tree (stash its local `mkosi.conf`
   edit around `git am`), and drop the cached `marathon-shell` apk.
3. **Image N.** `MARATHON_IMAGE_LAYOUT=ab MARATHON_OTA_URL=http://192.168.68.78:8080 scripts/build-hackberry-cm5-image.sh --bump`,
   then `scripts/flash/flash-hackberry-cm5.sh /dev/sdX`. This first boot is
   also the test that this card boots GPT. Check `lsblk -o NAME,PARTLABEL,PARTTYPE,SIZE`
   (six partitions, `marathon_data` grown), tryboot 0 and partition 2,
   `findmnt /var /home /etc /boot`, `systemd-sysupdate list`, and Settings →
   Software updates showing N. Add a Wi-Fi network, change the time zone,
   put a file in `~`, note `/etc/machine-id`, reboot twice: all unchanged.
4. **Image N+1.** Build again with `--bump`, then
   ```sh
   scripts/ota/marathon-ota publish --image-dir $D/mkosi.output/hackberrypi-cm5_marathon_edge \
       --version <N+1> --feed ~/ota-test/feed --gnupghome ~/.marathon-secrets/ota/gnupg --notes notes.txt
   python3 -m http.server 8080 --bind 192.168.68.78 --directory ~/ota-test/feed
   ```
   (open 8080/tcp on the host while testing). Settings → Check now → install
   → Restart now. Expect one reboot to tryboot 1, partition 3, `IMAGE_VERSION`
   N+1, `journalctl -u marathon-tryboot-health` saying partition 3 was
   committed, and `autoboot.txt` (mount partition 1 read-only) with
   `boot_partition=3` under `[all]` and `2` under `[tryboot]`. A plain reboot
   stays on N+1 with tryboot 0, and step 3's changes are still there.
   Variant: install, power off, power on: one extra reboot into the trial.
5. **Bad image N+2.** Build with the one-off drop-ins from QEMU step 8, using
   `marathon-tryboot-health.service.d` for the 60 s timeout, publish, install,
   restart. Expect a trial on partition 2 with no shell, "no shell frame
   within 60s", a reboot to N+1 on partition 3, a second trial, then N+1
   staying up; Settings shows N+2 didn't start; `[all]` is still 3.
6. Close the port. Keep `~/ota-test`: images built with this `MARATHON_OTA_URL` go on checking its feed.

If the card does not boot at step 3, re-flash the backup. A torn
`autoboot.txt` (power lost during a commit) is fixed by mounting partition 1
on the host and rewriting it.

## Known gaps

- Full-image downloads only (about 2 GB per update); no delta or casync.
- No staged rollout percentage; one feed per channel and image id.
- GitHub asset replacement is not atomic ([Hosting](#hosting-github-releases)).
- duranium's dev-tools sysext/confext are no longer updated: their pmOS
  transfers are dropped, and Marathon does not publish them yet.
- The UEFI boot path cannot take the dev-sim's extra kernel arguments
  (`video=`, serial console) because systemd-stub ignores SMBIOS extras on
  this image. The display mode comes from the virtio-gpu EDID.
- A hang before userspace (kernel or initrd) does not reboot on its own; it
  needs a watchdog or a manual reset to spend the try.
- `duranium-set-channel` (from postmarketos-duranium) only rewrites pmOS's
  URLs, so it does nothing on Marathon images.
- Raspberry Pi: a kernel that hangs without panicking before PID 1 starts its
  watchdog sits until the device is power-cycled, which then boots the
  committed slot. The bootloader watchdog (EEPROM 2025-06-20 and later) and
  `PARTITION_WALK=1` (on by default from 2025-08-13) would harden this; the
  HackberryPi's EEPROM is 2025-06-13.
- Raspberry Pi: going from the single-root image to A/B needs a re-flash.
- Zinwa Q25: nothing reboots a trial whose session never comes up
  (`q25-boot-check` fails and the entry stays unblessed); each restart by
  hand spends a try.
- Zinwa Q25: an update from a root whose `q25-root-install` predates
  `q25-boot` (1.0) boots the new root once on the old kernel, with the new
  root's modules, until `sync-boot` restarts it on its own; drivers that
  need a newer kernel's symbols fail to load for that one boot.
- Zinwa Q25: `q25-boot` holds two kernels, the counted entry's and the
  fallback's, about 30 MB each on a 236 MB ESP. `arm` first drops the boot
  files of roots that are gone; when the update still does not fit (an ESP
  filled by hand), it is not armed and Settings says so.
- Carrier phones: from sysupdate deleting the fallback's root at download
  until the arm at the next shutdown, the fallback names a root that is
  gone. Only a trial falls back, and a trial starts only from an arm, which
  repoints it first.
- Zinwa Q25: the state carried into a new root is a fixed list; state
  outside it written on the running root stays in that root.
- Zinwa Q25: `q25-lk-update` writes `lk_a` only and nothing falls back to
  another U-Boot: one that does not start needs mtkclient to put the saved
  `lk_a` back.
