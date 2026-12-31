# Installing Marathon on the Zinwa Passport (P26)

> **Status: end-to-end verified on the phone.** The installer
> (`scripts/flash/p26-install`) is derived from the proven Q25 one; the
> U-Boot BL33 (`scripts/p26/build-p26-uboot.sh`), the userdata carrier image
> (`scripts/build-zinwa-p26-image.sh`) and the full boot chain have all
> run on the device (MarathonOS boots, SSH, GNSS, NFC, sensors). The modem
> stack is in place and its NVRAM security check is open (#726), so the
> modem does not come up yet. The release feed (`zinwa-p26/` on the updates
> server) is the one piece not live yet — until it is, install with
> `--image FILE` from a locally built image.
> See `docs/install/ZINWA_Q25.md` for the full background — the P26 uses the
> same flow and the same Helio G99 (MT6789) download mode.

This replaces Android on the phone. **Everything in the phone's internal
storage is erased**: Android, its apps, photos and files. Copy off anything
you want to keep first.

The installer is one command on a Linux PC. It talks to the phone in
MediaTek's download mode over USB, so you do not unlock the bootloader or
change anything in Android first. It:

1. saves the phone's own bootloader and settings partitions to your PC, so
   you can go back to Android later;
2. writes Marathon's bootloader (U-Boot) to the phone;
3. writes Marathon itself;
4. restarts the phone into Marathon.

## What you need

- A PC running Linux (x86-64 or ARM64) with Python 3.9 or later, `git`,
  `zstd` and an internet connection. On Debian or Ubuntu:
  `sudo apt install python3-venv git zstd`. Windows and macOS are not
  supported.
- About 3 GB of free disk space: 1.9 GB for the download and 0.6 GB for the
  backup of the phone.
- A USB cable that carries data (not a charge-only cable).
- The phone charged to at least half.

## 1. Prepare the PC (once)

**Let your user talk to the phone.** Without this only root can:

```sh
echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="0e8d", MODE="0666", TAG+="uaccess"' |
    sudo tee /etc/udev/rules.d/51-marathon-p26.rules
sudo udevadm control --reload
```

**Stop ModemManager while you install** (it grabs the phone's USB port):

```sh
sudo systemctl stop ModemManager
```

The installer checks both and tells you if one is missing.

## 2. Install

```sh
./scripts/flash/p26-install
```

The first time, it offers to set up
[mtkclient](https://github.com/bkerler/mtkclient) in a folder of its own
(`~/.local/share/marathon/p26-install`). Answer `y`.

It then downloads the newest Marathon release for the P26 and checks it
against the release's checksums. It asks you to type `erase`, then tells you
what to do with the phone:

1. **Switch the phone off.** If it does not switch off, hold the power key
   for about 15 seconds.
2. **Hold both volume keys** and, while holding them, **plug in the USB
   cable**. Keep holding until the PC says `Connected`.

*(As on the Q25; not yet confirmed on P26 hardware — the P26 has a hard
keyboard, whose volume keys sit behind the AW95016 expander and may not be
readable by the boot ROM. If the key combo does not trigger download mode,
the fallback is a short-enter BROM: power off, then hold volume keys while
connecting, as above, or drive `mtkclient` directly. Verify on hardware
before relying on this guide.)*

Leave the phone plugged in. The PC shows each step with its progress: the
backup (to `~/marathon-p26-backups/`), U-Boot, then Marathon. At the end the
phone restarts by itself.

## Going back to Android

```sh
python3 p26-install restore-stock
```

It uses the backup the installer made of this phone, erases the start of
`userdata` and writes the phone's own Android bootloader back to `lk_a` and
`lk_b`.

## Options

| Option | |
|---|---|
| `--image FILE` | Install a local image instead of downloading one, with `u-boot-p26.bin` and the `.SHA256SUMS` beside it (what `scripts/build-zinwa-p26-image.sh` writes) |
| `--release TAG` | Install that release of the feed, e.g. `zinwa-p26/26123101` |
| `--backup-dir DIR` | Keep backups there (default `~/marathon-p26-backups`) |
| `--cache-dir DIR` | Download there (default `~/.cache/marathon/p26-install`) |
| `--dry-run` | Download and check the image, then stop before the phone |
| `--verbose` | Show mtkclient's own messages |
| `backup` | Only back the phone up, then restart it as it was |

## How it works

Same as the Q25 (see
[ZINWA_Q25.md](ZINWA_Q25.md#how-it-works)): the installer reads `lk_a` from
the phone, splices U-Boot into it as the first part (keeping MediaTek's
`bl2_ext`, `aee`, `lk_main_dtb` and certificates byte for byte), writes it to
`lk_a` and `lk_b`, then writes a GPT `userdata` image holding the ESP
(systemd-boot) and the Marathon root. `check_p26` verifies the phone is an
MT6789 with 4 MiB `lk_a`/`lk_b` and a `userdata` partition — all confirmed
against real P26 partition data (boot 64 MiB, `misc` 512 KiB, `lk` 4 MiB).

## Building the kernel yourself

The kernel aport is `packaging/packages/linux-zinwa-p26` (ellyq's
`mtk_g99-mainline` @ 978b8b67 + the Q25 series + the P26 panel/keyboard/board
patches). Build it natively with the amd64-container shortcut — no qemu:

```sh
ALPINE_IMAGE=alpine-amd64 CARCH=aarch64 JOBS=24 \
    scripts/qemu/lib/build-aport-apk.sh linux-zinwa-p26
```

That runs the full abuild pipeline (fetch, 143 patches, clang thin-LTO build,
package, sign) in an x86_64 container in about 10 minutes and drops
`linux-zinwa-p26-*.apk` into `mkosi.packages/`. The DTB it builds is
byte-identical to a plain host `make ARCH=arm64 LLVM=1` build with the same
config.
