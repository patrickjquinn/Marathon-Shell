# Installing Marathon on the Jolla Phone (2026)

> **Not ready for a stock phone yet.** An install needs a release that
> carries `boot-uboot-jp2601.img`, Marathon's U-Boot for `boot_b`. Releases
> up to 26121502 carry only the `userdata` image. Until a release with both
> is out, stop after [step 3](#3-unlock-the-bootloader). Steps marked
> **TODO: confirm** or **Confirm on device** are not checked yet.

This replaces Sailfish OS on the Jolla Phone (2026), model JP2601. **Everything
in the phone's internal storage is erased**: your apps, accounts, photos and
files. Copy off anything you want to keep first.

Marathon leaves Jolla's own bootloader (LK) where it is. The install writes
two partitions over USB with `fastboot`:

| Partition | Becomes |
|---|---|
| `boot_b` | Marathon's U-Boot, packed as an Android boot image. LK starts it from slot B. |
| `userdata` | A disk image with its own GPT (4 KiB sectors): an ESP (systemd-boot, kernel, initramfs, device tree) and the carrier, an ext4 file system that holds the Marathon root as a file in `/var/lib/marathon/images/`. |

The install writes nothing else: not `lk_a`/`lk_b`, `preloader`, `vbmeta`,
`boot_a`, `nvram`, `nvdata`, `md1img` or `seccfg`. Slot A keeps Sailfish's
boot image. Once running, Marathon marks slot B as started successfully in
`misc`.

LK starts U-Boot from `boot_b`. U-Boot finds the ESP inside `userdata` and
starts systemd-boot, and the initramfs boots the root file
(`devices/jolla/jp2601/BRINGUP.md`, "The Marathon image").

## What you need

- A PC with `fastboot` (Android platform-tools), `zstd`, `sha256sum` and
  `gpg`. On Debian or Ubuntu:
  `sudo apt install fastboot zstd gnupg`.
- About 6 GB of free disk space: 1.8 GB for the download and 3.5 GB for
  the decompressed image.
- A USB-C cable that carries data.
- The phone charged to at least half.

> **Confirm on device:** whether `fastboot` from Windows and macOS works
> with the phone. This guide is written for Linux.

## 1. Back up

Installing Marathon erases the phone.

- Copy your photos, files and anything else you want off the phone: to a PC,
  to a microSD card, or to a cloud account.
- Note your accounts and passwords: nothing from Sailfish OS carries over.
- Save the phone's own `boot_b`, so you can put it back later. Turn on
  developer mode and SSH in Sailfish (Settings > Developer tools), then,
  from the PC, as root on the phone, read it out:

  ```sh
  ssh defaultuser@<phone's address> 'devel-su dd if=/dev/block/by-name/boot_b bs=4M' > boot_b.img
  ```

  `boot_b` is 64 MiB. Do the same for `misc` if you want it too.

> **TODO: confirm** the `ssh`/`devel-su` line (the user name, and whether
> `devel-su` asks for its password there; the maintainer's backup ran
> `dd if=/dev/block/by-name/<partition>` as root over SSH), and whether
> Sailfish OS itself lives in `userdata` (so that writing it also removes
> Sailfish, not only your data).

## 2. Allow bootloader unlocking in Sailfish OS

On the phone, in Sailfish OS:

1. Open Settings > Developer tools and turn on developer mode.
2. On the same page, turn on the switch that allows bootloader unlocking.
   It needs Sailfish OS 5.2 or later.

> **Confirm on device:** the switch's exact label, and that no unlock code
> or account step is needed.

## 3. Unlock the bootloader

Put the phone into fastboot (LK's fastboot mode) and connect it to the PC:

1. Switch the phone off, then on.
2. When the Jolla logo appears, hold Volume Up. A menu shows Recovery Mode,
   Fastboot Mode and Normal Mode.
3. Move to Fastboot Mode with Volume Up and choose it with Volume Down.

> **Confirm on device:** these key presses. They come from a user's account
> of reaching Recovery Mode the same way.

Check that the PC sees the right phone:

```sh
fastboot devices
fastboot getvar product      # product: k6858v1_64
```

Stop if `product` is anything other than `k6858v1_64`.

Unlock it and confirm on the phone:

```sh
fastboot flashing unlock
```

The phone answers `(bootloader) Start unlock flow`.

> **Confirm on device:** that `fastboot flashing unlock` is the command (it
> is MediaTek LK's usual one), what the phone shows to confirm it, and
> whether it erases `userdata`. Assume it does.

Then check:

```sh
fastboot getvar unlocked      # unlocked: yes
```

> **Confirm on device:** what an unlocked phone shows at each start (a
> warning screen, and how long it stays).

## 4. Download and check the release

Releases are on
[Marathon-Shell Releases](https://github.com/patrickjquinn/Marathon-Shell/releases),
tagged `jolla-jp2601-<version>`. Take the newest that has these three files:

| File | What it is |
|---|---|
| `jp2601-duranium-<date>-<rev>.userdata.img.zst` | The whole `userdata` partition, compressed: the ESP and the Marathon root. Decompressed, it is an Android sparse image for `fastboot flash userdata`. |
| `boot-uboot-jp2601.img` | Marathon's U-Boot as a boot image for `boot_b`: exactly 64 MiB, U-Boot as the kernel, zeroes after it. |
| `jp2601-duranium-<date>-<rev>.SHA256SUMS` | Checksums of the files above, and of the root on its own (`.ext4`, `.ext4.zst`), which the release does not carry. |

> **TODO: confirm** the first release that carries `boot-uboot-jp2601.img`,
> and put its tag and file names here.

```sh
R=https://github.com/patrickjquinn/Marathon-Shell/releases/download/jolla-jp2601-<version>
N=jp2601-duranium-<date>-<rev>
curl -fLO "$R/$N.userdata.img.zst"
curl -fLO "$R/boot-uboot-jp2601.img"
curl -fLO "$R/$N.SHA256SUMS"
sha256sum -c --ignore-missing "$N.SHA256SUMS"
```

Each file it finds must say `OK`. Then decompress the image and check that
too:

```sh
zstd -d "$N.userdata.img.zst"
sha256sum -c --ignore-missing "$N.SHA256SUMS"
```

### The signature

The install release has no signature of its own. The over-the-air feed
does: its `SHA256SUMS` is signed (`SHA256SUMS.gpg`) with the Marathon update
key, `packaging/ota/marathon-ota.asc` in this repository, fingerprint
`433D 273D C2C2 7285 A967 1D42 77C1 77A0 4B29 56BD`. The feed's root for a
version is the same file as the release's `.ext4.zst`, so you can check that
the root is the one Marathon signed (`<v>` is the release's version, such as
26121502):

```sh
curl -fLO https://raw.githubusercontent.com/patrickjquinn/Marathon-Shell/main/packaging/ota/marathon-ota.asc
F=https://github.com/patrickjquinn/marathon-updates/releases/download/test/jolla-jp2601_marathon_edge
mkdir feed && curl -fL -o feed/SHA256SUMS "$F/SHA256SUMS" -o feed/SHA256SUMS.gpg "$F/SHA256SUMS.gpg"
gpg --import marathon-ota.asc
gpg --verify feed/SHA256SUMS.gpg feed/SHA256SUMS
grep "jolla-jp2601_marathon_edge_<v>.ext4.zst" feed/SHA256SUMS
grep "$N.ext4.zst" "$N.SHA256SUMS"
```

`gpg` must say `Good signature from "Marathon OS updates"` with that
fingerprint, and the two `grep` lines must show the same checksum. This works
only while that version is the developer feed's newest, and it covers the
root only: not the kernel and initramfs in the image's ESP, and not
`boot-uboot-jp2601.img`.

> **TODO: confirm** whether install releases should carry a signed
> `SHA256SUMS.gpg` covering the `userdata` and `boot_b` images (the Q25's
> don't either), and if so change this section to check that instead.

## 5. Install

With the phone in fastboot and unlocked:

```sh
fastboot flash userdata "$N.userdata.img"     # the decompressed sparse image
fastboot flash boot_b boot-uboot-jp2601.img
fastboot --set-active=b
fastboot reboot
```

Writing `userdata` takes several minutes. Do not unplug the phone until
`fastboot reboot` returns.

- `boot-uboot-jp2601.img` is a plain (not sparse) 64 MiB image, written
  whole: the phone takes downloads of up to 128 MiB
  (`max-download-size: 0x8000000`). Its zeroes overwrite what Sailfish's
  boot image left in `boot_b`. U-Boot needs zeroes at 63 MiB for the
  marker it writes there at every start, and does not start the OS without
  it.
- A stock phone starts from slot A (`current-slot: a`), so
  `--set-active=b` is needed for LK to start U-Boot.
- The phone keeps starting Sailfish's slot A until `--set-active=b`, so an
  interrupted install can be run again from the start.

> **TODO: confirm** on a stock phone: that these four commands, in this
> order, start Marathon, and that `vbmeta` needs no change (the stock
> `boot_b` has no AVB footer either, and the phone reports `secure: no` once
> unlocked).

## 6. First start

- LK starts U-Boot, which starts Marathon. If U-Boot finds no OS to start,
  it puts the phone back in fastboot after 20 seconds.
- The first start takes a few minutes longer than later ones: Marathon grows
  the carrier into the whole of `userdata` and makes the encrypted `/home`
  (a LUKS2 file on the carrier, with no PIN yet; see
  [ENCRYPTION.md](../ENCRYPTION.md)).
- Setup starts. The PIN you choose there locks `/home`. From the next start
  on, Marathon's PIN pad asks for it before the home screen.
- If you forget the PIN, `/home` cannot be recovered. Install again.
- Marathon marks slot B as started successfully a minute into each session.
  Without that, LK would go back to slot A after seven starts.

## What works

From `devices/jolla/jp2601/BRINGUP.md` and the release notes of 26121101
and 26121502.

| | |
|---|---|
| Marathon shell and apps, on the GPU (Mali-G610, Panthor) | yes |
| Touch, the startup PIN pad, encrypted `/home` | yes |
| Over-the-air updates with boot counting and rollback | yes |
| Calls, mobile data, SIM swapped while running | yes |
| Wi-Fi | yes |
| Speakers and earpiece | yes |
| Cameras (hardware image processor), video recorded on the hardware encoder | yes |
| Fingerprint unlock | yes |
| Android apps (Deckard) | yes |
| microSD card | yes |
| Battery level and charging | yes |
| Hardware video decode (H.264, HEVC) | yes; VP9 no |
| Bluetooth, GNSS, NFC, The Other Half covers | **TODO: confirm** |
| Screen-off power | the Jolla's screen-off power work is not in 26121502 yet |

> **TODO: confirm** this table against a phone. BRINGUP.md's own table
> ("What the first image carries") is from the first image and still lists
> the modem, Wi-Fi, Bluetooth, GNSS, audio, camera and NFC as missing; the
> commits and release notes since then say otherwise for most of them.

Builds published so far are developer builds, published overnight with no
soak. Report problems at
<https://github.com/patrickjquinn/Marathon-Shell/issues> with what you did and
the version from Settings > About device. A bug report from Settings >
Developer tools > Create bug report helps.

## Updates

Updates come over the air from
[marathon-updates](https://github.com/patrickjquinn/marathon-updates/releases),
signed with the update key above ([OTA.md](../OTA.md)). The stable feed for the
Jolla (`stable/jolla-jp2601_marathon_edge`) has no published release now;
the developer feed (`test/jolla-jp2601_marathon_edge`) has. To get updates,
turn on **Settings > Software updates > Developer updates**.

A new root is downloaded next to the running one on the carrier, and at the
next restart it boots as a trial. The previous root stays as the fallback:
the phone goes back to it if the new one fails to start three times. `/home`,
Wi-Fi networks and the phone's settings carry over
(`marathon-carrier-root-install`). Once a new root has started well,
`jp2601-uboot-update` also updates U-Boot in `boot_b` and keeps the old one
in `/var/lib/marathon/boot_b-head.prev`.

## Going back to Sailfish OS

Jolla has said that it will provide flashable Sailfish OS images and fastboot
instructions for this phone, but none are published yet. Until they are,
going back to Sailfish depends on what you saved in step 1.

> **Confirm on device:**
>
> - Whether `fastboot flash boot_b boot_b.img` (the backup from step 1) and
>   `fastboot --set-active=a` start Sailfish OS again, or whether Sailfish
>   also needs its `userdata` back (a full reflash with Jolla's images).
> - Whether to relock the bootloader (`fastboot flashing lock`, which erases
>   the phone again) only after Sailfish is back.

## Reinstalling, or when Marathon does not start

Put the phone in fastboot and run [step 5](#5-install) again with a newer
release. That erases `/home`.

When U-Boot finds no OS to start, it puts the phone in fastboot by itself
after 20 seconds. `boot-uboot-jp2601.img` has no rescue system at 4 MiB, so
that is where a failed start ends. If U-Boot itself fails, it restarts the
phone, and after seven failed starts LK falls back to slot A.

## Building the image yourself

```sh
./scripts/build-jolla-jp2601-image.sh
```

It writes the root, the `userdata` image, `boot-uboot-jp2601.img` and a
`.SHA256SUMS` to `$JP2601_IMAGE_OUT` (default `$MARATHON_BUILD_DIR/jp2601`).
U-Boot and its boot image come from `scripts/jolla/build-jp2601-uboot.sh`,
which checks the boot image's layout with
`scripts/jolla/check-jp2601-boot-image.py`; U-Boot also goes in the root as
`/usr/lib/jp2601/u-boot-jp2601.lz4`. The kernel builds from source
(`packaging/packages/linux-mt6858`). CI builds the same image
(`.github/workflows/image.yml`, `device=jolla-jp2601`).
