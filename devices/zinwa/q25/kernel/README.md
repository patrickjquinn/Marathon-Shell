`packaging/packages/linux-zinwa-q25` builds the Q25 kernel from ellyq's
`mtk_g99-mainline` at `978b8b67` with one `git format-patch` series and the
phone's configuration. The series is kept as clean, atomic patches for the
MT6789 tree and mainline; each patch's commit message carries its rationale.
docs/roadmap/Q25-UPSTREAM-PLAN.md lists what each patch replaces.

Device kernel series (this one, linux-mt6858 and the other ports) merge only
after a device boot: the PR records a `Tested-on-device:` line with the build
and what was checked, since CI builds kernels but boots none.

| Patches | What | Where it goes |
|---|---|---|
| `drm/mediatek: Add MT6789 display support` | MT6789 mmsys/DSI data on the MT8186 tables. | MT6789 tree, with linux-mediatek `880bc1cbf3a3` (W5). |
| `power: supply: bq256xx: ensure charging…` | Clears EN_HIZ, sets CHG_CONFIG at probe. | linux-pm (W9). |
| `pinctrl: mediatek: mt6789: guard the sleep PM ops` | Build fix. | Fold into ellyq's pinctrl patch. |
| `iio: adc: mt6359-auxadc: Include the ADC resolution…` | BATADC scale. | linux-iio, reconciled with mt6768-mainline `ca09cacace6d`. |
| `arm64: dts: … mt8781-zinwa-q25` (board, accepted boot, audio/sensors/CONNSYS, panel Doze, camera pool, MD1) | The board DT the phone boots, on upstream's `mt8781-zinwa-q25.dts`. | ellyq's DTS; vendor nodes to overlays (W19, section 4). |
| `mfd: mt6358: Fix AUD and MISC top interrupt status bits` | ACCDET irq storm. | Mainline (W10). |
| `dt-bindings: iio: imu: icm42600: …`, `iio: imu: inv_icm42607: …` | Backports of torvalds `e097c0108de9`, `22addefdabdf`, `2871c45d9469`…`87775fff21b1`. | Drop when the base passes v7.3. |
| `media: i2c: imx111: …`, `media: i2c: s5kjn1: …`, `iio: magnetometer: mmc5633: …` | Sensor fixes found on the Q25. | linux-media, linux-iio. |
| `pinctrl: mediatek: mt6789: Drop the unused EH driving table` | W=1 fix. | Fold into ellyq's pinctrl patch. |
| `dt-bindings: gnss: add MediaTek MT6789 CONNSYS GNSS`, `arm64: dts: … describe the GNSS receiver` | The GNSS node and its LNA pin states for `mtk-connsys-gnss`. | With the driver, to the MT6789 tree. |
| `arm64: dts: … Build with overlay symbols` | `-@` for the runtime camera overlay. | Drops with the camera overlay (W7). |
| `Input: synaptics-rmi4 - add support for reset gpios` (Roman Vivchar's RFC), `… hold reset while the sensor is off` | The touchscreen's reset line. | linux-input, with the RFC. |
| `clk: mediatek: mt6789: Parent the I2C wrapper gates to i2c_pseudo_ck` | The I2C clocks were orphans at 0 Hz. | MT6789 tree (W2). |
| `dt-bindings: power: …`, `pmdomain: mediatek: Add MT6789 power domains` | The SoC power domains, from linux-mediatek `a2a96be99f1b` with fixes. | MT6789 tree (W3). |
| `dt-bindings: watchdog: mediatek,mtk-wdt: Add MT6789`, `watchdog: mtk_wdt: …`, `arm64: dts: mediatek: mt6789: Make the TOPRGU a reset controller` | The CONN MCU reset. | linux-watchdog, MT6789 tree (W3). |
| `arm64: dts: … mt8781-zinwa-q25` (CONN MCU reset, GPU supplies, bootloader display, VBIF28, UFS VCC, modem rails) | Owners for what the bootloader leaves on, so the board boots without `pd_ignore_unused` and `regulator_ignore_unused`. | ellyq's DTS (W4). |
| `soc: mediatek: mtk-mutex: Defer until the mutex device has probed` | From linux-mediatek `3e6c84ec8051`. | linux-mediatek (W5). |
| `clk: mediatek: mt6789: Park the GPU mux during MFGPLL rate changes` | GPU DVFS. | MT6789 tree (W6). |
| `drm/mediatek: mtk_dsi: Stop the engine…`, `drm/mediatek: dsi: Register DSI host after…`, `drm/mediatek: mtk_dsi: Run the link at the peripheral's HS rate` | Taking over the DSI the bootloader left running, at the panel's 652 Mbit/s. | linux-mediatek (W5). |
| `drm/mediatek: Add the MT6789 DSI to the DDP components`, `drm/mediatek: Remove conflicting framebuffers` | mediatek-drm binds the DSI and takes over from simpledrm. | linux-mediatek (W5). |
| `dt-bindings: vendor-prefixes: Add Zinwa`, `dt-bindings: regulator: ti,tps65132: Add OCS OCP2131`, `dt-bindings: display: panel: …`, `drm/panel: Add Zinwa Q20 HD720 panel driver`, `arm64: dts: … Describe the panel bias supply` | The panel and its bias supply. | dri-devel, linux-regulator, devicetree (W5). |
| `dt-bindings: iio: light: Add TYHX HX32062SE`, `iio: light: Add TYHX HX32062SE …`, `arm64: dts: … Set the proximity near level` | Light and proximity. | linux-iio (W13). |
| `dt-bindings: input: Add Zinwa Q25 keyboard`, `Input: add driver for BBQ10/BBQ20 I2C keyboards`, `arm64: dts: … Describe the keyboard` | The keyboard and its light. | linux-input (W12). |
| `ASoC: dt-bindings: awinic,aw87390: Add Orient Chip OCA72390`, `ASoC: codecs: aw87390: …`, `arm64: dts: … Use the aw87390 binding` | The speaker amplifier. | linux-sound (W11). |
| `power: supply: core: Fix supplied_from…`, `dt-bindings: … MT6358 fuel gauge`, `mfd: mt6397: Add the MT6358 fuel gauge`, `power: supply: Add MediaTek MT6358 fuel gauge driver`, `arm64: dts: … Use the PMIC fuel gauge` | The battery gauge. | linux-pm, linux-mfd (W9). |
| `dt-bindings: mfd: … MT6358 clock buffers`, `mfd: mt6397: Add the MT6358 clock buffers`, `clk: Add MediaTek MT6358 clock buffer driver`, `dt-bindings: net: nfc: st,st-nci: Add ST21NFCD`, `nfc: st-nci: …`, `arm64: dts: … Describe the NFC controller` | NFC with the PMIC's XO_NFC clock. | linux-clk, linux-mfd, netdev. |
| `nfc: nci: Complete NFCEE discovery after its last notification` | A late NFCEE_DISCOVER_NTF completed an unrelated request. | netdev. |
| `nfc: nci: Add a raw device for userspace NCI stacks` | `/dev/nciN` hands the controller to Android's NFC stack through Deckard's NFC HAL; the driver keeps power, clock and framing. | netdev (RFC). |
| `arm64: dts: … Swap the menu and end keys` | The red end key reports 0x12 and the menu key 0x11; mapped the other way round, end went home in a call. | With the keyboard DT (linux-input). |
| `drm/panel: zinwa-q20-hd720: Turn the display off when the backlight is blanked` | The bias brightness has no off, so a call blanked at the ear stayed lit. | With the panel driver (dri-devel). |
| `dt-bindings: mmc: mtk-sd: Add MT6789`, `arm64: dts: … Enable the microSD slot` | The microSD slot. | linux-mmc, MT6789 tree. |
| `power: supply: bq256xx: Register the OTG VBUS regulator`, `usb: musb: mediatek: Hold an OTG port awake while it has a role`, `usb: typec: tcpci: Add the Unisemipower UPM7610 driver`, `i2c: mediatek: Take only the controller's own vbus-supply`, `usb: typec: tcpm: Act on a partner already attached after a port reset`, `arm64: dts: … Describe the USB-C port`, with their bindings | USB-C roles and OTG host from the port controller. | linux-pm, linux-usb, linux-i2c, devicetree. |
| `dt-bindings: usb: mediatek,musb: Add role-switch-default-mode and power-supplies`, `usb: musb: mediatek: Take the default role on VBUS without a Type-C attach`, `arm64: dts: … Be a USB device on a legacy cable` | A USB-A to USB-C cable brings VBUS but no Rp: the port is a device while the charger reports VBUS. | linux-usb, devicetree. |
| `scsi: ufs: mediatek: Power the M-PHY through its guarded helper` | The setup_clocks hook powered the M-PHY without its on/off tracking, so the PHY's count drifted and its clocks, ufs_ck and MSDCPLL with them, stayed on: the SoC never reached 26 MHz-off idle. | linux-scsi (fix for "Support performance boosting"). |
| `clk: mediatek: mt6789: Keep the SCP clock on` | The SCP's clock stays on without `clk_ignore_unused`. | MT6789 tree (W4). |
| `dt-bindings: rng: mtk-rng: …`, `hwrng: mtk - add support for hw access via SMCC` | Backports of torvalds `7e04a638dee0`, `20f43e30b3f5`, `066d65adf83d`. | Drop when the base passes v7.4. |
| `dt-bindings: rng: mtk-rng: Add MT6789`, `hwrng: mtk - Add MT6789 support`, `arm64: dts: mediatek: mt6789: Add the RNG` | The TRNG through the TF-A's SiP call: `/dev/hwrng` for Android's prng_seeder and the kernel's entropy. | linux-crypto, devicetree, MT6789 tree. |
| `arm64: dts: … Describe the status LED` | The RGB status LED on GPIO46/48/49 as `red:status`, `green:status`, `blue:status` gpio-leds; on/off only, no PWM on those pins. | ellyq's DTS, then devicetree. |
| `arm64: dts: … Keep crash logs in ramoops` | ramoops in the preloader's pstore block (0x48090000, 896 KiB, as the stock kernel had it), so a panic or hang leaves its log for the next boot. | ellyq's DTS, then devicetree. |
| `dt-bindings: thermal: mediatek: Add MT6789 LVTS`, `thermal/drivers/mediatek/lvts: …` (timing, RC count, MT6789), `dt-bindings: nvmem: … efuse`, `dt-bindings: iio: adc: … auxadc`, `arm64: dts: mediatek: mt6789: …` (efuse, LVTS, thermal zones, AUXADC), `arm64: dts: … Add the board NTC thermal zones` | Die and board temperatures, CPU/GPU throttling and the critical trip; [THERMAL.md](THERMAL.md). | linux-pm, devicetree, MT6789 tree (W17); supersedes `mt6789-next` `609b2c598786`. |
| `dt-bindings: soc: mediatek: dvfsrc: Add MT6789`, `soc: mediatek: mtk-dvfsrc: Add support for MT6789`, `arm64: dts: mediatek: mt6789: Add the DVFSRC` | The DVFSRC with its VCORE and VSCP regulators and the EMI interconnect: DRAM and VCORE leave the top operating point (VCORE 550 mV idle, was 725 mV). | linux-mediatek, devicetree, MT6789 tree. |
| `soc: mediatek: mtk-dvfsrc: Give the MT6893 its bandwidth conversion`, `interconnect: mediatek: emi: Start each aggregation from zero`, `soc: mediatek: mtk-dvfsrc: Check the DRAM type against the OPP tables` | Upstream bugs: a NULL bandwidth conversion on the MT6893, an EMI node with no requests resending its INT_MAX boot floor after sync state (DRAM pinned at the top), and an unchecked DRAM type indexing the OPP tables. | linux-mediatek, linux-pm (interconnect); upstream candidates. |
| `dt-bindings: display: mediatek: ovl: Add interconnects`, `drm/mediatek: ovl: Request the scanout bandwidth from the interconnect`, `dt-bindings: gpu: mali-bifrost: Add interconnects`, `arm64: dts: mediatek: mt6789: Give the display its memory path`, `… Scale the GPU's bandwidth with its frequency` | The first DVFSRC bandwidth consumers: the OVL requests its scanout as HRT bandwidth while it runs; the GPU's OPPs carry opp-peak-kBps (4 B/clk), which the OPP core requests as devfreq moves, with the lowest OPP as the suspend one. | dri-devel, devicetree, MT6789 tree. |

The release is `7.0.0-q25`; `CONFIG_MODULE_UNLOAD` is on and every configured
module is built and shipped by the kernel package. The same build compiles
the Q25's out-of-tree modules (`packaging/packages/linux-zinwa-q25/modules`)
against the tree and ships them as `q25-kernel-modules`.
