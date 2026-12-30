# BlackBerry KEY2: what the port rests on

30 December 2026, from source, public pages and a phone read over USB. Marathon
has not run on one yet. The developer handover this started from is right except where noted.

## U-Boot

- **Source:** sdm660-mainline/u-boot, `release/v2026.10-sdm660`
  (`608a22756737`), `qcom_defconfig qcom-sdm660-phone.config
  qcom-downstream.config`, with
  `arch/arm/dts/qcom/sdm660-bbry-athena-boe.dts`. `.ci/bootimg-all.sh` packs
  `u-boot-nodtb.bin.gz` and that DTB as an Android boot image, header v0,
  page 4096, base 0.
- **Where it goes:** Nura's wiki puts it in `recovery`, not `boot`. Android's
  kernel stays in `boot`, so the phone still starts Android. The handover did
  not say this.
- **Why Nura uses `cache`:** what goes there is not a kernel image but the
  boot filesystem, the FAT ESP with systemd-boot and the kernel. `cache` is
  1 GiB and spare, and U-Boot scans every partition. The root goes in
  `userdata`. Any partition, or a microSD card, does as well. Marathon needs
  neither: its ESP is inside the carrier disk.
- **Order:** `boot_targets=mmc1 mmc2`, eMMC then microSD, with EFI's boot
  manager. `userdata` is also mapped as a disk of its own (blkmap), with the
  eMMC's 512-byte sectors, so the carrier disk is made with those rather than
  the 4096 of the MediaTek phones' UFS. An ESP already on the eMMC, such as
  Nura's in `cache`, wins over the card; the menu (Volume up) has "Boot from
  SD card".
- **Synaptics panel:** no U-Boot DTS. The two boards share the framebuffer
  address, so the BOE build may work there; nobody has said so.

Releases, `https://github.com/sdm660-mainline/u-boot/releases/download/<tag>/boot-uboot-sdm660-bbry-athena-boe.img`,
none downloaded here:

| Tag | Size | SHA-256 |
|---|---|---|
| `v2026.10-sdm660` | 634880 | `bcee776ed6931cbe6e9fbe49ae92fd709f9c7e46987d7f1bac807c0c7e2309a6` |
| `v2026.07-sdm660` | 630784 | `85a73e487b3b5cd112c8b6840667a12e90e05432ff76f06edd54cc1922c39a51` |
| `v2026.04-sdm660` | 618496 | `b6bf80099c9b8726e8195653a2b3cdc31859ee746f2817dbbf44ed26f1a6e5c9` |
| `v2026.01-sdm660` | 589824 | `34202467d52f379999e1fd75c7ba8e1ff89b4e48367375eaaa3d57ed29e87420` |

## Firmware names

The kernel asks for `qcom/sdm660/athena/a512_zap.mbn` and the phone has
`a512_zap.mdt` with `.bNN` parts. `msm-firmware-loader` 1.10 links every
`.mdt` as `.mbn`, links the directory at each prefix the device tree names,
and points `firmware_class.path` at it; the kernel's MDT loader replaces the
last three letters with `bNN` itself. Nothing to write: `marathon-stock-firmware`
need not learn plain partitions. Only the ath10k board data comes from a
package, `firmware-blackberry-key2-generic`.

## The GPU hang (issue 96)

Open since June 2025, last comment 4 October 2026. An Adreno fault or ring
timeout is followed by hard lockups and RCU stalls, on Adreno 508, 509 and
512, with KWin and sway. It also came with no GPU load, when idle and under heavy
disk use. No fix. Tried by others:

- removing the DRM nodes so nothing opens the GPU: "seems to help somewhat";
- `FD_MESA_DEBUG=noblit` (Mesa issue 8442), which Nura sets for every
  SDM660 device: against corruption and faults, not known to end the hangs;
- spamming `/dev/kmsg`: no help on 6.17.

A command stream of a hanging Adreno 512 was posted in October; no tool
decodes it yet.

## Where the handover differs from the source

- **`rmi_i2c.c`** already follows the panel's power and tracks its own in this
  tree, so the Q25's patches were rewritten rather than applied.
- **GPIO 53** resets the Synaptics touchscreen and the panel. Once RMI4 takes
  `reset-gpios`, the second driver to ask gets `-EBUSY`, so the
  touchscreen's property is removed and the panel owns the line.
- **BOE navigation keys:** the vendor driver has x = 180, 360, 540 at y = 1660,
  as the handover says. sdm660-mainline's draft (pull request 222) has 200,
  500 and 800; if ours do nothing, read the contacts with `evtest`.
