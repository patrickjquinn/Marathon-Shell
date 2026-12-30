# BlackBerry KEY2 (athena)

Bring-up, from source only: **none of this has run on a phone.** The
research behind it is in [docs/research/KEY2_PORT.md](../../../docs/research/KEY2_PORT.md).

## What the image is

`scripts/build-blackberry-athena-image.sh`, or image.yml with
`device=blackberry-athena` (add `dev_ssh_key` for a developer image: there
is no other way in while the shell does not start). Two forms of one disk:

- `*.sdcard.img.zst`: raw, for a whole microSD card of 16 GB or more. Android
  stays on the phone.
- `*.userdata.img.zst`: Android sparse, for `userdata`. It erases Android's data.

Both hold an ESP (systemd-boot, kernel, initramfs, DTB) and the carrier with
the root as a file. The first start grows the carrier into the rest of the
card or partition. sdm660-mainline's U-Boot starts either.

The loader entry names the BOE panel's DTB. For a Synaptics phone, change the
entry's `devicetree` line to `/dtbs/qcom/sdm660-bbry-athena-syna.dtb` and copy
that file from the root's `/boot/dtbs` (or change `boot.carrier.dtb` in
[device.toml](device.toml) and build again).

## State

| Part | State |
|---|---|
| Screen, touch, keys, eMMC, microSD, USB, Wi-Fi, Bluetooth | sdm660-mainline's, as it is; Nura ships it for the KEY2 |
| Back, home, recents; vibration; flip cover; keyboard touch surface; crash logs | written here, compiles, untried |
| Earpiece, jack | sdm660-mainline's routes from a KEY2 LE; microphones untried |
| Speaker | pins only; the TFA98xx has no driver |
| Mobile data, calls, GPS, camera, NFC, CPU frequency scaling, fingerprint | not there |

Check these first, in this order:

1. The GPU. [sdm660-mainline issue 96](https://github.com/sdm660-mainline/linux/issues/96)
   hangs the kernel. The session sets `FD_MESA_DEBUG=noblit`;
   `touch /etc/athena/software-rendering` and a session restart draw with
   llvmpipe instead, as the control. A hang panics and restarts, and its log is in
   `/sys/fs/pstore`.
2. Charging. Mainline charges at a fixed 1.95 A with no battery temperature
   limits: never leave it charging unattended.
3. `modemst1` and `modemst2`. `rmtfs` runs with `-r` and writes nothing to
   them; keep it so.

## Firmware

Nothing of BlackBerry's or Qualcomm's is in this repository or the image but
the Wi-Fi board data. `msm-firmware-loader` mounts `modem`, `bluetooth`,
`dsp`, `persist` and `vendor` read-only at each start and links their files where
the kernel looks, so those partitions must stay as they are.
