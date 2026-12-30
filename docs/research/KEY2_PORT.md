# BlackBerry KEY2: what the port rests on

30 December 2026, from source and public pages; no phone was used. The
developer handover this started from is right except where noted.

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

## The bootloader, and flashing signed images (added after an ADB read)

A KEY2 read over ADB on 30 December 2026 was a BBF100 dual-SIM
(`bbf100dsglobal`) on LineageOS 22.2, `ro.boot.flash.locked=1`,
`ro.boot.verifiedbootstate=green`, `ro.oem_unlock_supported=true`. That it
already runs LineageOS means its bootloader accepts unsigned images; but the
stock `flash.locked` / `unlocked` flags are left unflipped and are not the
reason why (see "What the live phone settled" below — it is FACTORY mode).

The KEY2's ABL is a UEFI application. BlackBerry hardened fastboot: the
normal `flashing unlock` path answers "Flashing unlock is not allowed", and
`getvarp`, `oem securewipe`, `oem debugtokens` sit behind an RTAS
challenge-response (BTAS). The community opens it with **CVE-2021-1931**, an
ABL fastboot-parser overflow (Christopher Wade, QPSS 2022); the tool is
**kibo** (Linux) or krab-ubica's Windows tool. It overwrites ABL in RAM with
the stock ACQ160 ABL plus nine patched instructions that defuse the wipe
library, set the factory-mode expiry counter to `0xffff`, and flip boot mode
to **1 (FACTORY)**, which it writes to RPMB so it survives reboots. The
bootloader then shows `MODE: FACTORY` and takes `fastboot flash`.

- **Signatures:** `boot` and `recovery` are signed separately, in `bootsig`
  (p25) and `recoverysig` (p58). The sig files are BlackBerry's "BBRYBlob",
  a plaintext header and a 64-byte signature, consistent with ECDSA P-256;
  the factory script flashes the sig first, then the image. **A U-Boot image
  with no matching `bootsig` fails verification.** This is why Nura puts
  U-Boot in `recovery`/`cache` rather than `boot`: a FACTORY-mode phone
  boots an unsigned image from those (or reaches it through U-Boot's own
  USB mass storage), leaving `boot` and its signature alone, so Android
  still starts. Marathon follows this: the installer never touches `boot`,
  `bootsig`, `xbl`, `abl`, `tz`, `rpm`, `hyp`, `pmic`, `devcfg` or
  `keymaster`.
- **Wipe:** `oem securewipe` erases userdata; the CVE unlock itself can
  trigger a factory wipe if the wipe library is not defused. Either way, the
  first unlock loses the phone's data. Back up `persist`, `modem`,
  `modemst1`, `modemst2`, `fsg`, `fsc` first: they hold the IMEI and the
  radio calibration and cannot be downloaded again. Keep them out of git.
- **Anti-rollback:** the KEY2 is A/B with anti-rollback; flashing an ACQ160
  autoloader older than the installed build can trip it. Marathon writes no
  BlackBerry images, so this only matters to someone restoring stock.
- **This port needs no unlock tool of its own.** On an already-unlocked
  phone (LineageOS or stock-with-FACTORY), `fastboot flash cache <u-boot>`
  and writing the Marathon disk to `userdata` or a microSD card is enough.
  The exact command sequence is BlackBerry's and the community's, not
  Marathon's, so it is not scripted here.
- **JEITA:** mainline's PM660 charger sets a fixed 1.95 A and no battery
  temperature trips; downstream acts at 2, 10, 45 and 54 °C
  (`fg-jeita-thresholds`). A phone read here was charging at 9 °C. Battery
  temperature limits are **required** before this charges unattended; until
  the driver has them, charge it watched.

Panel: the phone read here is BOE (`fts_input_device_B`,
`ABS_MT_POSITION_X` max 1080, Y max 1620), so
`sdm660-bbry-athena-boe.dtb` is the default. Its downstream kernel carries a
separate `nav_key` input device for back/home/recents rather than reporting
them through the touchscreen; mainline has no such driver, so Marathon reads
them from the touch overlay below the screen (`y = 1660`). If they do not
register, the overlay's coordinates are the first thing to check with
`evtest`.