- **A sound card exists** as pull request 179: earpiece and headphones play
  on a KEY2 LE with GPIO 77 high, which answers the handover's question about
  that pin's resting position, at least there. That phone's speaker amplifier
  is an AW87319, not the TFA98xx the KEY2's vendor tree names.
- **Pull request 222** also has the navigation keys' light (SGM31323).
- **Pull request 218** (keyboard light) and **291** (IPA, 54 files) do not
  apply or were not tried; left for after the first boot.
- **`KEY_DOLLAR` and `KEY_DICTATE`** became `KEY_GRAVE` and `KEY_0`: the XKB
  evdev keycodes stop at 255 for X11 and Android.

## Partitions

From a public capture of a BBF100-6: 77 partitions, 512-byte sectors; `boot`
64 MiB, `recovery` 64 MiB, `cache` 1 GiB, `modem` 110 MiB, `dsp` 16 MiB,
`vendor` 800 MiB, `system` 3.6 GiB, `userdata` 51 GiB. `xbl`, `abl`, `tz`, `hyp`,
`rpm`, `pmic`, `devcfg`, `cmnlib` and `keymaster` have A and B copies; `boot`,
`recovery`, `system` and `vendor` do not.

## Sources

- [sdm660-mainline/linux](https://github.com/sdm660-mainline/linux), [u-boot](https://github.com/sdm660-mainline/u-boot), [alsa-ucm-conf pull request 5](https://github.com/sdm660-mainline/alsa-ucm-conf/pull/5)
- [Nura's wiki page](https://wiki.nura.eco/wiki/BlackBerry_KEY2_Generic_(blackberry-key2-generic)), read through search results only: it refuses automated readers. Its packages: `device-blackberry-key2-generic`, `soc-qcom-sdm660`, `msm-firmware-loader` in [pmaports](https://gitlab.nura.eco/postmarketOS/pmaports)
- [LineageOS 4.19 kernel](https://github.com/tim-ecoder/android_kernel_blackberry_sdm660-4p19), `lineage23.2-athena`
- [KEY2 research notes](https://github.com/stanw47/Blackberry-Key2-Research)

## The bootloader

Read on one BBF100 dual SIM with the BOE panel, running a community LineageOS
22.2, on 30 December 2026.

**Proven on that phone**

- A community `boot` image runs, so something there accepts unsigned images.
- `fastboot getvar`: `bootmode:FACTORY_MODE`, `unlocked:no`, `secure:yes`,
  `hlos_unsigned.tkn:disabled`, `hlos_signature.tkn:NONE`, `bootchain-slots:ba`.
  `devinfo` has the unlocked and unlock-critical bytes set, `vbmeta` is zero,
  and `oem device-info` fails.
- **`fastboot boot` does not exist**: the image downloads, then `unknown
  command`. Nothing can be tried without writing it.
- `boot` and `recovery` are one partition each. `bootchain-slots` is about the
  firmware (`xbl`, `abl`, `tz` and the rest); there is no spare boot slot.
- `adb reboot bootloader` and `fastboot reboot` go there and back unaided.

**Likely, not proven**

- Factory mode, which the community's unlock leaves behind, is what lets
  unsigned `boot` and `recovery` images run; the unlocked flag is not.
- `fastboot flash` takes `recovery` in that state. Not tried.

**Where Marathon goes**

- U-Boot in `recovery`, as Nura does. `boot` is untouched, so the phone still
  starts Android. The recovery that was there must be saved first: it is the
  way back.
- Marathon's disk in `userdata`, which erases Android's data, or on a microSD
  card, which does not.
- Never write `boot`, `bootsig`, `recoverysig`, `xbl`, `abl`, `tz`, `rpm`,
  `hyp`, `pmic`, `devcfg`, `cmnlib` or `keymaster`.
- The first start needs somebody at the phone: a U-Boot that finds nothing to
  boot can only be left with its keys. Check too that `misc` does not keep
  sending the phone back to `recovery`.

Save `persist`, `modem`, `modemst1`, `modemst2`, `fsg` and `fsc` before writing
anything: they hold the IMEI and radio calibration, and cannot be downloaded
again. Keep them out of git.

## Hardware the drivers do and do not cover

Checked against the live device tree (`qcom,`-downstream) and the
sdm660-mainline source at the pinned commit.

- **Speaker amp — not yet.** TFA smart amp at i2c 6-0x34 on tertiary MI2S
  (reset GPIO 48), downstream `nxp,tfa98xx`; the chip is **TFA9891**. This
  tree's `sound/soc/codecs/tfa989x.c` binds only nxp,tfa9890 / tfa9895 /
  tfa9897 — **not tfa9891**. The speaker stays silent until tfa9891 is added
  to tfa989x (register-close to tfa9895) and wired into the card. The sound
  card patch here (0010) deliberately covers only the PMIC codec — earpiece,
  the three mics, headset — not the TFA speaker.
- **Headphone DAC — not wired.** AK4376 at i2c 0x10. This tree's
  `ak4375.c` binds only `asahi-kasei,ak4375`, not the node's `akm,ak4376`.
  Left for bring-up; the headset path through the PMIC codec may still work.
- **Haptics — covered.** PM660 QPNP LRA (`qcom,pmi8998-haptics`, driver
  `qcom-pmi8998-haptics.c`), which `sdm660-bbry-common.dtsi` enables as an
  ERM. Patch 0007 sets the downstream LRA type, period (4255 µs) and sine
  shape.
- **Chargers — see [Charging](#charging).**
- **Hall — GPIO 75**, magnetic cover/holster, reported as SW_LID; polarity
  unverified (downstream reports both edges). Patch 0006.
- **Nav keys — GPIO-free overlay.** gen-vkeys reports back (158), home
  (172), recents (580) below the panel (disp-maxy 1620, panel-maxy 1700, so
  ~y1660); patch 0009 maps them as a touch overlay with the same codes.
- No BlackBerry/Qualcomm blobs,
  identifiers or raw captures are in git — firmware is pulled at image build
  by msm-firmware-loader, never vendored.

## Charging

Unpatched, sdm660-mainline charges at 1.95 A to 4.35 V and leaves the
temperature limits as it finds them. Patches 0012 to 0015 set them.

**What the vendor does.** The device tree of the phone holds only the four
limits, 2, 10, 45 and 54 °C with 2 °C of hysteresis, and the maximum, 3 A and
4.4025 V for its BYD battery of 3500 mAh. The steps are in the driver of
[BlackBerry's kernel release](https://github.com/BlackberryOpenSource/android_kernel_blackberry_sdm660/blob/ACW142/drivers/power/supply/qcom/step-chg-jeita.c),
under `CONFIG_TCT_SDM660_ATHENA`:

| Battery | Current | Float voltage |
|---|---|---|
| up to 10 °C | 2.25 A | 4.4025 V |
| 10 to 43 °C | 3 A, 2.25 A above 4.1 V | 4.4025 V |
| above 43 °C | 2.25 A | 4.1 V |

It steps at 43 °C, not at the fuel gauge's 45. The current is for the PM660 and
the SMB1351 together. Below 2 and above 54 °C it relies on the hardware.
The LineageOS 4.19 source reads the steps from the battery's device tree node,
which on the phone has none, so by its source it steps neither. (The 150 to
350 mA in the phone's log at 9 to 13 °C were a full battery tapering, 94 to
100 % at 4.4 V, not a limit.)

**What Marathon does**

| Battery | Current | Float voltage | Held by |
|---|---|---|---|
| 2 °C and below, 54 °C and above | none | | hardware, and the driver |
| 2 to 10 °C | 0.975 A | 4.35 V | hardware |
| 10 to 43 °C | 1.95 A | 4.35 V | hardware |
| 43 to 54 °C | 0.975 A | 4.1 V | current: hardware; voltage: driver |
| no temperature, no thermistor, or no fuel gauge driver | none | | driver |

- The fuel gauge compares and the charger obeys without the CPU, so what the
  hardware holds should also hold asleep or hung. The hardware can lower the
  voltage too, but no source gives the scale of that register
  (`JEITA_FVCOMP_CFG`), so the driver does it, on an interrupt that can wake
  the phone and every 30 seconds while plugged in.
- The limits come from the battery's node (`operating-range-celsius`,
  `alert-celsius`). The charger starts only after it has read the same four
  back from the fuel gauge.
- The driver cannot tell a fuel gauge that repeats an old temperature.
- Before the driver loads, the PM660 is as the bootloader left it.
- Halving the current is our choice; the vendor takes a quarter off.

The **SMB1351** at I2C 2-0x1d charges the same battery and knows none of these
limits. The mainline driver only turns it off, again each time USB power
returns and resets it, so the device tree lists it. Left out, it would run on
its factory settings, and nothing says those are off.

**Not proven:** all of this on a phone. The registers are those of the vendor's
driver for the same PMIC. The thermistor coefficients are the live device tree's.
