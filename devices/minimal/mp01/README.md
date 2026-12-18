# Minimal Phone MP01 (board Z10)

MediaTek Helio G99 (MT6789), 4.3-inch e-paper, AW9523B physical keyboard.
Bring-up: Marathon boots and runs on the phone (`linux-minimal-mp01`), from
the stock LK through U-Boot in `boot_b`; see [FLASHING.md](FLASHING.md).

Sources: the factory device tree (base and Z10 overlay), the stock
`getprop`, `lsmod` and input dump, the partition table, and
[minimalcompany/mp01-device](https://github.com/minimalcompany/mp01-device)
`ProjectConfig.mk`.

## Hardware

**Works** means checked on the phone under Marathon. **Untested** means
the part is there and the stock system drives it, but nobody has checked
it under Marathon yet. **Not fitted** means the factory DT
declares it but stock loads no driver for it.

| Subsystem | Part | State | Notes |
|---|---|---|---|
| SoC, UFS, PMIC | MT6789, UFS at 11270000, MT6366 | works | Same addresses, PSCI states and UFS clocks as the Q25 |
| Display | Z10 e-paper on DSI0, Pango CPLD on i2c7 0x4b | works | `panel-minimal-z10-eink` and the DSI `data-lanes` order (lanes 2/3 crossed) are in `linux-minimal-mp01`. The driver cannot address the CPLD's firmware-update registers |
| Display orientation | panel mounted at 270° | works | `MTK_LCM_PHYSICAL_ROTATION = 270`, so scanout is 800x600 while the UI is 600x800. The DT's `rotation = <270>` makes the connector's panel orientation "Left Side Up"; fbcon follows it, and so does the shell's compositor (`panel_orientation = "kms"`), which turns the scene and the `wl_output` from its first frame. Plymouth draws first on the boot framebuffer (simpledrm), which has no DT panel: `video=Unknown-1:panel_orientation=left_side_up` gives it the same orientation |
| Frontlight, warm light | white LEDs on `disp_pwm` (backlight `backlight`, capped at the stock 25% duty), warm LEDs on PWM_1 (LED `amber:frontlight`) | both light (user-confirmed); white needed `mp01-0028` before its PWM reached GPIO84; both come up lit at boot | The shell's brightness slider drives the white string; the night light crossfades it into the warm one by its warmth (profile `frontlight_warm`) |
| Touch | FocalTech on i2c0 0x38 (IRQ GPIO9, reset GPIO152) | works | The controller reads 0–600 x 0–800 upright; the DT (`touchscreen-inverted-x`, `touchscreen-swapped-x-y`) reports it in the 800x600 scanout frame, so it turns with the display and needs no `touch_params`. The three keys printed under the panel (back, home, recents) are touch-overlay segments in the DT (`mp01-0037`, `mp01-0038`): KEY_BACK, KEY_HOMEPAGE, KEY_APPSELECT |
| Keyboard | AW9523B 6x6 matrix on i2c6 0x5b | works | Keymap goes in the DT (`linux,keymap` on `gpio-matrix-keypad` over `pinctrl-aw9523`). `60-mp01-keyboard.rules` marks it as the built-in keyboard. The Alt layer types the printed numbers and symbols |
| Keyboard light | AW9523B P0_0, P0_1, P1_0, P1_1 in LED mode | built (r8), untested | One LED, `6-005b::kbd_backlight`, on the four outputs stock lights together (`mp01-0041`..`0043` add LED mode to `pinctrl-aw9523`); 0-255 is the constant current, up to 37 mA. The shell lights it on a keypress |
| Trackpad | — | not fitted | Stock `ff_key` (arrows, enter) is the fingerprint sensor's navigation |
| Keys | PMIC power and volume up, keypad volume down | untested | Same keypad pins as the Q25 |
| Wi-Fi, Bluetooth, FM | CONNSYS, `wlan_drv_gen4m_6789`, `wmt_drv`, A-die MT6631 | Wi-Fi works; Bluetooth powers up, pairing untested; FM untested | Same drivers, units and firmware as the Q25 (`mp01-kernel-modules`, `mt6789-platform`, `q25-connsys-firmware`) |
| GNSS | CONNSYS GNSS, L1 and L5 LNAs | untested | `q25-gnss-firmware` only knows the Q25's `libmnl.so` (sha256 `c0eba0a2…`); the MP01's is another build (`784eb16e…`) whose MT6789 L1 image offset is not yet found |
| Modem | MD1 over ECCCI, LTE | blocked | `q25-md1-owner` hardcodes the Q25's memory map. The MD1 image is on the phone's own `md1img_a` |
| Audio | MT6366 codec and AFE, OCA72390 PA (i2c6 0x58) | binds; reported silent | Card `mp01-mt6366` from the Q25's machine driver (`mp01-audio.dtso`); the PA's Music/Off lists come from the phone's `ocs72xxx_cf.bin`. Stock also loads RT5512 and TFA98xx drivers, which bind nothing. The PA is the card's aux device; DAPM routes DL1 to it through LOL (see "Audio" below) |
| Headset | MT6358 ACCDET | untested | |
| Charger | MT6375 (i2c5 0x34), USB-C TCPC | blocked | No mainline driver |
| Secondary charger | ETA6937 (i2c5 0x6b) | not fitted | |
| Wireless charging | CPS4021 (i2c5 0x30) | untested | Stock loads `cps_wls_charger` |
| Fuel gauge | MT6366 coulomb counter | untested | Calibration in "Charging" below |
| NFC | NXP PN8x on i2c3 0x28 | untested | Shares GPIO12 with the panel enable and the gate IC |
| Cameras | S5K3P3SP main (i2c2, 4 lanes), BF2553L front (i2c4, 2 lanes) | not described | No mainline driver for either sensor; Minimal's `mp01-kernel` has both as MTK imgsensor drivers. Rails are GPIO-switched LDOs, not the Q25's WL2868C. The DT has a third sensor (`main_two`, i2c8) that `ProjectConfig.mk` doesn't list, so it is probably not fitted. Plan in "Cameras" below |
| Flash | LM3643 (i2c6 0x63), OCP81375 (i2c8 0x64) | untested | |
| Sensors | ICM-4N607 accelerometer/gyroscope (SPI2), AF6133E magnetometer (i2c1 0x0c), HX32062S light/proximity (i2c9 0x2b) | work (r17): all probe, compass self-test passes, light reads the firmware's lux | Stock runs them from the SCP; their pads are muxed to the AP instead (`mp01-0050`..`0055`). Light follows the vendor firmware: gain switching, dark floor and stock's `als_cali.json` gain. Proximity: no working emitter found, so it is not registered (see "Proximity" below) |
| Fingerprint | FocalTech FT9392, 40x196 strip, on SPI0's pads (GPIO30-33), IRQ GPIO8, reset GPIO10 | driver opens, calibrates and arms finger detection through fprintd (r21 with the overlay); real touches captured and matched offline; enrol and verify through fprintd untested | SPI0 is the TEE's, so the bus is bit-banged (`spi-gpio`) and libfprint's `focaltech_ft93xx` reads it over spidev (`mp01-0056`..`0058`). See "Fingerprint" below |
| SD card | mmc@11240000, card detect GPIO7 | untested | |

## The system

The MP01 carries what every Marathon device does (`marathon-base-config`):
Plymouth's splash and its hand-over to the shell, the default-deny
firewall and kernel hardening, logind's key policy. As a phone it adds
USB networking (`marathon-phone`), and it takes Android
(`marathon-android`) and `marathon-carrier`: the encrypted `/home` (the
PIN is asked on Plymouth's prompt, with the keyboard's Alt digits), root
growth and the over-the-air root install with its boot counting
(docs/PORTING.md). `tools/devices/devices.py layers` fails CI when a
device drifts from its class and capabilities.

What is the MP01's own:

- **Splash:** `marathon-epaper` (`plymouth.splash=` on the command line):
  still, black on white, no progress bar, since every change is a panel
  refresh. The shell does not carry it on as the other phones do.
- **U-Boot:** `boot-uboot-mp01.img` is installed by hand; updating it
  from the root as the Q25 and the Jolla do waits on the boot loop in #540.
- **NFC:** neard stays off until the NFC enable, which shares GPIO12 with
  the panel, is known not to blank it.

## Audio

Checked on the phone without playing anything (r7, mixer, DAPM debugfs,
the PA's registers):

- The PA is part of the card as its aux device: DAPM shows `LINEOUT L` ->
  `Speaker IN` -> `Speaker SPK PA` -> `Speaker OUT` -> `Speakers`, and the
  whole route back to DL1 is connected under the UCM's Speaker device
  (`LOL Mux` Playback, `HPL/HPR Mux` LoudSPK, `Speakers` on, `Lineout
  Volume` 18 = +8 dB). PipeWire's default sink is that device, at 1.0 and
  unmuted. The PA has no controls of its own, so `amixer` lists none.
- The PA answers at i2c6 0x58 with chip ID 0x11 (OCA72390; stock's
  `oca72xxx` calls it pid_76). Its registers hold neither the Music nor
  the Off list, so it has not powered up since boot: no stream has opened
  since WirePlumber's probe.
- Minimal's `mp01-kernel` (`mt6789-mt6366.c`, `oca72xxx/`, `Z10.dts`)
  matches ours. The speaker is LOL into the OCA72390, with no reset or
  enable line. "Music" is written on power-up and "Off" before power-down,
  register by register. The mainline MT6358 brings up the line-out only
  through the HP mux's LoudSPK mode, which the UCM selects.
- Still open: one stream to the Speaker device with the PA's registers
  read back (Music list = `0x01` 0x0d ... `0x0b` 0x26) settles whether
  sound leaves the phone.

## Cameras

Not described. Plan, on the Q25's SENINF/CAMSV/libcamera stack:

| | Main | Front |
|---|---|---|
| Sensor | Samsung S5K3P3SP; stock modes 2304x1728 (capture too) and 1280x720 | BYD BF2553L; stock mode 2592x1944 |
| Bus | i2c2 (EEPROM 0x51, AF 0x72) | i2c4 (EEPROM 0x51) |
| CSI | 4 lanes, 24 MHz MCLK on GPIO129 | 2 lanes, 24 MHz MCLK on GPIO126 |
| Reset, power-down | GPIO22, GPIO21 | GPIO16, GPIO15 |
| AVDD, DVDD, IOVDD, AFVDD | GPIO49, GPIO47, GPIO46, GPIO48 (and GPIO20) | GPIO42, GPIO45, GPIO46 |

1. DT: enable i2c2 and i2c4. Add `regulator-fixed` rails on those
   enable GPIOs, the CAMTG clocks for MCLK, and the SENINF ports and
   lanes. Confirm which CSI port each sensor uses from `mp01-kernel`'s
   `imgsensor_cfg_table.c` and seninf config before writing the
   endpoints.
2. Sensor drivers: neither sensor has a mainline, LKML or postmarketOS
   driver. Minimal's `mp01-kernel` has both as MediaTek imgsensor drivers
   (`s5k3p3spmipiraw_Sensor.c`, `bf2553lmipiraw_Sensor.c`). They give the
   register tables, modes, IDs and power sequences for two new V4L2 sensor
   drivers in the style of mainline `imx111`.
3. libcamera: a camera-sensor helper per sensor and the Q25's SoftISP
   path.

Effort: about a week per sensor for a driver that streams, plus 2-3 days
of DT and bring-up on the Q25 stack. The S5K3P3 (4 lanes, the longer
register tables) is the larger of the two.

## Fingerprint

The sensor is a FocalTech FT9392, a 40 x 196 strip in the side key, with
its finger-detect interrupt on GPIO8 (EINT8, rising), reset on GPIO10
(high runs) and power from VIO28. Stock runs capture and matching in the
tkcore TEE through FocalTech's trusted app; our boot chain never loads
tkcore's Linux driver, so none of that runs.

An open host driver exists for this family:
[libfprint-fte3600](https://github.com/SamSeven777/libfprint-fte3600)
(LGPL-2.1-or-later). It does capture, calibration and finger detection on
the host over spidev, and its profile table has the FT9392's 40 x 196
geometry. Its wire protocol (SFR 0x08/0x09, SRAM 0x04/0x05) is byte for
byte the one in Minimal's GPL `ff_chip.c`.

What the MP01 does (2026-12-18, unit on `7.0.0-mp01`):

- SPI0 (`spi@1100a000`, stock `tee-only`) is not usable from Linux. The
  controller probes and its pads mux, but a transfer never completes: its
  interrupt (GIC 223) never fires, with no devapc message and no panic.
- The pads are the AP's. A `spi-gpio` bus on GPIO30-33 reads the chip ID
  (SRAM 0x1a8b = 0x9392), and fte3600's FT93xx path brings the sensor up
  (40 x 196 + 4 rows, foundry 2) and reads raw frames.
- The array answers the DAC at about 364 counts a step; with no finger,
  DAC 118 puts the median at about 1950 of 4092, and the frame-to-frame
  noise is about 8 counts. The outermost columns (0 and 39) read 0.
- A frame takes about 400 ms over the bit-banged bus, whatever clock is
  asked for, with a core busy in the kernel throughout.

`mp01-0056`..`0058` add the `focaltech,ft9392` binding, its spidev entry
and the DT node; the reset and interrupt lines are named `FP_RST_N` and
`FP_INT` for userspace. Stock's navigation keys (`ff_key`) are out of
scope.

libfprint's `focaltech_ft93xx` (`libfprint` 0011) is fte3600's FT93xx
core behind the Jolla's spidev lookup. It calibrates finger detection on
first open (FDT DAC 122/123 on this unit; about 1.1 s, then 80 ms a
re-open), holds the image DAC at 118, and takes each touch against a
no-finger frame from just before it arms detection. The frame minus that
background, flattened and contrast-stretched, is a 196 x 36 ridge image
for goodixmilan's matcher, now sized by its images (0010).
`device-minimal-mp01-marathon` loads the bus and spidev, lets fprintd
open the GPIO lines, starts it at boot and keeps prints on the encrypted
home; the shell offers the fingerprint in setup and on the lock screen
once fprintd has a device.

First real touches (2026-12-18, nine of one thumb; four were taken
while the thumb was still on from the one before, against that one's
background):

- Finger detection fires on a touch. Skin lowers the array by 260-370
  counts, ridges vary it by about 57 (standard deviation, high-passed),
  against 13 between two no-finger frames; every touch had skin over 88%
  or more of the image.
- Each touch left out in turn and matched against the other eight: the
  six that overlap another touch score 38-51; three that overlap none
  score 9-13. With the two later frames of each touch (the thumb pressing
  or lifting), the 27 frames score 38-51 (12), 20-26 (5) and 9-13 (10).
  A real print holds 24 touches, not eight.
- Against 20 public fingers (FVC2002) laid over the phone's own
  no-finger frames, both ways, no impostor reached 22 in 6672 tries;
  between the public fingers alone the highest was 21.7. Leftover fixed
  pattern does not lift impostor scores at the real signal level.

So `MATCH_THRESHOLD` stays 26 and the contact level 100 counts. Nine
touches of one thumb are a sanity check, not a measured FRR. The
capture tool, bench and runbook are in
[fingerprint/](fingerprint/README.md).

## Shared and board-specific

| Piece | Where | Shared? |
|---|---|---|
| SoC facts, GPU stack, Vulkan driver | `socs/mt6789.toml` | MT6789 |
| CONNSYS (WMT) tool and units, Wi-Fi, Bluetooth, FM, Wi-Fi sleep hook, gen4m options, per-network MAC | `mt6789-platform` | MT6789 |
| Panfrost autosuspend delay, MT6366 codec modules-load | `mt6789-platform` | MT6789 |
| Panfrost Mesa (no client-buffer import into mediatek-drm) | `mesa` aport, pinned by `device-minimal-mp01-marathon` and `q25-gpu-render` | MT6789 |
| CCCI daemons, ModemManager plugin | `q25-modem`, `modemmanager-mtk-ccci` | SoC code, but not reusable until a board-neutral MD1 owner exists |
| Device profile (e-paper, density, DPI) | `devices/minimal/mp01/device.toml` | MP01 |
| deviceinfo, initramfs modules, kernel package | `device-minimal-mp01` | MP01 |
| Display symlink, eglfs config, session, keyboard rule, UCM | `device-minimal-mp01-marathon` | MP01 |
| Kernel, DT, panel, CPLD, keyboard keymap, battery | `linux-minimal-mp01` (separate) | MP01 |
| CONNSYS firmware | `q25-connsys-firmware` | MT6789 with an MT6631 A-die |

The Q25 keeps its old unit names (`q25-connsys.service` and the rest) as
aliases of the `mt6789-*` units.

## Charging

The charge limits go in the board DT's `monitored-battery`, not in a
udev rule. Until the cell is characterised, use these conservative
values from the factory DT:

- `constant-charge-voltage-max-microvolt = <4340000>`: the base DT's JEITA
  CV for 10–45 °C, just under its 4.35 V `battery_cv`. The Z10 overlay
  raises `battery_cv` to 4.465 V, so don't start there.
- `constant-charge-current-max-microamp = <1500000>`: below the MT6375
  node's 2.0 A `ichg` and the overlay's 2.5 A AC current.
- `charge-term-current-microamp = <150000>`: the MT6375's `ieoc`.
- Input limit: 500 mA on a standard USB port (`usb_charger_current`).
- Temperature: stock charges only from 0 °C to 55 °C (resuming at 6 °C
  and 50 °C), with CV 4.24 V from 0 to 10 °C and above 45 °C.

None of the Q25's battery values apply.

## Bring-up checklist

1. [ ] Unlock: the inventoried phone reports `vbmeta.device_state = locked`.
   Find an unlock that keeps `md1img`, `nvdata`, `nvram` and `proinfo`.
   Back up every partition first.
2. [ ] Boot chain: the stock LK loads a U-Boot from `boot_b` while slot
   `_a` still boots stock (FLASHING.md; U-Boot itself has run). Prove it
   starts systemd-boot and a Marathon kernel from userdata.
3. [ ] Kernel: `linux-minimal-mp01` (release 7.0.0-mp01) boots to a USB
   shell. Its modules carry that vermagic, never the Q25's.
4. [ ] `scripts/build-minimal-mp01-image.sh` builds, and a composer turns
   its output into the userdata image `scripts/flash/flash-minimal-mp01.sh`
   writes.
5. [ ] Display: DSI link with the lane swap fixed in the host or PHY,
   `mediatek-drm` scanout, `/dev/dri/mp01-display`, read-only CPLD
   control (no firmware writes). Then refresh modes and clear.
6. [ ] Orientation: a portrait shell on the landscape scanout.
7. [ ] Keyboard keymap in the DT, touch and frontlight. Keyboard
   symbols in an XKB layout.
8. [ ] Wi-Fi, Bluetooth and FM through `mt6789-platform` with the Q25's
   CONNSYS firmware.
9. [ ] Charger and gauge with the limits above. Doze, wake and suspend.
10. [ ] Audio: card `mp01-mt6366` plays through the speaker; mic and headset.
11. [ ] Modem: an MD1 owner for the MP01's memory map. Then reuse the CCCI
    stack.
12. [ ] Move `status` on in `device.toml`.

## Open questions

- **Base rotation.** Settled: the compositor follows the connector's DRM
  panel orientation (DT `rotation = <270>`), behind the profile's
  `panel_orientation = "kms"`, and touch reports in the scanout frame.
  Untested on the phone: if the UI comes up upside down, the DT's rotation
  is 90 and the touch inversion moves to y; nothing in the shell changes.
- **E-paper refresh policy.** `DISPLAY_TECHNOLOGY=epaper` only reduces
  motion. A refresh-mode key needs a consumer first: an e-paper service
  or compositor hook, which doesn't exist yet.
- **CONNSYS firmware.** Settled: the Q25's. The MP01's `connsys_*`
  partitions are empty and its firmware is in `vendor`, as on the Q25.
  Stock reports the A-die as `vendor.connsys.adie.chipid = 0x6631` and the
  firmware `t-neptune-main-soc2_2-2118-MOET_SOC2_2_E1_MT6631_ASIC_MINIROM`,
  the Q25's branch and chip; its `WMT_SOC.cfg`, `fm_cust.cfg` and FM
  patches are byte-identical to the Q25's, and only its RAM code is a
  later build (20250320 against 20231117). `q25-connsys-firmware` is the
  set already proven with these donor drivers. The MP01 now loads its own
  files from `vendor_a` at boot where they match the overlay's
  `stock-firmware.list` (the 20250320 RAM code), with
  `q25-connsys-firmware` as the fallback; the 20250320 RAM code has not
  yet been run through a boot with these drivers.
- **Keyboard symbols.** Stock's driver emits Sun keycodes (`KEY_STOP` to
  `KEY_CUT`, F9–F12) for a symbol layer. The printed legends are needed
  for an XKB layout.

## Proximity

The HX32062S's proximity engine converts (about 123500 counts), but no IR
emitter has been seen to light, so the driver registers only the light
channel and the shell never trusts a dead sensor in calls. The evidence:

- Stock Android's sensor service reported `hx32062s_ps` at a constant 5.0
  (far) in the bug report taken on the phone.
- The stock device tree has no `alsps` node and no LED supply; the camera
  LDOs on RT5133 have no consumers and GPIO157 is already high.
- A sweep of every bit in 0x50, 0x52, 0x55, 0x58, 0x5a, 0x1c, 0x1f and
  0xe0 moved the count only by fixed offsets or stopped conversions; nothing
  responded to a covering finger or a table.
- Stock's own enable order (`hx32062s_ps_enable`: ALS1 off, 0x57 bit 0,
  restart through 0x1a bit 2, ALS1 on, 0x1c = 0x40), replayed on r17: the
  count stayed at 123480-123850 before and after (0x57 bit 0 was already
  set by the init sequence).
