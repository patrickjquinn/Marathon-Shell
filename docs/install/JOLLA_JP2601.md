# Installing Marathon on the Jolla Phone (2026)

> **Not ready for a stock phone yet.** Every release so far is only the
> `userdata` image. It boots only on a phone whose `boot_b` already holds
> Marathon's U-Boot, and that U-Boot boot image is not published yet. Until
> it is, stop after [step 3](#3-unlock-the-bootloader). The steps marked
> **TODO: confirm** are still open.

This replaces Sailfish OS on the Jolla Phone (2026), model JP2601. **Everything
in the phone's internal storage is erased**: your apps, accounts, photos and
files. Copy off anything you want to keep first.

Marathon leaves Jolla's own bootloader (LK) where it is. The install writes
two partitions over USB with `fastboot`:

| Partition | Becomes |
|---|---|
| `boot_b` | Marathon's U-Boot, packed as an Android boot image. LK starts it from slot B. |
| `userdata` | A disk image with its own GPT (4 KiB sectors): an ESP (systemd-boot, kernel, initramfs, device tree) and the carrier, an ext4 file system that holds the Marathon root as a file in `/var/lib/marathon/images/`. |

Nothing else is written: not `lk_a`/`lk_b`, `preloader`, `vbmeta`, `boot_a`,
`misc`, `nvram`, `nvdata`, `md1img` or `seccfg`. Slot A keeps Sailfish's
boot image.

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

> **TODO: confirm** that `fastboot` on Windows and macOS works with the
> phone's LK, or say Linux only.

## 1. Back up

Unlocking the bootloader and installing Marathon both erase the phone.

- Copy your photos, files and anything else you want off the phone: to a PC,
  to a microSD card, or to a cloud account.
- Note your accounts and passwords: nothing from Sailfish OS carries over.

> **TODO: confirm** whether unlocking already erases user data on this phone,
> and whether Sailfish OS itself lives in `userdata` (so that writing it also
> removes Sailfish, not only your data).
>
> **TODO: confirm** how to save the phone's own `boot_b` and `misc` before
> the install (for example `dd` from a root shell on Sailfish, and the
> partition paths there), so there is a copy to go back to.

## 2. Allow bootloader unlocking in Sailfish OS

On the phone, in Sailfish OS:

1. Turn on developer mode: Settings > Developer tools.
2. In the developer settings, turn on the switch that allows bootloader
   unlocking.

> **TODO: confirm** the exact menu path and switch name, and whether Jolla
> needs an unlock code or account step first.

## 3. Unlock the bootloader

Put the phone into fastboot (LK's fastboot mode) and connect it to the PC.

> **TODO: confirm** how to get into fastboot from Sailfish OS: the key
> combination at power-on, or a command such as `devel-su reboot bootloader`.

Check that the PC sees it:

```sh
fastboot devices
fastboot getvar product
```

> **TODO: confirm** what `getvar product` prints on a JP2601, so the guide
> can tell you to stop if it is anything else.

Unlock it and confirm on the phone:

```sh
fastboot flashing unlock
```

> **TODO: confirm** the unlock command for the JP2601's LK
> (`fastboot flashing unlock` is the MediaTek LK's usual one and the Minimal
> Phone's; some phones use `fastboot oem unlock`), and what the phone shows
> to confirm it.

Then check:

```sh
fastboot getvar unlocked      # yes
```

> **TODO: confirm** what an unlocked phone shows at each start (a warning
> screen and how long it stays), so people know it is expected.

## 4. Download and check the release

Releases are on
[Marathon-Shell Releases](https://github.com/patrickjquinn/Marathon-Shell/releases),
tagged `jolla-jp2601-<version>`. The current one is
[`jolla-jp2601-26121502`](https://github.com/patrickjquinn/Marathon-Shell/releases/tag/jolla-jp2601-26121502).
Download both files:

| File | What it is |
|---|---|
| `jp2601-duranium-20261215-503cf37.userdata.img.zst` | The whole `userdata` partition, compressed: the ESP and the Marathon root. Decompressed, it is an Android sparse image for `fastboot flash userdata`. |
| `jp2601-duranium-20261215-503cf37.SHA256SUMS` | Checksums of the files above, and of the root on its own (`.ext4`, `.ext4.zst`), which the release does not carry. |
| `boot_b` image | **TODO: confirm.** Marathon's U-Boot as a boot image for `boot_b`. Not published yet. |

```sh
R=https://github.com/patrickjquinn/Marathon-Shell/releases/download/jolla-jp2601-26121502
N=jp2601-duranium-20261215-503cf37
curl -fLO "$R/$N.userdata.img.zst"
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

The install release has no signature of its own yet. The over-the-air feed
does: its `SHA256SUMS` is signed (`SHA256SUMS.gpg`) with the Marathon update
key, `packaging/ota/marathon-ota.asc` in this repository, fingerprint
`433D 273D C2C2 7285 A967 1D42 77C1 77A0 4B29 56BD`. The feed's root for this
version is the same file as the release's `.ext4.zst`, so you can check that
the root is the one Marathon signed:

```sh
curl -fLO https://raw.githubusercontent.com/patrickjquinn/Marathon-Shell/main/packaging/ota/marathon-ota.asc
F=https://github.com/patrickjquinn/marathon-updates/releases/download/test/jolla-jp2601_marathon_edge
mkdir feed && curl -fL -o feed/SHA256SUMS "$F/SHA256SUMS" -o feed/SHA256SUMS.gpg "$F/SHA256SUMS.gpg"
gpg --import marathon-ota.asc
gpg --verify feed/SHA256SUMS.gpg feed/SHA256SUMS
grep jolla-jp2601_marathon_edge_26121502.ext4.zst feed/SHA256SUMS
grep "$N.ext4.zst" "$N.SHA256SUMS"
```

`gpg` must say `Good signature from "Marathon OS updates"` with that
fingerprint, and the two `grep` lines must show the same checksum. This works
only while 26121502 is the developer feed's newest version, and it covers the
root only: the kernel and initramfs in the image's ESP are not covered.

> **TODO: confirm**: publish a signed `SHA256SUMS.gpg` with each install
> release, covering the `userdata` image and the `boot_b` image, and change
> this section to check that instead.

## 5. Install

With the phone in fastboot and unlocked:

```sh
fastboot flash userdata "$N.userdata.img"     # the decompressed sparse image
fastboot flash boot_b <boot_b image>          # TODO: confirm the file name
fastboot --set-active=b
fastboot reboot
```

Writing `userdata` takes several minutes. Do not unplug the phone until
`fastboot reboot` returns.

> **TODO: confirm** the `boot_b` image and how to write it. What the repo
> says about it:
>
> - It is an Android boot image, header version 4 with a 4 KiB header, whose
>   kernel is U-Boot in an LZ4 legacy frame (`u-boot-jp2601.lz4`, built by
>   `scripts/jolla/build-jp2601-uboot.sh`). On the phones that run Marathon
>   now it also carries a rescue FIT at 4 MiB.
> - U-Boot writes a proof-of-life block into `boot_b` at 63 MiB, but only
>   over zeroes or an earlier marker, and only if `boot_b` is exactly 64 MiB.
>   If it cannot, it does not start the OS ("FAILED - reset in 30 s"). So
>   the image must be written so that `boot_b` holds zeroes from the end of
>   U-Boot to 64 MiB.
> - `jp2601-uboot-update` on the phone updates U-Boot with each root update,
>   but only in a `boot_b` that already holds that marker.
>
> Also confirm: the order (`userdata` first, as on the Minimal Phone, so an
> interrupted install never boots Marathon's U-Boot on Sailfish's data, or
> `boot_b` first); whether `--set-active=b` is needed or LK already boots
> slot B; and whether `vbmeta` must be flashed with verification disabled.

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

> **TODO: confirm.** Marathon does not touch slot A, so Sailfish's own boot
> image is still in `boot_a`, but `userdata` is Marathon's now. Steps to
> confirm:
>
> - Whether `fastboot --set-active=a` with the saved `boot_b` written back
>   gives a working Sailfish OS, or whether Sailfish needs its `userdata`
>   restored (that is, a full reflash).
> - Where Jolla publishes the JP2601's Sailfish OS image and flashing tool,
>   and its instructions.
> - Whether to relock the bootloader (`fastboot flashing lock`, which erases
>   the phone again) only after Sailfish is back.

## Reinstalling, or when Marathon does not start

Put the phone in fastboot and run [step 5](#5-install) again with a newer
release. That erases `/home`.

When U-Boot finds no OS to start, it puts the phone in fastboot by itself
after 20 seconds. If U-Boot itself fails, it restarts the phone, and after
seven failed starts LK falls back to slot A.

## Building the image yourself

```sh
./scripts/build-jolla-jp2601-image.sh
```

It writes the root, the `userdata` image and a `.SHA256SUMS` to
`$JP2601_IMAGE_OUT` (default `$MARATHON_BUILD_DIR/jp2601`), and builds
U-Boot (`scripts/jolla/build-jp2601-uboot.sh`) into the root as
`/usr/lib/jp2601/u-boot-jp2601.lz4`. The kernel builds from source
(`packaging/packages/linux-mt6858`). CI builds the same image
(`.github/workflows/image.yml`, `device=jolla-jp2601`).
