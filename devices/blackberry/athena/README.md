# BlackBerry KEY2 (athena)

Bring-up: **none of this has run on a phone.** It is written from source and
from what one phone running LineageOS reported. The research behind it is in [docs/research/KEY2_PORT.md](../../../docs/research/KEY2_PORT.md).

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
| Back, home, recents; vibration; magnetic cover sensor; keyboard touch surface; crash logs | written here, compiles, untried |
| Earpiece, jack | sdm660-mainline's routes from a KEY2 LE; microphones untried |
| Speaker | pins only; the TFA98xx has no driver |
| Mobile data, calls, GPS, camera, NFC, CPU frequency scaling, fingerprint | not there |

Check these first, in this order:

1. The GPU. [sdm660-mainline issue 96](https://github.com/sdm660-mainline/linux/issues/96)
   hangs the kernel, so the session draws with llvmpipe, as Nura's port does.
   `touch /etc/athena/gpu-rendering` and a session restart try the GPU, with
   `FD_MESA_DEBUG=noblit`. A hang panics and restarts, and its log is in
   `/sys/fs/pstore`.
2. Charging, watched, until these hold on a phone. The kernel's patches stop it
   outside 2 to 54 °C or without a temperature, and lower it below 10 and above
   43 °C ([how](../../../docs/research/KEY2_PORT.md#charging)). In
   `/sys/class/power_supply`:
   - `qcom-battery/temp` agrees with the room, in tenths of a degree, and
     `temp_min`, `temp_alert_min`, `temp_alert_max` and `temp_max` read 20, 100,
     430 and 540. The kernel log says `battery temperature: charging allowed`.
   - `pm660-charger/health` is `Cool` below 10 °C, and `qcom-battery/current_now`
     then stays under 1 A.
   - `smb1351-charger/status` is never `Charging`.
3. `modemst1` and `modemst2`. `rmtfs` runs with `-r` and writes nothing to
   them; keep it so.

## Firmware

Nothing of BlackBerry's or Qualcomm's is in this repository or the image but
the Wi-Fi board data. `msm-firmware-loader` mounts `modem`, `bluetooth`,
`dsp`, `persist` and `vendor` read-only at each start and links their files where
the kernel looks, so those partitions must stay as they are.
