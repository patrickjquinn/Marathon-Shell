# Jolla Phone (2026) mainline bring-up

The plan and the reasons behind it are in
`reports/Jolla Phone 2026 mainline port.md`. This file tracks the kernel
tree and the Marathon image. On 2026-11-25 the stock LK booted the
chain-loaded U-Boot from `boot_b` (slot B) and the kernel below from a
rescue FIT there: 8 CPUs, 12 GB, UFS, simpledrm 1032x2272 with fbcon, and
the USB NCM gadget. The first Marathon image (below) has not run yet.

## Kernel tree

- `/mnt/deckard-build/jolla/linux`, branch `jp2601/initial`, on torvalds
  `4dce97c6c` (v7.4-rc4). Jolla's MT6858 pinctrl and power domains are
  already in that base.
- Build: `make O=<build> defconfig mt6858.config`, then `make Image dtbs`.
- The series is SoC work first, with one board patch on top. It belongs in
  the per-SoC kernel package (`linux-mt6858`), not in this directory.
- Test kernels: `scripts/jolla-test-kernel/stage.sh` turns the package's
  apks into a bundle, and `kt-install.sh` on the phone adds it as a
  counted (+1) entry beside the daily one. Each module tree's
  `.build-id-stamp` must equal the kernel's `uname -v`, or
  `jp2601-modules-match` keeps the old tree at boot and new modules (r29's
  spidev ID, for one) never load. The image holds `# SMP ...` as well as
  `#1 SMP ...`, so take the line with a build number.

| Commit | What |
|---|---|
| `dt-bindings: vendor-prefixes`, `arm: mediatek` | `jolla` prefix, `jolla,jp2601` |
| `dt-bindings: mfd: syscon`, `mediatek,mt8195-scpsys` | the six bus protection blocks and SCPSYS |
| `dt-bindings: serial`, `watchdog`, `usb: mtu3`, `phy: xsphy` | MT6858 compatibles with existing fallbacks |
| `arm64: dts: mediatek: Add MT6858 SoC` | CPUs, PSCI, GICv3, PMUs, timer, UARTs, pinctrl, watchdog, power controller |
| `mt6858: Add UFS and USB on a stand-in clock` | UFS host and PHY, MTU3 and XS-PHY |
| `Add Jolla Phone (JP2601)` | console, LK framebuffer, LK carve-outs, ramoops, UFS, USB device |
| `arm64: configs: Add an MT6858 first-boot fragment` | `mt6858.config` |

## What the device tree takes from the phone