## What the live phone settled (read over ADB and fastboot, 30 Dec)

A unit was read directly. `fastboot getvar` on it:
`bootmode:FACTORY_MODE`, `hlos_unsigned.tkn:disabled`, `hlos_signature.tkn:NONE`,
`unlocked:no`, `secure:yes`, `bb_bc_version:ACQ160`, `authboot_api_ver:2.0`,
`kernel:uefi`, `gpt_version:0x0003`, `bootchain-slots:ba`, `device:bbf100`,
`product:bbf100global`. `oem device-info` fails with "Initialization
failure". `devinfo` carries the CAF unlocked + unlock_critical bytes, yet
`unlocked:no`; `bootsig`/`recoverysig` hold only a 163-byte ec_agent/APBI
record and `vbmeta` is all zero; and a community LineageOS boot image runs.

**This resolves the lock-state question.** It is **FACTORY_MODE**, not the
unlock flag, that accepts an unsigned boot/recovery image here.
`hlos_unsigned.tkn:disabled` means the ABL's HLOS-signature token is off, so
abl does not check boot/recovery against `bootsig`/`recoverysig` in this
mode — which is exactly the state the CVE-2021-1931 kibo/krab unlock leaves
the phone in (it writes bootmode=FACTORY to RPMB). The `unlocked:no` /
`secure:yes` pair is the stock flag left unflipped; it does not gate HLOS
loading in FACTORY mode. So:

- `fastboot boot <image>` works and **writes nothing** — the safe way to
  try a Marathon boot image.
- `fastboot flash <part> <image>` works for HLOS partitions in this mode.
  The phone is A/B (`bootchain-slots:ba`): write the **inactive** boot slot,
  or `cache` as Nura does, so the running slot and `recovery` stay as a way
  back. Never write `boot`(active), `bootsig`, `recovery`, `recoverysig`,
  `xbl`, `abl`, `tz`, `rpm`, `hyp`, `pmic`, `devcfg`, `keymaster`.
- Boot image geometry (confirmed): header **v0**, page **4096**, base **0**;
  stock kernel 24.7 MB, ramdisk 1.8 MB. `mkbootimg --header_version 0
  --pagesize 4096 --base 0`.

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
  `qcom-pmi8998-haptics.c`). pm660.dtsi ships it **disabled**; patch 0007
  enables it and sets the downstream LRA period (4255 µs) and sine shape.
- **Charger — single path only.** Main charging is the PMI660 SMB in the
  PMIC. A separate **SMB1351** external *parallel* charger sits at i2c
  2-0x1d (the handover misses it); this tree does track a `qcom_smb1351`
  driver, but the parallel charger is left **disabled** for first bring-up —
  prove single-path charging before adding it.
- **JEITA — required before unattended charging.** Downstream sets
  `qcom,sw-jeita-enable` and `qcom,fg-jeita-thresholds = 2, 10, 45, 54 °C`
  (2 °C hysteresis). A unit read here was 9–10 °C, "Cool", charging ~168 mA.
  Until the mainline charger path enforces these limits, charge the phone
  **watched**, not overnight unattended.
- **Hall — GPIO 75**, magnetic cover/holster, reported as SW_LID; polarity
  unverified (downstream reports both edges). Patch 0006.
- **Nav keys — GPIO-free overlay.** gen-vkeys reports back (158), home
  (172), recents (580) below the panel (disp-maxy 1620, panel-maxy 1700, so
  ~y1660); patch 0009 maps them as a touch overlay with the same codes.
- **Untouched:** SMB1351 (above), and no BlackBerry/Qualcomm blobs,
  identifiers or raw captures are in git — firmware is pulled at image build
  by msm-firmware-loader, never vendored.
