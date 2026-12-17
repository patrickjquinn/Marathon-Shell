# Installing Marathon on the Jolla Phone (2026)

> **Developer reference.** Nobody has installed Marathon on a stock phone
> with this guide yet, and there is no tested way back to Sailfish OS. If
> your phone runs stock Sailfish OS and you need it working, stop before
> step 3 (unlocking) until a tested recovery route is published. If a step
> doesn't match what your phone shows, stop and ask on Discord or in a
> GitHub issue before going further.

This replaces Sailfish OS on the Jolla Phone (2026) (model JP2601).
**It erases everything on the phone.** Copy off your photos and files first.

You need:

- a Linux PC with `fastboot`, `zstd` and `curl`
  (Debian/Ubuntu: `sudo apt install fastboot zstd curl`);
- about 6 GB of free disk space;
- a USB-C cable that carries data;
- the phone charged to at least half.

## 1. Allow unlocking in Sailfish OS

On the phone: **Settings › Developer tools**. Turn on developer mode, then
turn on the switch that allows bootloader unlocking (Sailfish OS 5.2 or
later).

## 2. Put the phone in fastboot

1. Switch the phone off.
2. Switch it on, and when the Jolla logo appears, hold **Volume Up**.
3. In the menu, move to **Fastboot Mode** with Volume Up and choose it with
   Volume Down.
4. Connect it to the PC and check it's the right phone:

```sh
fastboot getvar product
```

It must say `product: k6858v1_64`. If it says anything else, stop.

## 3. Unlock the bootloader

```sh
fastboot flashing unlock
```

Confirm on the phone's screen. Then check:

```sh
fastboot getvar unlocked
```

It must say `unlocked: yes`.

## 4. Download Marathon

Run this on the PC. It downloads release 26121503 and checks the files:

```sh
R=https://github.com/patrickjquinn/Marathon-Shell/releases/download/jolla-jp2601-26121503
N=jp2601-duranium-20261215-89becc1
curl -fLO "$R/$N.userdata.img.zst"
curl -fLO "$R/boot-uboot-jp2601.img"
curl -fLO "$R/$N.SHA256SUMS"
zstd -d "$N.userdata.img.zst"
sha256sum -c --ignore-missing "$N.SHA256SUMS"
```

Every line must end in `OK`. If one says `FAILED`, download that file again.

## 5. Install

With the phone still in fastboot:

```sh
fastboot flash userdata "$N.userdata.img"
fastboot flash boot_b boot-uboot-jp2601.img
fastboot --set-active=b
fastboot reboot
```

Writing `userdata` takes several minutes. Don't unplug the phone until
`fastboot reboot` has finished. `userdata` is shared with Sailfish OS and
is written first, so once it has started, Sailfish OS may no longer start,
even if `--set-active=b` never ran. If anything is interrupted, put the
phone back in fastboot (step 2) and run step 5 again.

## 6. First start

The first start takes a few minutes longer than usual. Then setup begins.
The PIN you choose there also encrypts your files, so **don't forget it**:
there's no way to recover a forgotten PIN except reinstalling.

## Updates

Updates arrive over the air. For now they are on the developer channel:
turn on **Settings › Software updates › Developer updates**.

## If something goes wrong

- **Marathon doesn't start:** after 20 seconds the phone goes back to
  fastboot by itself. Run step 5 again, with a newer release if there is
  one.
- **Going back to Sailfish OS:** Jolla hasn't published flashable Sailfish
  images yet. Until it does, there is no tested way back.

Report problems at <https://github.com/patrickjquinn/Marathon-Shell/issues>
with what you did and the version from **Settings › About device**.

## What works

The shell and apps on the GPU, touch, calls, mobile data, Wi-Fi, speakers
and earpiece, cameras, fingerprint unlock, Android apps, microSD, battery
and charging, hardware video decode (not VP9), and over-the-air updates
with automatic rollback. Not yet confirmed: Bluetooth, GPS, NFC and The
Other Half covers.

## How it works

The install writes only two partitions. `boot_b` gets Marathon's
bootloader (U-Boot), which Jolla's own bootloader starts from slot B.
`userdata` gets Marathon itself. Nothing else is changed, and slot A keeps
Sailfish's boot image. To build the image yourself, run
`./scripts/build-jolla-jp2601-image.sh`; see
`devices/jolla/jp2601/BRINGUP.md` for the details.