Read from the live DTB (`~/q25-build/jolla2026-probe/jp2601.dtb`):
register addresses and interrupts, the CPU MPIDRs and which four are the
little cores, the 13 MHz timer, the GIC redistributor size, the pinctrl and
EINT banks, `mt8183-ufshci`/`mt8183-ufsphy`, the MTU3 and XS-PHY layout, the
26 MHz PHY reference clock, the UFS VCC rail, every fixed reserved region
(the vendor drivers' CMA pools are left out), and the framebuffer base and
size.

Inferred, not measured:

- The cores are Cortex-A55 and Cortex-A78: the stock DT names its PMU nodes
  that way, but no MIDR was read.
- The framebuffer is 1056 pixels a line, ARGB8888, and the first of three
  buffers. LK's 0x1b80000-byte reservation is three 1056x2272x4 frames
  rounded to 64 KiB, and other MediaTek phones pad the same way.
- The ramoops record and ftrace sizes are the stock kernel's defaults; the
  stock command line sets only the address, size, console and pmsg sizes.
- The panel is AMOLED: LK's panel name gives a Visionox VTDR6126 driver IC.

## Placeholders

Each goes away with the driver named:

- `clk_lk_gate`: one fixed clock for the UFS host, UFS PHY and MTU3 gates.
  It works only because LK leaves them running. Replace it with clk-mt6858.
- `reg_vemc`: the UFS VCC is MT6363 VEMC, described as an always-on fixed
  regulator. Replace it with the MT6363 regulators once SPMI is up.
- `/memory` has size 0 for the bootloader to fill.
- The reserved regions are copies of what LK placed on Sailfish OS 5.2.0.22.
  LK allocates most of them at boot, so the chain-loaded U-Boot has to pass
  on LK's own list.
- The UFS nodes use bare `mediatek,mt8183-*` compatibles, as the stock tree
  does; upstream will want MT6858 ones.

`make dtbs_check W=1` and `dt_binding_check` are clean for these files,
checkpatch is clean, and `make Image dtbs` builds without warnings (GCC 16.2,
native aarch64).

## Not there yet

- **Clocks.** There is no `clk-mt6858`. It is the main gap: every power
  domain beyond the three listed, cpufreq, I2C/SPI, display, GPU and audio
  wait on it. Ask Jolla (the pinctrl and pmdomain author) before writing
  one: duplicating an unposted Jolla driver is the biggest waste risk.
  The vendor `clk-mt6858.c` in OPPO's 6.12 tree is the register reference.
- CPU idle states and cpufreq-hw. The idle states in the stock DT are
  known, but the deeper ones need SPM firmware state; leave them out of the
  first boot.
- SPMI, MT6363 and MT6369 regulators, MT6720 charger and gauge.
- Display pipeline and the VTDR6126 panel, GPU (GPUEB), touch, radios.

## The Marathon image

`scripts/build-jolla-jp2601-image.sh` builds it, as the Q25's wrapper does:
mkosi bakes the root alone (`[boot.carrier]` in `device.toml`), and
`scripts/carrier/carrier-userdata-image.sh` makes the whole `userdata`
partition from it, a nested GPT with 4 KiB sectors:

- p1, the ESP: systemd-boot, `linux.efi`, the root's initramfs, the DTB and
  one loader entry (`jp2601.rootfs_file=`, the command line from
  `device-jolla-jp2601`);
- p2, the carrier: the root as
  `/var/lib/marathon/images/jolla-jp2601_marathon_edge_<version>.ext4`.

U-Boot (`jp2601-chainload.env`) finds `userdata`, maps it with blkmap and
runs `bootefi bootmgr` when `/EFI/BOOT/BOOTAA64.EFI` is on its first
partition; without that it boots the rescue FIT in `boot_b`. systemd-boot
loads the DTB and U-Boot's EFI DT fixup adds LK's reserved memory, the boot
reason and the framebuffer to it (`ft_system_setup`), as for the FIT. The
initramfs grows the carrier into the rest of `userdata` on first boot.

Packages: `linux-mt6858` (the SoC kernel), `device-jolla-jp2601`
(deviceinfo, command line), `marathon-carrier` (the carrier runtime, shared
with any carrier phone) and `device-jolla-jp2601-marathon` (session,
profile, splash, USB networking, Deckard's settings).

### What the first image carries, against the Q25

| Q25 feature | JP2601 | Notes |
|---|---|---|
| Marathon shell, base config, apps | yes | on the Mali-G610: Panthor (power through the GPUEB), eglfs on simpledrm's KMS device, which Mesa's kmsro pairs with Panthor; Qt Quick software on simpledrm's fbdev when Panthor has no render node |
| Encrypted `/home` (LUKS2 file on the carrier) | yes | `marathon-carrier-home-crypt`, the Q25's script made generic; opens with no prompt until a PIN is set |
| Startup PIN entry | yes, needs touch | no keyboard, so Plymouth's prompt (keyboard only) gives way to unl0kr's on-screen keyboard; it can take the PIN only once touch works. A developer image also takes it over USB: `echo PIN \| ssh root@172.16.42.1 marathon-carrier-home-unlock` |
| Plymouth splash, initramfs to shell | yes | `plymouth.use-simpledrm` (simpledrm is the real card here), one daemon, handover once the shell has `/dev/fb0` or the simpledrm card open |
| Boot reason, charger boot | yes | U-Boot passes `marathon,boot-reason`/`boot-mode` from LK and LK's own name as `marathon,boot-reason-name`; `marathon-charger` and `marathon-pstore-keep` read them. No charger driver, so nothing to show yet |
| Over-the-air root updates, boot counting, bless, rollback | yes | `marathon-carrier-root-install`/`-root-arm`, `packaging/ota/carrier` transfer; the feed `jolla-jp2601_marathon_edge` has no releases yet |
| Root growth, direct I/O, read-only ESP | yes | `marathon-carrier` |
| Deckard (Android) | yes, unverified | `deckard` and `deckard-images`, Rust binder (mainline's), legacy iptables; Android renders without the GPU |
| Vulkan | yes, unverified in the image | PanVK (`mesa-vulkan-panfrost`); an offscreen render test passes on the phone from the bring-up initramfs |
| Slot kept (LK's A/B tries) | yes | `marathon-carrier-slot-success` (marathon-carrier) marks slot B successful in misc once `marathon-carrier-boot-check` has seen the shell on the panel; without it LK falls back to slot A after seven boots |
| U-Boot update from the root | yes, unverified | `devices/jolla/jp2601/u-boot` built by `scripts/jolla/build-jp2601-uboot.sh` into the root; `jp2601-uboot-update` rewrites `boot_b`'s boot image (kernel only; the rescue FIT and alive marker stay) once a boot is blessed, keeping the old head in `/var/lib/marathon/boot_b-head.prev` |
| Q25 hardware services (modem, Wi-Fi, BT, GNSS, audio, camera, NFC, haptics, charger, zram after boot) | no | no drivers on this SoC yet; zram comes from `marathon-base-config` |
| Firewall, hardening sysctl, logind policy | yes, unverified | `marathon-base-config`, every device's base (docs/PORTING.md) |

This table is the first image. Later releases (26121101, 26121502) added
the modem (calls, mobile data, SIM swap), Wi-Fi, speakers and earpiece, the
cameras with the hardware ISP and encoder, fingerprint unlock and hardware
H.264/HEVC decode; Bluetooth, GNSS and NFC are not confirmed. The current
list is in [docs/install/JOLLA_JP2601.md](../../../docs/install/JOLLA_JP2601.md#what-works).

The screen blanks after the usual idle timeout into Doze (CRTC off, DPMS
Off); the power key and touch wake it.

### Touch

The live DTB has the panel's touch controller as `hynitron_spi@0`,
`compatible = "hyn,66xx"` (a Hynitron CST66xx), on SPI3 at `0x11013800`
(`mediatek,mt6858-spi`, GIC SPI 400) chip select 0, 6 MHz. Its interrupt is
EINT 6, falling edge; `vdd-gpio` is GPIO 130, `power-gpio` GPIO 131,
`reset-gpio` GPIO 137 and `irq-gpio` GPIO 6, all on the MT6858 pinctrl.
`display-coords` is 0 0 1030 2271, unswapped and unmirrored, ten contacts.
Stock Sailfish loads it as `hynitron_spi` and names the input device
`hyn_ts`. The kernel needs:

1. `clk-mt6858`: the SPI3 block takes `parent-clk`, `sel-clk` and `spi-clk`
   from `cksys` (topckgen) and `pericfg_ao`.
2. `spi-mt65xx` with an MT6858 compatible (its `pad-select`, `tickdly` and
   reset bit as in the stock node) and the SPI3 node in `mt6858.dtsi`.
3. A Hynitron CST66xx SPI input driver: mainline has only `hynitron_cstxxx`
   (CST3xx over I2C). The protocol comes from the stock `hynitron_spi`
   module's source (Jolla's or the vendor's GPL release).
4. The two GPIO rails as fixed regulators, the reset GPIO and EINT 6 in the
   board DTS.

### Fingerprint

The sensor is reachable from Linux: stock Sailfish captures and matches in
normal-world userspace, not in a TEE.

- **DT:** `goodix_fp@0` (`mediatek,goodix_fp`, mode 0, 8 MHz) on SPI1 at
  `0x11011800`. CLK, CS, MOSI and MISO are GPIO 62–65, function 2. The
  `yft_finger` node has reset on GPIO 136 and the interrupt on EINT 10,
  rising edge. Power is the MT6369 `vfp` LDO at 3.3 V. No secure or devapc
  property marks SPI1.
- **Driver:** stock `gf_spi.ko` is board glue plus a raw-transfer ioctl,
  `_IOWR('g', 0x10, 32 bytes)`, which runs `spi_sync` for userspace. Its
  probe reads the chip ID at address 0 over SPI from Linux.
- **Userspace:** `libgf_ta.so` (10.7 MB) is an ordinary bionic library
  that needs only liblog, libc, libm and libdl, with no TEE client.
  - It holds the image capture (`gf_milan_get_image`), OTP calibration and
    the matcher.
  - Its code issues the raw-transfer ioctl.
  - Templates are plain files under `/data/vendor_de/0/fpdata/`.
- **The part** is a Goodix GF3956 (Milan family, "Dubai-A"), chip ID
  0x02010502 at register 0x0000. The vendor library classes it as chip
  type 46.
- **libfprint:** it has no Goodix SPI driver. Its only SPI driver is
  `elanspi`, and `goodixmoc` is USB match-on-chip.

What the sensor needs on the wire (found by running the vendor HAL
unmodified on our Linux under a bring-up loader and logging its SPI
traffic; the loader and its logs stay off the repo):

- **SPI mode 3.** The stock node says mode 0, but every read returns
  zeros except in mode 3.
- **Register access:** a write is `F0 addrH addrL countH countL` then
  big-endian 16-bit words; a read is `F0 addrH addrL`, then `F1` with the
  data clocked out after one byte. Single-byte commands (`C0` idle, `C1`,
  `A1`, `C2` image, `C8`, `CA`) set the operating mode.
- **A write or command only latches on clocks after its last bit:** send
  one extra byte. Without it every write is silently dropped.
- **OTP** is read a byte at a time: `0x0100` = bank (`0xc300`, `0xc304`),
  `0x0104` = index, `0x0102` = `0x0505`, `0x0106` = 1, data in the low
  byte of `0x0108`.
- **Frames** come from the FIFO at `0xaaaa`: 180 x 102 12-bit pixels,
  four in every six bytes, then a CRC-32/MPEG-2 (big-endian halves, low
  half first). A frame is one 27.5 KB transfer, so spidev needs
  `bufsiz=65536`. The vendor library can XOR frames with a 32-bit LFSR
  stream (taps 31, 30, 10, 0); this sensor's frames come through plain.
- **Configuration:** before each mode change the stack writes registers
  0x0022-0x012a as one 133-word block. Word 0 selects the mode: 0x2010
  finger-detect base scan (`C1`, `A1`, then 12 zone levels at 0x00a2),
  0x2000 navigation frame (`CA`, 3172 bytes), 0x0001 image frame (`C2`,
  then the interrupt, then the FIFO), 0x2001 armed finger detect (`C1`,
  then the interrupt). The high bytes of words 49-58 are per-device
  offsets that the stack calibrates at runtime; they are not in the OTP.
- **Finger-detect level reads are unreliable.** Over 5 x 150 base
  scans, 0x00a2 read zeros or configuration-block words (`2010 0014`,
  `1900 050c`, `0000 1984`) in 3-43% of reads, in runs of 1-8. It is not
  a warm-up: bad runs come at any time after reset. Reading during the
  scan (`A1`, 30 ms, read, then `C0`) does better than `C0` before the
  read after an idle gap; once that gave 30 bad reads in a row. No
  interrupt ends the base scan: none came within 300 ms. goodixmilan
  reads during the scan and retries until all ten zones are in range.
  The cause is still open. Our wire format is the stock stack's: commands
  and the 3-byte `F0` address phase at 1 MHz, then `F1` and 0xff fill at
  4.8 MHz, with CS released between transfers. The bring-up harness
  padded the stock stack's commands and writes, but not the address phase.
  The stock stack's `C1 A1 C0` and read got valid levels every time; the
  same sequence sent back to back got none (0/30), so the stock stack's
  pauses between transfers seem to matter. The bad reads are words from
  the start of the last write (0x0022), as if the address phase were lost
  and the read used the previous pointer. `milan-tool` with
  `MILAN_ADDR_PAD=1` sends a byte after the address phase. On r29 that
  hypothesis failed: chip-ID reads were clean 240/240, while scanning and
  idle, with or without the pad. Only the level register reads bad.
- **Fixed by copying the stock pauses.** The RE harness, with monotonic
  timestamps on every transfer and `usleep`, shows the stock base scan:
  `C0`, 1 ms, configuration write, `C1`, 1 ms, `A1`, 3 ms scan, `C0`, 1 ms,
  then the `F0 00 a2` address and the read. It read 12/12 valid levels.
  goodixmilan now does the same. Under fprintd on r29, 15 claims in a row
  calibrated on their first level read (before: 4-31 valid of 60), and 15
  enrol waits with no finger saw no false detect. With no finger, the
  zones read 0x111-0x197, which gives thresholds (level / 2) of 0x88-0xcb.

What a finger looks like (2026-11-30, 21 touches of one thumb in two
sessions; the captures stay off the repo):

- **The sensor sits in the power key.** The press that wakes the phone
  leaves the thumb on it while fprintd opens and calibrates, so the
  levels and background can hold a finger. goodixmilan takes them again
  once the levels rise well above them.
- **A finger lowers every zone's level by 25-39%** and the frame by about
  900. Contact flickers while a thumb rests on the key: single frames
  and level reads 100 ms apart can show no finger at all.
- **Fixed pattern:** an empty frame's pixels spread with SD 580 against
  4.4 of temporal noise, and about 90 pixels saturate at 0xfff. Gain
  varies about 10% between columns and between groups of rows, which
  printed the same pattern on every ridge image until it was divided
  out.
- **The image-mode band bytes don't matter:** stock writes
  `b3 c4 ba b2 aa c1 bb b1 a8 b6` (its built-in configuration), goodixmilan
  the detect thresholds; empty frames are identical either way.
- **Matching:** a thumb shows a patch of near-parallel ridges with few
  minutiae. The first matcher (FAST corners, binary descriptors) scored
  the phone's own 12 enrolment touches 0-7 against each other, below its
  threshold of 14, and 31 of 32 session touches against that enrolment
  likewise: it never matched. With band-limited phase-only correlation,
  one session enrolled and the other verifying, the thumb scores 15-37
  (median 32). 340 trials with 20 public FVC2002 fingers pushed through
  this sensor's gain and background score at most 20; 85 with synthetic
  parallel-ridge crops, the hardest case, reach 30. At the threshold of
  28: FRR 3/32, FAR 0/340 real and 2/85 synthetic. Real impostor touches
  on this sensor are still needed to pin the FAR down.

The path, all mainline:

1. **DT and chip ID** (linux-mt6858 r29): `goodix,gf3956` on
   `&spi1`, bound by spidev's table, VFP always on, reset and IRQ named
   `FP_RST_N` and `FP_INT` in `gpio-line-names`.
2. **The protocol:** init, OTP, config modes and frame read are known
   (above). Still open: the band calibration, and the finger-detect
   threshold, which needs a session with a finger on the sensor.
3. **A libfprint image driver over spidev**, with reset and the interrupt
   from the GPIO character device; libfprint finds the spidev by its
   devicetree compatible (a libfprint patch). Measure FRR/FAR before
   Settings offers enrolment.

**State on the phone (2026-11-29):** on r29, fprintd finds "Goodix GF3956
Fingerprint Sensor" (13 enrol stages). Claim opens and calibrates it in
about 1 s, 3 out of 3 times. It has not seen a finger yet.

- **Kernel:** a finger session needs r29 (`marathon-r29.conf`, booted
  once by the one-shot method). r26, the default, has no `goodix,gf3956`
  node and no `FP_RST_N`/`FP_INT` line names, so libfprint cannot find
  the sensor there; only the bring-up overlay and `milan-tool` with
  `MILAN_FP_RST_N=136 MILAN_FP_INT=10` work on r26.
- **Installed:** our libfprint (1.94.9 + 0001-0003) is in
  `/usr/lib/libfprint-2.so.2.0.0`. The stock Alpine library is backed up
  at `/root/drv/fp/libfprint-2.so.2.0.0.stock`. `spidev.conf`
  (bufsiz=65536) is in `/usr/lib/modprobe.d/`.
- **Running it:** `/root/drv/fp/fp-r29.sh` runs fprintd in the foreground
  with debug output (log in `/root/drv/fp/fprintd.log`), then
  `fprintd-list root` and `fprintd-verify root`.

Do not touch the TEEs (`microtrust,utos`, `trustonic,mobicore`): nothing
on this path needs them.

### Video codec

MT6858 is the MT8189's die for multimedia, but its codecs are run
differently:

- **Hardware:** the decoder core (single, no LAT, no UFO; larb4 has ten
  ports) and encoder sit in VDE0 and VEN0 under MM_INFRA, with the
  vdecsys (0x1602f000) and vencsys (0x17000000) clock controllers. The AP
  can read and write the codec blocks: no devapc fault.
- **Android runs them from the VCP** (a RISC-V at 0x1ea00000 in MM_PROC):
  the stock DT gives the codecs no registers or interrupts, and LK loads
  the signed VCP image (`vcp_a`: `tinysys-vcp-RV55_A` and its `_dram`
  part) every boot.
- **The SCP route does not work.** The SCP (0x1c400000) boots under
  TF-A's control: `MTK_SIP_TINYSYS_SCP_CONTROL` (SMC 0xc2000528) op 2
  holds and op 3 releases it, and the AP's own reset and attribute
  registers are masked. TF-A does not check the image, but the MT8189 SCP
  firmware in linux-firmware traps on the MT6858's core (an unimplemented
  custom CSR, 0x9e6) and has no MT6858 build.
- **So the codecs go through the VCP** with the stock firmware, released
  by `MTK_SIP_TINYSYS_VCP_CONTROL` (SMC 0xc200052c, ops 2/3 for the core,
  5/6 for MMUP) after the kernel hands it its DRAM regions through the
  core GPRs, as MediaTek's VCP remoteproc posting for the MT8196 does.
- **LK leaves the VCP loaded and held.** After boot MM_PROC is on (SPM
  0x1c001000 + 0xe78 reads c200224d), core 0 is in reset with PC and GPRs
  zero, and its SRAM holds the `RV55_A` image. LK fills header words 1-7
  with a region table whose entries, less 0xb8000000, fall in the no-map
  `vcp@bec00000` reserve: the `_dram` part sits at 0xbee00000. So the
  kernel attaches to the core rather than loading firmware.
- **The VCP's mailboxes** (0x1ecfb000 + n * 0x1000, doorbells at +0x100
  and +0x10c) follow the MT8196 layout. In each mailbox the send slots
  come first, then the receive slots, in the order of the stock DT's
  tables, each rounded up to two words; the doorbell bit is the slot's
  word offset / 2. READY (IPI 5) lands in mailbox 1 at 0x80, bit 16.
- **The VCP reaches DRAM through the MM IOMMU** (fake larb 21, port 2).
  MT6858 uses one page table for every MM IOMMU region, so any MM IOMMU
  master can map memory for it. The vendor kernel gives the VCP its
  `vcp-mem-tbl` blocks (0x30d000 in all) as one IOVA range, packed with
  address bits 32-35 in the low nibble.
- **First release (r29, 2026-11-29):** with the block mapped (IOVA
  0x1ff400000) and GPR1-3 set, SMC op 3 returned 0 and cleared core 0's
  reset bits. PC read 0x3b6 at once, then 0 from 10 ms on: no READY, no
  doorbell, nothing written to the block, no IOMMU fault.
- **Lead hypothesis: MM_PROC's VLP bus protection is still on.** The
  vendor kernel powers the VCP's domain through runtime PM before the
  release, which also drops that domain's protection (VLP_AXI_PROT_EN bit
  8, then bits 9-10, at 0x1c00c210-0x21c). Our kernel never powers
  MM_PROC_DORMANT; LK leaves it on, but maybe with the bus still
  protected. The core would then run its boot code from SRAM and stall on
  its first bus access. MMUP (op 6) is not it: the stock DT gives the VCP
  one core, and the vendor only releases MMUP when there are two.
- **Ruled out (r26, read-only, 2026-11-29):** VLP_AXI_PROT_EN and its
  status read 0, so the bus is not protected. MMUP's clock is running:
  CLK_CFG_1 = 0x00060d06 (sel 6 = `mainpll_d3`, pdn bit 23 clear), FENC
  bit 25 set, and mainpll is on (apmixed FENC 0xc8f; mmpll, bit 4, is
  off, but MMUP does not use it).
- **Lead: the VCP's devapc.** The stock `vcp.ko` enable path
  (`vcp_enable_pm_clk`) enables the `mmup-sel`, `mmup-clk` and `mmup-26m`
  clocks, resumes the power domain, then calls SMC 0xc200052e with
  a1 = 1 (`vcp_enable_dapc` makes the same call) and only then runs
  `reset_vcp`: GPRs at +0x44/+0x48, `vcp_set_clk`, then SMC 0xc200052c
  op 3. Our attach skipped 0xc200052e. `vcpattach dapc=1` makes that call
  before the GPR writes.
- **Ruled out (r29, 2026-11-29):** with `dapc=1` the devapc SMC returned
  0, then the release behaved as before: PC 0x3be at once, 0 from 10 ms,
  no READY, nothing written to the block, no fault.
- **Post-stall dump (ready, not yet run):** `vcpattach` now reads, after
  the stall, what the stock `vcp_dump_last_regs` reads:
  - core0 (0x1ec30000): RSTN at +0/+4, the clock and resource requests
    at +0x20-0x2c, status, PC, LR and SP at +0x70/0x80/0x84/0x88, and
    +0xd0-0xd8 (PC2 and the PC latch). Hart 1's copies are at +0x160-0x178.
  - cfgreg (0x1ec24000): SYS_CTRL, SLP_PROT_EN and the DDREN/APSRC
    controls.
  - pwr_ctl (0x1ec37000): SLP_EN and PWR_STATUS.
  - intc (0x1ec32000): status, enable and wake enable.
  - The SRAM region table, loader and image headers.
  It also reads the RV55 trace buffer (`vcp_do_tbufdump_RV55`): +0x8c
  holds each hart's write index (bits 0-4, 8-12). For each of 32 entries,
  write `sel * 0x10010 (+ 0x80080 for hart 1) | (+0x10 & 0xfff0ff0f)` to
  +0x10, with sel = (index >> 2) & 7, then read the pair at +0xe0/+0xe4
  + ((index * 8) & 0x18).
- **`vcp_set_clk`:** before the release, the stock driver switches
  `mmup-sel` to 26 MHz and back to `mmup-clk`, up to ten times, until
  the frequency meter reads over 30 MHz. `vcpattach set_clk=1` does one
  round trip through the clock framework (`CLK_TOP_TCK_26M_MX9_CK`, then
  `CLK_TOP_MAINPLL_D3`, which LK selected). The stock DT's clock IDs
  (0x3e, 0x74) don't line up with the mainline header, so the stock
  `mmup-clk` parent is not confirmed.
- **The core does run (r29, 2026-11-29, `dapc=1 set_clk=1`).** The mux
  re-latch worked (728 MHz), and both SMCs returned 0. PC read 0x3b2 and
  then 0 as before, but the RV55 trace buffer holds 32 branches per hart
  from all over the image. A second read 100 ms later
  (`drv-bringup/vcptbuf`) found the index frozen at 0, so the core has
  stopped. The trace could still be left over from an earlier attach,
  since warm reboots may keep it; next time, record the index before the
  release.
  - The SRAM is the `tinysys-vcp-RV55_A` part of `vcp_a`, laid out flat:
    VCP address = partition offset - 0x200. Branch targets in the trace
    match that layout, and no other offset fits. The ISA has custom
    opcodes (0x0b/0x2b, and 0x67 with funct3 != 0) and MPU CSRs
    0x9c0/0x9e0-0x9ff; llvm-objdump with `+m,+a,+f,+c` decodes the rest.
  - Hart 1 stopped in `MPU_setting` (0x139b2): a loop over 11 regions
    from a table at SRAM 0x28a4c (16-byte entries) that writes CSR pairs
    0x9eN/0x9fN. Its last branch is the return from the 11th region, just
    before `csrw 0x9c0` turns the MPU on. Hart 0 stopped at 0x5c86, right
    after entering a critical section, inside the logger. So the most
    likely end is a fault when the MPU comes on: the vector at 0 would
    explain PC 0.
  - The firmware reads its DRAM block from 0x1eca5040 (address, with
    address bits 32-35 in the low nibble) and 0x1eca5044 (size), and
    logs "ERROR dram_addr:(%llx/%x) dram_size:%x" if the block wraps
    (0x13e84). That is the `vcp_cfgreg_sec` block, not the core0 GPRs
    (0x1ec30044/48) that vcpattach writes. The boot code (0x2aa) also
    turns SRAM word 0, which LK patches, into remap values at
    0x1eca506c/0x7c.
- **What TF-A does on the release** (bl31 in `tee_a`, loaded at
  0x48800000; `MTK_SIP_KERNEL_VCP_CONTROL` handler at 0x488397d4). Op 3
  with a2 = 1, which the stock `reset_vcp(0)` sends:
  1. It copies the image from its DRAM copy into SRAM again.
  2. It maps that DRAM copy at a fixed IOVA from its own table (VCP entry:
     0x1_06c0_0000, up to 0xe00000) and writes the region table in the SRAM
     header, with the physical base at SRAM +0x48.
  3. It sets 0x1eca5080 = 0xdd and 0x1eca5088 = 1, and copies core0 GPR
     +0x44/+0x48 into 0x1eca5040/44.
  4. It sets 0x1eca5004 = 1, then writes core0 RSTN = 1.

  So the GPR path is the right one: the stock `vcp.ko` never writes
  `vcp_cfgreg_sec` beyond mapping its first word, and 0x1eca5040 needs no
  AP read.
- **Root cause of the MPU stop: the shared block's IOVA.** The firmware
  turns the 36-bit address in 0x1eca5040 into its own 32-bit view through
  a table in SRAM (0x21be8, 16-byte entries of 128 MB windows):
  - 0x0_1000_0000-0x0_1fff_ffff maps 1:1.
  - 0x1_1000_0000-0x1_6fff_ffff maps to 0x2000_0000-0x7fff_ffff.

  Anything else logs "err ap_addr" and returns 0. `vcpattach`'s block was
  at 0x1_ff40_0000 (top-down from the 4-8G region), so MPU regions 8-10
  were built from 0 (0x13e84). `MPU_setting` then enables them, which is
  where hart 1 stopped. `vcpattach` now maps the block a second time at
  0x1_1000_0000 with `iommu_map` and writes only +0x44/+0x48, as the stock
  driver does. A real driver should reserve that IOVA (a reserved-memory
  node with `iommu-addresses`).
- **READY (r29, 2026-11-29).** `vcpattach dapc=1 set_clk=1` with the block at
  0x1_1000_0000: 10 ms after the release, mailbox 3 raised two IPIs.
  - IPI 25, `IPI_IN_LOGGER_CTRL_0`, at word 26: `LOG\x01`, then the
    firmware's log ring in SRAM (0x31000-0x34008).
  - IPI 26, `IPI_IN_VCP_READY_1`, at word 32, bit 16: 0x40000, the SRAM
    size.

  The log ring reads clk_init, the build commit ids, `vdec_service_init`,
  `vdec_resource_init`, "5 tasks to run", "send ready IPI", then the vdec
  and venc service entries. There was no IOMMU fault, so TF-A's mapping of
  the image IOVA (0x1_06c0_0000) holds under mainline; mapping it again
  from Linux is not needed. The only MPU complaint is region 9 being empty
  ([0x2000_0000, 0x2000_0000)), which is harmless.
  - IPI numbers are the vendor `vcp.h` enum (`IPI_IN_VCP_READY_0` = 5,
    `_1` = 26, `IPI_OUT_VDEC_1` = 0 / `IPI_IN_VDEC_1` = 1, `IPI_OUT_VENC_0`
    = 16 / `IPI_IN_VENC_0` = 17). The mailbox layout rule above places them.
  - The AP must ack each IPI (write its bit to the mailbox's +0x10c). A
    second release without acking mailbox 3 left hart 1 unable to send, and
    the VCP watchdog fired 32 s later.
  - `drv-bringup/vcpmbox` and `vcplog` read the mailboxes and the log ring
    while `vcpattach` holds the power.
- **Next:** a mainline remoteproc/rpmsg-style VCP driver that does this
  attach (reserve IOVA 0x1_1000_0000 for the 0x30d000 block, GPRs, SMC op 3,
  mailbox IRQs with acks). Then the decoder over IPI 0/1, with the vendor
  `mtk-vcodec` `vdec_vcp_if.c` (GPL) as the protocol reference.
- **The VCP driver (r29 out-of-tree, 2026-11-29).** `drivers/remoteproc/mtk_vcp.c`
  (drv-ksrc) attaches as a remoteproc: devapc SMC, MMUP re-latch, GPRs,
  release, then waits for READY. It talks through mainline's
  `mtk-vcp-mailbox` (MT8196; the MT6858 mailboxes are register-compatible, so
  the nodes use the MT8196 fallback compatible), one channel per mailbox. The
  IPI table is the stock DT's send/recv tables, laid out by the rule above. The
  mailbox driver acks every signal after the client's callback.
  - Result: attached, the firmware log (SRAM ring, from the LOGGER_CTRL INIT
    message: m[2] ring, m[4] write index, m[5] size) streams into dmesg, and no
    watchdog after 45 s.
  - vdec round trip works. `AP_IPIMSG_DEC_QUERY_CAP` (0xa100) on IPI 0, with
    share_obj id 1 (`IPI_VDEC_COMMON`, from the stock `mtk-vcodec-dec.ko`).
    The firmware first asks for its shared memory (`VCU_IPIMSG_DEC_MEM_ALLOC`
    0xc005, type 8 = SHM). We answer 0xd005 with the VDEC block's IOVA in
    va/pa/iova plus the packed IOVAs of VDEC_PROP and VDEC_LOG. Then
    QUERY_CAP_DONE (0xb100) comes back with the data address in the firmware's
    view: block at IOVA 0x1_6fc0_0000 shows as 0x7fc0_0000, so VCP
    0x2000_0000-0x7fff_ffff = IOVA 0x1_1000_0000-0x1_6fff_ffff as the remap
    table says. The firmware log names the layout: vsi 0x37050 bytes, formats
    at +0x37050 (128 x 16), frame sizes at +0x37850 (128 x 40).
  - **The firmware's DRAM writes never reach Linux's pages (2026-11-29).**
    The shared block came from `dma_alloc_coherent` at IOVA 0x1_6fc0_0000,
    mapped in the MM IOMMU's bank-0 table with the GenieZone TYPE2_INV
    sync. The whole block was filled with 0xa5, and after two QUERY_CAP
    round trips not one byte had changed. No IOMMU fault was logged.
  - First guess, since ruled out: the VCP's port bypasses the IOMMU, with
    TF-A owning per-port MMU-enable fields at 0x1e820000/0x1e821000. Those
    are the MMINFRA devapc AO's slave x domain permission matrix: TF-A's
    0x4882c478 writes 2-bit permissions (domain stride 0x40) for
    `MTK_SIP_HYP_DEVAPC_CTRL` (0x804), whose sub-op 4 loops over 0x100 and
    0x25 slaves and 8 domains. The devapc PD half is 0x1e826000 in the
    stock `devapc@10207000` node. `MTK_IOMMU_SECURE_CONTROL` (0x514) only
    stores its arguments in an SRAM mailbox at 0x1040d800.
  - **Where the firmware may have written.** Two tests, on r29, boot_ids
    46d829fc... and 6ce9e4c9.... Both used a block at 0x1_6fc0_0000-
    0x1_6ff0_cfff, which is System RAM. Known targets: the vsi area
    0x1_6fc0_0000-0x1_6fc3_704f, the formats table 0x1_6fc3_7050-
    0x1_6fc3_784f and the frame sizes 0x1_6fc3_7850-0x1_6fc3_8c4f. If the
    port bypasses the IOMMU, those writes hit live Linux pages; both boots
    have since been rebooted. Earlier `vcpattach` runs used 0x1_1000_0000
    and 0x1_ff40_0000.
  - **The port is translated (static proof, 2026-11-29).** The firmware
    log prints format strings that exist only in the `_dram` part:
    "init vdec drv pm info", "eVideoThreadCreate", "xTaskCreate success".
    Its boot code (0x388) sets a 256 MB window at VCP 0xe000_0000 from SRAM
    word 0, so it reads that part at bus address 0x1_06e0_0000. That is
    System RAM, and the part starts 0x29010 into `vcp_a`, so it cannot be a
    page-cache copy. The read went through a translation to the reserve:
    the image's DRAM part is in `vcp@bec00000` (IOVA 0x1_06c0_0000 = PA
    0xbec00000). Also:
    - TF-A maps the images itself: `mtk_iommu_get_reserved_iova`, a table
      at 0x4885d908 (mod 1 = VCP, IOVA 0x1_06c0_0000, up to 0xe00000), is
      written as 1 MiB sections into its "protect" pgtable
      (`platform_mtksmmu_protpgd`, the `smmu-pgd@bbe00000` reserve).
    - The stock VCP node has `iommus = <&disp_iommu 0x402a2>`: dom 4,
      larb 21, port 2.
  - **Why Linux's mappings stay invisible: GenieZone share regions.** The
    stock `mtk_iommu.ko` (`jolla/work/stock/vr/all/lib/modules/`) calls
    SMC 0xbb00ffa5 (`mtee_hypmmu_reg_share_region`; args IOVA >> 12,
    size >> 12, table 0) once, after `GET_TYPE2_EN` (0xbb00ffa4), for each
    `mt6858_multi_dom_mm` region flagged 1. The domains:

    | dom | range | share | users |
    |---|---|---|---|
    | 0 | 0x1000-0x3_ffff_ffff | | display, GCE |
    | 1 | 0x1000-0xfbff_ffff | | |
    | 2 | 0xfc00_0000 +64M | yes | larb 20 |
    | 3 | 0x1_0600_0000 +32M | | TF-A's images |
    | 4 | 0x1_1000_0000 +0x6000_0000 | yes | VCP (21/2) |
    | 5 | 0x1_7000_0000 +0x9000_0000 | | vdec (larb 4) |
    | 6 | 0x2_0000_0000 +2G | | larb 7 |

    Mainline never registered dom 4, so the VCP saw TF-A's entries but
    none of ours, and our writes at 0x1_6fc0_0000 hit unmapped entries.
    They could only reach Linux-mapped pages, and the 0xa5 page did not
    change, so the two r29 tests most likely never wrote System RAM.
  - **r30 does what stock does.** `mtk_iommu` lets larb 21 attach with no
    SMI larb: the master links to the IOMMU itself. The VCP gets a region
    of its own, 0x1_1000_0000-0x1_6fff_ffff. TF-A's 0x1_0600_0000 +32M is
    a region with no masters, so 4G-8G reserves both. Only the VCP's
    region is shared with the hyp-MMU; dom 2 is left alone, because the
    camera's 0-4G allocations start at its top, inside it. `mtk_vcp` takes one
    32 MiB `dma_alloc_coherent` block in that window. The PA carve-out is
    gone, since a translated port could not reach it.
  - **Containment** now rests on the IOMMU: the VCP reaches only TF-A's
    image entries and whatever Linux maps in its region, which is only
    the VCP's own block. Checked on r32 (2026-12-01) with
    `module_blacklist=mtk_vcp`, the in-tree driver with the block filled
    with 0xa5 (`drv-bringup/vcp30`) and `vcpq`: the hyp-MMU share was
    logged, the firmware wrote its format and frame-size tables (7808 of
    491520 bytes of the vdec region, no other region touched) and the boot
    had no IOMMU fault, SError or Oops.
  - Firmware buffers that the decoder owns (the bitstream) must also be
    mapped in the VCP's region: one pgtable serves every region, so the
    VDE sees those IOVAs too. Stock does this through its `vcp-io-vdec`/
    `-venc`/`-work` stub devices (all `iommus = 0x402a2`).
  - The firmware's MPU (0x13e84) splits the window three ways: region 8
    is the shared block (GPR address and size), region 9 is 0x2000_0000 up
    to it and region 10 is the rest up to 0x8000_0000. So buffers anywhere
    in the VCP's region are reachable, not only the block.
  - The old bring-up overlays put the decoder on 0x80-0x89, which is
    larb 7 (`SMI_L7_ID` = 4), not larb 4 (`SMI_L4_ID` = 3, 0x60-0x69).
  - **The core cannot be stopped or released twice.** After `mtk_vcp`'s stop
    (SMC op 2), RSTN still read 0x0000ff01. A second op 2 and op 3 both
    returned -1. The stock driver halts the firmware first (VCP_SET_HALT,
    then it waits for the core status to read gated + halted). Until that
    handshake exists, the driver must never stop or re-release the core.
    It sets `suppress_bind_attrs`, and stop only warns.
  - Lesson: a probe module read 0x1e820000 (`VCP_GCE_MMU`), the MM IOMMU's
    bank-0 fault registers and 0x1eca5040 without holding their power, and
    one of those reads hung the bus and wedged the phone. Read only blocks
    your module has powered and clocked, and nothing in mminfra, the IOMMU
    or cfg_sec.
- **Series: `linux-mt6858` r32, 0319-0330** (first drafted on drv-ksrc
  `jp2601/drivers` dbd47b20e..7928b6cbf). First the two
  IOMMU patches (above), then the mailbox binding (MT8196 fallback), the VCP binding,
  `remoteproc/mtk_vcp.c`, the DT (mailboxes, the MM_PROC_DORMANT domain
  under MM_INFRA, the VCP on 21/2) and the config. Then
  vcodec: `common/mtk_vcodec_fw_vcp.c` (fw type VCP, "mediatek,vcp"
  phandle) and `decoder/vdec_vcp_if.c` + `vdec_vcp_ipi.h` (the firmware
  ABI; vsi offsets asserted against the stock module: `dec` at 0xe78,
  64-frame lists). It also adds an `mt6858-vcodec-dec` stateful pdata
  (H.264 to MT21S, the firmware's one-plane MM21, 0326). 0327 makes a
  second `V4L2_DEC_CMD_STOP` during a drain return -EBUSY. 0331-0332 add
  the decoder's binding and node (at the root: it has no registers; larb4
  ports 0-9, VDE0, the vdecsys CKEN/ACTIVE/CKEN_ENG clocks, `mediatek,vcp`),
  enabled on the JP2601.
- **Encoder (r52, 0365-0373, 2026-12-06).** The VCP firmware's venc service
  speaks the stock 6.12 `venc_vcp_if.c` protocol (MediaTek's
  kernel_device_modules-6.12, as Motorola publishes it); the layouts were
  checked against the stock `mtk-vcodec-enc.ko`. Messages 0x1000-0x5000 on
  share_obj id 3 (IPIs 16/17); H.264 is codec 1 to the firmware (13 made
  HEVC); vsi `config` 0x230 bytes, free list at 0x250, `venc` at 0xa60.
  - Capability table: NV12/NV21/I420/YV12 in one or more planes and RGB;
    H.264 and HEVC up to 2560 pixels a side, level 5.0. 3280x2464 (the
    IMX616's full frame) took 50 ms a frame and made a broken stream.
  - The firmware clocks the encoder fully only for an operating rate of
    75 fps and up (2048x1536: 20 ms a frame; under that 40-150 ms). MMDVFS
    votes made no difference. The driver sends no DVFS start/end: a
    phone hang followed long sessions that sent them, then a camera launch
    (not reproduced; four rounds without them survived).
  - Its rate control ignores the bitrate (P frames QP 0-51, up to
    600 Mbit/s). Constant QP (mode 2, I/P QP at config 0x68/0x6c) holds,
    and param 25 changes the QP mid-stream, so the driver runs the rate
    control: 14.8 Mbit/s for 14.2 at 2048x1536. Without frame timestamps
    the firmware raised large frames' QP to 51.
  - The bitstream must be in the VCP's IOMMU region: with the encoder's
    own mapping the header encode failed (-EIO).
  - Frames arrive through the free list (one-way 0x5000 message); headers
    are on it by the ENCODE acknowledgement.
- **Encoder fixes (r53, 0374-0377, 2026-12-06).**
  - The header mode defaulted to separate. GStreamer's v4l2h264enc never
    sets it and matches each CAPTURE buffer to one frame by timestamp, so
    the header took frame 0's slot and the IDR frame was dropped ("Encoder
    is producing too many buffers"): 270 of 300 frames, starting at
    1.000 s. 0374 defaults to joined, as venus, coda and amphion do. The
    separate mode itself was right (a header-only buffer with frame 0's
    timestamp, then all 300 frames with theirs); GStreamer still loses
    frame 0 when a pipeline asks for separate explicitly.
  - CAPTURE buffers kept the 160x128 default's 20480 bytes unless the
    client set a size, and v4l2-ctl sets only the pixel format. The
    firmware squeezes frames to fit and returns the ones it cannot fit
    empty (header-only when joined): 22 in 60 at 2048x1536. 0375 keeps them
    at least a byte a pixel of the OUTPUT frame. The v4l2-ctl loop that
    stopped after 38 frames was also reading a test file padded for the old
    plane sizes, so it hit a short read after 61 frames and sent STOP.
  - The default frame rate was stored upside down (1001/30000 fps, so 0);
    0376 makes it 29.97.
  - USERPTR failed v4l2-compliance: vb2-dma-contig takes only cache-aligned
    user memory, and the test's buffers start 8 bytes before a page end.
    0377 leaves USERPTR off on the VCP, as the decoder does.
    `v4l2-compliance -s` passes 54/54.
- **Series: `linux-mt6858` r35, 0333 (microSD card detect).** GPIO9 reads 1
  with a card in and 0 with the slot empty (read through the GPIO chardev
  with mtk-msdc unbound, 2026-12-03), as the stock DT has it
  (`cd-gpios = <&pio 9 0>`). 0247 had taken it as active low from one
  reading, so a card already in was never started, and one put in was tried
  only while its contacts bounced (CMD8/CMD55 timeouts), then never again.
  With it active high a card at boot and a hot-plugged one both come up as
  high-speed SDHC with no command errors; taking one out logs four CMD13
  timeouts and "card removed", and the empty slot stays quiet. Stock's
  VMCH_EINT_LOW gate and MSDC1's extra clocks (pad macro, bus/AXI/AHB) were
  not needed for this.
- **Series: `linux-mt6858` r38, 0335 (coulomb counter).** `current_now`
  came from the charger ADC, so it read 0 unplugged. It now comes from the
  gauge's CIC1 current (BM 0x7e7, 16 bits, 915.527 uA/bit) and the new
  `charge_counter` from its coulomb counter (BM 0x778, 32 bits, 0.128
  uAh/bit), both latched together through FGADC_CON3 0x770 and positive
  into the battery. Registers and scales are from MediaTek's
  `mt6379-gauge.c` (its `mt6720-gauge` entry is BAT1). The stock LK turns
  the gauge on and sets its 1 mOhm range and gain trim every boot; the
  driver only reads, and keeps the charger ADC if FG_ON (0x76e bit 0) is
  clear. The capacity estimate is unchanged. On the phone (2026-12-04):
  negative while discharging, and `charge_counter` deltas agree with the
  averaged `current_now` to 11 %; screen-off idle read 76.5 mA.
- **Series: `linux-mt6858` r58, 0383 (capacity from the coulomb
  counter). Not yet verified on the phone.** The capacity was the OCV
  table at the voltage less the IR drop at the charger ADC's current,
  which is 0 unplugged, behind a clamp that only let it fall: flat at
  idle, steps at screen-on (81 to 78 % in 3 min), and re-estimated under
  load at every boot (98 to 87 %, 86 to 89 %). UPower had no
  `charge_now`/`charge_full`, so 0 Wh and no time to empty (2026-12-09
  logs). Now the charge is the counter's count from an anchor and the
  capacity is `charge_now`/`charge_full` (`charge_full` = the charge at
  4.34 V, 83 % of 5424 mAh). Anchors: at boot the capacity the gauge
  kept in SYSTEM_INFO_CON1 0x7fb (bits 6:0, valid bit 7, where
  `mt6379-gauge.c` keeps its UI SoC; written on every change; ignored if
  the voltage disagrees by more than 15 points), else the voltage with
  the gauge's current; full at termination; a point towards the OCV
  table after 30 min below 150 mA off the charger when they differ by
  more than 3; the voltage below 5 %. All on property reads, no new
  work. No model name or serial: nothing provides one.
- **Series: `linux-mt6858` r59, 0384-0385 (charger polls only on a
  charger). Not yet verified on the phone.** The charger's temperature
  work rescheduled itself every 10 s whether or not a charger was there,
  so an unplugged phone woke every 10 s for two I2C reads. It now
  reschedules only while power-good (0x070 bit 0) is set; the MT6720's
  `fl_pwr_rdy` and `fl_detach` events (hwirq 0 and 1, through the PMIC
  line on GPIO118) start and end it, as MediaTek's `mt6379-charger.c`
  re-reads power-good on both. On a charger it stays at 10 s: the
  charger's TS pin is not on the thermistor and its watchdog is off, so
  this check is the only stop at 55 C and below 0 C.
- **Series: `linux-mt6858` r60, 0386 (no system idle while the GPUEB
  answers).** 26121101 (r59) hard-reset every 1-1.5 h (`HW_reboot`). The
  console ramoops of all five resets on 2026-12-11 shows one sequence: "No
  answer to GPUFreq IPI command 6" (power off) after 10 s, then at the next
  runtime resume "Failed to boot MCU", "Soft reset timeout", and the
  watchdog. Toggling `power/control` on/auto with the screen off failed on
  the 8th cycle; with the `system-vcore` idle state disabled on every CPU,
  60 cycles passed. A CPU waking every 500 ms did not bring the answer, so
  the EB stalls, not only its interrupt. 0386 holds a CPU latency request
  of 0 from each command until its answer (1-21 ms). Why 26120801 went two
  days without it is not settled; no r57-r59 patch touches the GPU path.
  On the phone (r60 kernel on the 26121101 root, 2026-12-11): 150 cycles
  of the same loop with `system-vcore` enabled, no GPU error, then 1 h 38
  min up with `auto` and no reset.
- **Series: `linux-mt6858` r61, 0387 (a missed EB answer fails cleanly).
  Not exercised on the phone: r60 no longer misses one.** A power off the
  EB does not answer now takes the domain as off, so the next resume asks
  the EB to power on again; a GPU that stays off fails that power on (no
  answer, or the MTCMOS count check) and Panthor's resume returns an error
  rather than resetting an unpowered GPU into a bus hang.
- **Series: `linux-mt6858` r39, 0336-0339 (MSDC1 gates, UFS M-PHY).** MSDC1's
  host and bus gates are its real `pericfg_ao` clocks and turn off when
  mtk-sd runtime-suspends. No measurable change in screen-off drain. The
  BL31 statistics (`scripts/mt6858/lpm-stats`) show why: MT6858's lpm v2 has
  only the vcore (id 0) and bus26m (id 1) constraints, vcore is the deeper
  one (26 MHz off and vcore low) and it is entered about 13 times a second
  with the screen off; bus26m only takes MCUSYS-level entries.
- **Series: `linux-mt6858` r42, 0340-0341 (GPU runtime PM): safe, not
  sufficient.** With `power/control` at `auto`, the phone hard-hangs within
  a few screen power-key cycles, silently (no panic, no pstore record).
  0340 waits for MFG0's power ack before each GPUFreq IPI and will not
  touch the EB while MFG0 is off; 0341 powers Panthor's shader cores and
  tiler off before the L2 on a fast suspend. With both plus a debug trace
  in the power path (r41 test build, 2026-12-04), 100 cycles passed; without
  the trace (r42) the phone hung on cycle 6. The trace's delays hide a race
  these do not close, so the GPU stays powered (`control=on`). The prize is
  8-11 mA at screen-off idle (66.5 and 63.3 against 74.7 mA with the GPU
  runtime-suspended).
- **Series: `linux-mt6858` r42, 0342-0343 (status LED).** The AW2023 runs
  its breathing in hardware through the pattern trigger's `hw_pattern`.
- **Series: `linux-mt6858` r44, 0344-0349 (touch and display vote follow
  the panel).** The CST66xx kept scanning and interrupting with the screen
  off. As a `drm_panel_follower` it now drops its interrupt, reset and
  supplies when the panel is unprepared: unbinding it at screen-off read
  78.3 mA against 82.1 mA (2026-12-04). The VCP drops the display's MMDVFS
  vote the same way and votes again before the display starts.
- **Series: `linux-mt6858` r44, 0350 (Panthor read-back).** Reads back
  before the GPU's power domain goes down on suspend; the candidate fix
  for the GPU runtime-PM hang. Runtime PM stays off until its device rule.
- **Series: `linux-mt6858` r45, 0351-0357 (The Other Half).** The back-cover
  pogo connector, from the vendor DT (`yft_pogo_pin`, `i2c@11d00000`): INT on
  GPIO76 (`TOH_INT`, held in GPIO mode with a pull-up by the pin
  controller), the ID resistor on the MT6363's VIN6 read without the PMIC's
  pull-up (`in6_open_v`), 5 V out on GPIO101 (the `toh-5v-output`
  regulator-output) and the bus on I2C0 (`/dev/i2c-0`), whose pull-up supply
  on GPIO15 is its `vbus-supply`. LK leaves GPIO15 high; the kernel now turns
  it off until a transfer. 0351 makes the PMIC AUXADC's IIO scale millivolts
  per count (it was the full-scale voltage). `marathon-tohd` identifies a
  cover from these and lends the bus to its handler.
- **`marathon-tohd` and the bare pads (2026-12-05).** With no cover the ID
  input (VIN6) reads 955 mV open and 1006 mV with the PMIC's 100 kOhm
  pull-up, so the pads already sit at about 0.95 V through about 6 kOhm. That
  is not the open 1.8 V the vendor thresholds assume, and it fell in their
  10 kOhm band. INT also reads low with no cover. So tohd took the bare pads
  for a cover: it switched the 5 V on and probed 0x50, which NACKed. tohd now
  treats 930-1030 mV as no cover. A cover counts as present only while the ID
  reads the band it was identified in. Covers with memory also need the
  descriptor at 0x50. The resistor table (6.2, 10 and 15 kOhm) is the
  vendor's and is uncalibrated. Against the measured 0.95 V through about
  6 kOhm, those resistors would read nearer 480, 590 and 680 mV. Calibrate it
  with a real cover, and check which INT edge an attaching cover gives.
- **Series: `linux-mt6858` r47, 0362 (MT6363 AUXADC registers).** Upstream
  reads VSYSSNS, the VIN inputs and the VCORE/VPROC/VGPU temperatures from
  the wrong result registers, and sends the VIN select to register 0, so
  those channels timed out ("Resetting stuck ADC!") and `vgpu_temp` returned
  VSYSSNS. Each request clears the ready bit where its result lands: temps
  ADC30-32, VIN ADC37 (0x10d2, coreboot's ADC_OUT_CH12), VSYSSNS ADC40; VIN
  is selected in 0x11c4 (coreboot's SDMADC_EXT_THR_SRC_SEL). All channels
  read on the phone: `sys_sns_v` 4278 mV against the gauge's 4281 mV. With
  no cover, `in6_open_v` reads 955 mV (`in6_v` 1006 mV): about 6 kOhm to
  about 0.95 V, not the open 1.8 V `marathon-tohd` takes as absent.
- **TOH cover ID, from Jolla's sources (2026-12-05).** The 955 mV above is
  not bare pads: it is a 10 kOhm cover, most likely the phone's own back
  cover (every Jolla back cover is a TOH).
  - The sources:
    - The JP2601 TOH spec (docs.sailfishos.org/Develop/Hardware/JP2601-TOH)
      assigns the ID pull-downs: 10 kOhm for 8-bit addressed memory, 15 kOhm
      for 16-bit, 6.2 kOhm for no memory. INT is pulled to 1.8 V in the
      phone and a cover grounds it, so INT low means attached. Detach is INT
      high with the ID pull-down gone.
    - Jolla's own covers (Reference/Devices/JP2601-TOH) carry 4 KiB as 16
      blocks of 256 bytes, so they are 10 kOhm.
    - Symbiosis (github.com/sailfishos/symbiosis, `src/id.rs`) sorts the ID
      in mV: 600-799 is 6.2 kOhm, 800-999 is 10 kOhm, 1000-1199 is 15 kOhm,
      and 1750 and above is absent. It waits for INT low and treats INT high
      as detach or the cover's interrupt (`src/back_cover.rs`). It retries
      an INT-low reading with no ID up to 49 times.
    - The stock DT reads `yft_pogo_pin` on channel 0x31c, which is VIN6 with
      pull-up select 3 (open), the same input as `in6_open_v`.
    - On stock Sailfish 5.2.0.17, an Inari Blue cover reads
      `yft_pogo_pin_adc_value` 954 with INT 0 (github.com/silly82/jp2601-toh,
      `docs/toh-hardware.md`).
  - Here INT reads low even with GPIO76's pull-up requested, so something is
    holding it to ground.
  - The model is V = 1.8 V x R / (R + Rp). Rp = 8.85 kOhm, fitted to
    955 mV at 10 kOhm. It gives 742 mV for 6.2 kOhm, 955 mV for 10 kOhm,
    1132 mV for 15 kOhm and 1800 mV open. Each sits inside Symbiosis's band
    at 1 % tolerance.
  - With the PMIC's 100 kOhm pull-up to 1.8 V, the model predicts 993 mV for
    `in6_v`. The measured 1006 mV fits if that pull-up is nearer 70 kOhm or
    its rail nearer 2.1 V.
  - `marathon-tohd` changes:
    - It uses Symbiosis's bands, and drops #311's 930-1030 mV "no cover".
      Readings between the bands are still no cover.
    - While INT stays low with no ID resistor, it re-reads the ID about once
      a second, up to 50 times.
    - It reads up to 16 blocks.
  - On the phone, 8 s on a private bus: `cover attached, ID 956 mV: Small`,
    then 0x50 NACKs. `Present` stays false, and `toh-5v` and `toh-bus` end
    disabled. It still NACKed with a 500 ms wait after the 5 V came on
    (Symbiosis waits at least 600 ms), so the 50 ms wait is not the cause.
  - Still assumed:
    - The 1.8 V source and the 8.85 kOhm, which are fitted, not documented.
    - That a cover is attached. Removing the back cover should read about
      1.8 V with INT high.
    - Why I2C0 NACKs a cover that ID and INT both report. The stock DT runs
      this controller as `mediatek,mt6991-i3c` in mixed mode.
- **Series: `linux-mt6858` r49, 0363 (the TOH bus supply's startup
  delay).**
  - I2C0 switches its `vbus-supply` (GPIO15, the connector's I2C pull-up
    supply) on at the start of each transfer and off at its end. The
    supply had no startup delay, so every transfer began before the bus was
    up, and the back cover's memory at 0x50 NACKed.
  - Held on by a test module, the same bus read The Orange's descriptor:
    JTOH, vendor 0001, product 0001, "Jolla Mobile Ltd", "The Orange",
    55 bytes, CRC-32 b88d9f29 correct. `marathon-tohd` then reads it end to
    end: `Present`, 0001:0001, and the 5 V off after the read.
  - From enable to read, 10 tries at each delay: up to 5 ms fails (1/10 at
    5 ms); 6-12 ms succeeds 10/10. That holds for both one combined
    write-read transfer (WRRD) and separate transfers.
  - 0363 gives the supply `startup-delay-us = <20000>`, about 3x the
    measured minimum. Each transfer on I2C0 now waits 20 ms first.
- **Series: `linux-mt6858` r50, 0364 (MMDVFS votes for the VCP's
  clients).**
  - The VCP firmware sets each MM mux from its user's vote. Nothing voted
    for the camera, so CAM_SEL sat at mmpll_d5_d2 (CLK_CFG 0x0d0 [11:8] =
    9, about 275 MHz) and CAM_A's TG overran on every full-size frame.
  - 0364 exports `mtk_vcp_mmdvfs_vote()`; the raw pipe votes user 10 at
    OPP 0 while it streams, which moves CAM_SEL to univpll_d4 (624 MHz).
  - Vote only while the camera is powered: a vote cast with CAM_MAIN off
    hung the phone until the watchdog reset it.
- **Display power-off (DIS0) is not done.** Letting DIS0 power off (runtime
  PM in mmsys and the mutex) loses the display's SMI and mmsys state: the
  first screen-on after it timed out on vblank and the panel showed white.
  It needs an SMI common and larb driver that restores that state, as the
  Q25 did. Measured at screen-off idle it saved nothing (77.9 against 74.7
  mA), so it is parked.
- **Series: `linux-mt6858` r62, 0388-0403 (26 MHz and VCORE off at
  screen-off). Compile-tested only; not run on the phone.** The SPM's
  hardware clock-gate check holds 26M/VCORE while CSI_RX, MM_PROC, MM_INFRA
  or TVDPLL is on (`~/q25-build/jolla-power/SLEEP-REPORT.md`); each alone
  measures ~0, so all go together:
  - CSI_RX: 0388 takes a bootloader-left default-off domain over so genpd
    can switch it off; camera/0009 enables runtime PM on the CSI PHYs,
    which held it from the overlay's apply on.
  - MM_PROC and MM_INFRA: 0391-0393 halt the VCP a second after its last
    user (codec instances, the display and camera MMDVFS votes), as the
    stock `vcp.ko` does: GIPC bit 13 at cfg (0x1ec24000) + 0x98, harts
    report 0x34 at core0 +0x54/+0x58, core0 status 7, SMC 0x52c op 2,
    devapc off, runtime PM put. TF-A's op 3 refuses while core0 +0x04
    bit 0 (its own hold, set by op 2) is set, so the domain must power
    off between halt and the next release; the driver says so if not.
  - DIS0 and TVDPLL: runtime PM in mmsys and the mutex (r40), the mutex
    holding the display APB bus, SMI common and 26M gates, larb0/1 with
    the bootloader's setup (read on the phone with DIS0 never cycled: all
    ports untranslated, OSTDL 0x7f7f) linked to the DRM device. DIS0's
    `top_disp0_sel` is its domain clock, so it drops with the domain.
  - New risks: MM_INFRA power-cycles for the first time (MM IOMMU under
    the GenieZone hyp-MMU; the display SMI common's mainline init); a VCP
    halted before genpd's sync_state cannot restart until it.
- **r62 on the phone (26121701, 2026-12-17): the VCP restart failed.**
  - What happened: the screen went off at 77 s and the VCP halted with no
    warning. At the 528 s power key, op 2 returned 0 (RSTN 0xff00, the same
    as at boot) and op 3 returned 0. Then the log read `no ready message:
    status 00000000 pc 000003b6`, the display vote failed with -110 and the
    CRTC got no vblank. Part B was pulled in r64 (#595).
  - PC 0x3b6 is the `lw` in the boot code's copy loop (0x3b2-0x3c6). The
    loop copies the image's DRAM part in through the 0xe000_0000 window,
    that is IOVA 0x1_06c0_0000+, from TF-A's own pgtable. So TF-A had
    reloaded the SRAM, and the core ran, but its first DRAM read never
    completed.
  - Cause: TF-A owns MM IOMMU banks 1-4 (0x1e803000-0x1e806000). Its
    `MTK_SIP_KERNEL_IOMMU_CONTROL` handler (bl31 0x4881f778, magic
    0xb7d9fb00 in a4) saves them with cmd 2 and restores them with cmd 3:
    PT_BASE, +0x120/+0x124/+0x114, and bank 4's +0xf04/+0xf08/+0xf10. Banks
    1 and 4 get TF-A's pgtables. The stock `mtk_iommu.ko` calls 0x402 in
    `mtk_iommu_hw_suspend` and 0x403 in `mtk_iommu_hw_resume`, after it
    restores bank 0. Its mt6858-disp-iommu data has flags 0x211c7310,
    type 0 and id 0. Mainline restores only bank 0. Before r62 MM_INFRA
    never powered off, because the VCP held the IOMMU from attach on.
  - 0404 adds the save and restore; it shipped in r74 (#595).
- **DIS0 powers off again (r76, 2026-12-18).** r74 kept DIS0 on (0408),
  because after its own power cycle the mmsys crossbar (0xc04-0xeff and
  0xfc) read 0 and ignored writes, so the panel came back white; the SPM
  then never left 26M on at screen-off (vtcxo_dur and 26m_evt stayed 0).
  - The vendor kernel powers DIS0 on in another order: PWR_ON, its ack,
    50 us, PWR_ON_2ND; after RST_B and before the SRAM and the bus
    protection, it opens mm_smi_common (MMSYS 0x108 bit 31) and mdp_smi0
    (MDPSYS 0x1f000108 bit 2), and closes mdp_smi0 again afterwards.
  - 0412 puts back mmsys's eleven boot registers and the connected routes
    at runtime resume; 0413-0418 do the vendor order and drop 0408.
  - On the phone: five screen-off/on cycles each powered DIS0 off and on,
    the routes read back after every resume (0xc14 0x40000, 0xd00 0x40000,
    0xe00 0x30003), and every wake lit the panel cleanly.
  - The r76 series itself (#652) merged unbooted and never brought the
    display up: with MMSYS as an access controller, fw_devlink saw a cycle
    between it and the power controller and relaxed both links. mmsys then
    probed before the power controller (which waits for the driverless
    syscons until the 10 s deferred probe timeout), and failed for good with
    -ETIMEDOUT at that timeout; the panel supplies were cut at 31.7 s.
    r77 marks MMSYS a post-init provider of the power controller (0416,
    0418), so mmsys waits for it again.
    r86 (0429) marks the driverless syscons the same way: the power
    controller, and with it the display, touch and USB, no longer waits
    those 10 s at every start.
- **What the decoder needed on hardware (r32, 2026-12-01):**
  - The firmware runs the MM DVFS (mmdvfs v3) itself and lowers every MM
    mux it owns, display included, when nothing votes for them: the first
    decode moved disp0 from tvdpll (594 MHz) to mmpll_d6_d2 (229 MHz) and
    the 90 Hz panel showed noise (CLK_CFG 0x20/0xa0/0xc0/0xd0 changed in one
    step). `mtk_vcp` now starts it as the vendor `mtk-mmdvfs-v3` does
    (MMDVFS block with nothing forced or voted, FUNC_MMDVFS_INIT on IPI 9,
    each message carrying the block's IOVA) and votes USER_DISP_AP at OPP 0.
    OPP 0 is the fastest (`opp = freq_num - i - 1`): a vote of 3 broke the
    panel at boot.
  - The firmware's only 8-bit frame format is MT21S, one plane: with two
    planes it wrote chroma past the luma buffer (VDE write faults at
    Y + 0x70000) and the chroma plane stayed empty.
  - It picks the motion-vector buffer by `dec.index` and reads
    `general_buf_fd` 0 as a buffer: pass the capture index and -1.
  - It asks to lock the core while the AP waits on DEC_START, and the AP
    already holds `dec_mutex`: answering it through
    `mtk_vcodec_dec_enable_hardware` deadlocked for the 5 s timeout.
  - Result: `clip.h264` decodes bit-exact against ffmpeg (luma and chroma,
    30 frames), three runs in a row, no IOMMU fault, no display-domain mux
    change and no vblank timeout in the 2 minutes after each.
- Decode test tooling is ready: `drv-bringup/vdectest` (a static V4L2
  stateful client, one access unit per buffer, raw CAPTURE dump), `clip.h264`
  (640x480, 30 frames, High with B-frames), `ref.nv12` (ffmpeg) and
  `cmp.py` (MM21 detile + per-frame max error).
- **Decoder for Android (r55, 0379-0381, 2026-12-07).**
  - S_FMT on OUTPUT took sizeimage 0 as given (it skips TRY_FMT's check),
    and the next REQBUFS hit `WARN(!plane_sizes)` in `vb2_core_reqbufs`.
    0379 sizes a coded format's buffer at a raw 4:2:0 frame, at least 1 MiB.
  - INIT carries no codec. The firmware asks with CHECK_CODEC_ID (0xc008),
    codec by codec, with the secure flag in the status, and takes the first
    yes; it asked 1, 2, 6, 13, 3 for a VP9 stream. The backend said yes to
    everything, so every stream decoded as H.264. 0380 answers by the OUTPUT
    format (stock `enum mtk_codec_type`: H.264 1, HEVC 2).
  - QUERY_CAP (ids 0 and 1) lists frame formats M21S, MTSR and MTST (8-bit,
    10-bit raster and tiled, one plane) and coded H264, HEVC, HEIF and VP90.
    Frame sizes: H.264 16-2560 x 16-1440 (steps 16/32), HEVC and VP9 16-2560
    x 16-1440 (64/64). 0381 offers what the firmware lists and the backend
    can name: H.264 and HEVC.
  - VP9 (r85, 0427): the firmware's codec numbers are its own (H.266 is 4,
    so VP8 5, VP9 6, AV1 13). A packet with a hidden and a shown frame comes
    back with "need more output" (0x10) and is sent again with the next
    frame buffer. 300 frames of 1080p are bit-exact against libvpx. AV1 has
    a number but no decoder in this chip.
  - The clock (r85, 0428): the firmware stays at 218 MHz until
    SET_PARAM_MMDVFS (21) names a stream, then takes 546 MHz for 1080p.
    1080p in fps, before and after: VP9 46/70, H.264 105/171, HEVC 131/198.
  - Checked: H.264 (640x480, 1080p) and HEVC (640x480 coded 640x512,
    720x1280) decode bit-exact against ffmpeg through FFmpeg's v4l2m2m and
    the MM21 copy; 720x1280 at about 300 fps; the encoder still encodes.
- Stock vendor modules matching the firmware are in
  `~/q25-build/jolla/ref/6.12.38-4k/` (`mtk-vcodec-dec.ko`, `vcp.ko`, ...):
  check struct layouts and IPI numbers against them, not only the GPL source.

## Cameras

Three sensors (IMX766 main on CSI1 C-PHY, IMX214 second rear on CSI2,
IMX616 front on CSI0) feed SENINF; cam-mux 2 feeds CAMSV2, which writes
raw frames through larb13 port 6 and the MM IOMMU (CAM region 0-4 GiB, as
in the stock kernel).

- Linux runs at EL1 under GenieZone, whose hyp-MMU "type 2" shadows the
  MM IOMMU's page table. mtk_iommu has to send it TYPE2_INV
  (SMC 0xbb00ffa7) after every map and unmap (0287). Without that, every
  CAMSV write faults; with only the map side, DMA lands in freed pages.
- The raw pipes (P1, CAM_A/CAM_B) reach memory through larb16/larb17 and
  the MM IOMMU's 0-4G region, as CAMSV does; CAM_SUBA/CAM_SUBB take the
  camsys_rawa/rawb gates as subsys clocks, like CAM_MAIN takes camsys_main's
  (0358-0361). docs/hardware/mt6858-isp.md maps the ISP.
- The kernel has no udmabuf, so libcamera's software ISP uses
  /dev/dma_heap/system, which the app sandbox binds.
- The IMX766 has the stock driver's 4x4 binned 2048x1536 mode at 30 fps
  (0294, 744 Msym/s per trio, listed in the overlay) for the viewfinder;
  stills use the 2x2 binned 4096x3072 one. CAMSV allows cacheable
  buffers (camera/0008): libcamera asks for them, and the software ISP's
  statistics read them through the CPU cache.
- Open in r22: CAM_MAIN's infra bus protection (MMSYS_STA_0 bits 30-31,
  STA_1 bits 9-10) is set again after the first stream and never released,
  while genpd still shows cam-main on. Its power-off probably fails after
  re-enabling the protection. Clearing the bits by hand at power-up gives
  frames.

## Next

1. Flash the first image (`/mnt/deckard-build/jolla/img/FLASH.md`) and
   read its boot over USB and from U-Boot's last-log screen.
2. Ask Jolla about their clock and DT plans; `clk-mt6858` unblocks touch,
   SPMI and everything after it.
3. Touch (above), then the PMIC keys, so the screen can blank and wake.
