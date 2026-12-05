# Q25 thermal: LVTS die sensors, zones and board NTCs

Patches 0172–0182 of `packaging/packages/linux-zinwa-q25` give the MT6789
(MT8781) kernel die and board temperatures and let it throttle. Before them
the phone had no thermal zone, no cooling device and no hwmon temperature,
and nothing in the kernel saw heat.

Everything except 0182 is SoC-common: the MP01 (same SoC) gets the LVTS
sensors, zones and trips from `mt6789.dtsi` unchanged, and its stock tree has
the same two board NTCs and table as 0182.

| Patch | What |
|---|---|
| 0172 | `mediatek,mt6789-lvts` binding, sensor indexes `MT6789_*` |
| 0173 | LVTS timing (period unit, intervals) per SoC instead of fixed |
| 0174 | LVTS calibration scaled by a per-controller fused RC count |
| 0175 | MT6789 driver data |
| 0176, 0180 | `mediatek,mt6789-efuse`, `mediatek,mt6789-auxadc` bindings |
| 0177 | efuse node with the LVTS calibration cell |
| 0178 | LVTS node |
| 0179 | thirteen thermal zones, trips, CPU and GPU cooling, CPU `#cooling-cells` |
| 0181 | SoC AUXADC node |
| 0182 | Q25 board: `ap-ntc` and `ltepa-ntc` zones |

Config: `MTK_THERMAL`, `MTK_LVTS_THERMAL`, `CPU_THERMAL`
(`CPU_FREQ_THERMAL`, which selects `SCHED_HW_PRESSURE`) and
`DEVFREQ_THERMAL` built in; `MEDIATEK_MT6577_AUXADC` and
`GENERIC_ADC_THERMAL` as modules.

## Sources

- Stock device trees: the Q25's (`~/zinwa-q25-port/dumps/base-vendor.dts`)
  and the MP01 factory dump (`~/q25-build/mp01-inventory/dt/base0.dts`). Their
  thermal sections are identical apart from phandles: `lvts@1100B000`
  (`mediatek,mt6789-lvts`, SPI 201, `ifrao_therm`, infracfg_ao reset 0),
  fourteen zones on it, two `generic-adc-thermal` NTCs on SoC AUXADC
  channels 0 and 1, and the PMIC temperatures.
- MediaTek's driver, `drivers/thermal/mediatek/soc_temp_lvts.c` in
  github.com/minimalcompany/mp01-kernel: the MT6789 controller table
  (`mt6789_tc_settings`), calibration layout (`mt6789_efuse_to_cal_data`),
  the v5 device initialisation and the software RC calibration
  (`device_read_count_rc_n_v5`, `set_calibration_data_v4`).
- Mainline `drivers/thermal/mediatek/lvts_thermal.c` (7.0): MT7987/7988,
  MT8186, MT8188, MT8192, MT8195, MT8196. None is MT6789; the MT8195 has the
  same coefficient and register layout, the MT8186 (same generation) a
  different coefficient and efuse packing.
- Denys Vitali's DC-1 port (github.com/denysvitali/dc-1-linux-kernel, branch
  `jagar`, commits `c0ebc2919bdb`, `224acd38195b`; docs in
  github.com/denysvitali/dc-1-pmos `docs/hw/thermal.md`). It read the efuse of
  an MT6789 and found the calibration block at 0x1a4, not where the stock
  tree points; it runs LVTS with the fused RC counts and checked its trips on
  hardware.
- Arseniy Velikanov's linux-mediatek `mt6789-next` (`609b2c598786`,
  `f07eeb26994a`): an earlier MT6789 LVTS that uses the stock cell offsets,
  forces the default calibration (`gt = 0`) and names only ten sensors. 0175
  supersedes it.
- denysvitali/dc-1-linux-kernel `master` is plain upstream: no MT8781 thermal.

## Sensors

One controller at 0x1100b000, four sensing controllers, thirteen sensors.
Names follow the stock zones (whose ids are the sensor index plus one; its id
0 is the maximum of all).

| Index | Controller | Sensor | Stock zone | Zone here |
|---|---|---|---|---|
| 0–3 | 0 (0x000) | TS1_0..3 | `cpu_little1..4` | `cpu-little0..3` |
| 4–7 | 1 (0x100) | TS2_0..3 | `cpu_big1..4` | `cpu-big0..3` |
| 8 | 2 (0x200) | TS3_0 | `gpu2` | `gpu0` |
| 9 | 2 | TS3_1 | `gpu1` | `gpu1` |
| 10, 11 | 2 | TS3_2, TS3_3 | `soc1`, `soc2` | `soc0`, `soc1` |
| 12 | 3 (0x300) | TS4_0 | `md` | `md` |

Conversion is the MT8195's: T = (raw × −250460 >> 14) + golden × 500 +
250460 m°C, identical to the stock `lvts_raw_to_temp_v1`.

## Calibration

The efuse block is twelve words at 0x11c10000 + 0x1a4 (`lvts-calib@1a4`,
48 bytes):

| Bytes | Content |
|---|---|
| 0–3 | golden temperature, bits 31:24 (60 on the DC-1's part) |
| 4–29 | thirteen 16-bit sensor counts `count_r`, in sensor order (~35000) |
| 32–47 | 24-bit RC count `count_rc` of controllers 0–3 (~2750) |

The stock tree's cells (0x1b4 + 0x2f8) are offsets into the `devinfo` copy of
the efuse that LK passes in `/chosen`, not efuse addresses; the stock kernel
never parses them anyway, because LK initialises LVTS and the kernel keeps
that state (`lvts_lk_init_check`). Our boot chain (LK → U-Boot → EFI) does
not pass `devinfo` on, so the kernel reads the efuse itself.

The MT6789 sensors run with software RC calibration. The stock driver
measures each sensor's RC count at boot and writes EDATA = (count_rc_now ×
count_r) >> 14, falling back to the fused `count_rc` whenever the measurement
is zero or more than 6.1 % off. 0174/0175 always use the fused value, that
fallback, and leave the device in the state the stock driver leaves it in
(manual RCK, no sensor selected for RC counting, low-power single mode, after
the same analog set-up writes). The DC-1 runs exactly this on hardware.

Uncertainty, stated plainly:

- The measured RC count can differ from the fused one by up to 6.1 % before
  the stock driver would distrust it; EDATA scales with it, and 1 % of EDATA
  is about 2.5 °C. In practice the drift should be far smaller, but nothing
  here has measured it on a Q25.
- If the golden temperature byte is 0, or a controller's RC count is 0, that
  controller falls back to the default calibration: 5874 (35000 scaled by
  2750) with a golden temperature of 50. Readings may then be several degrees
  off. `dmesg` says `fake golden temp=50` in that case.
- The 0x1a4 offset comes from one MT6789 (the DC-1's). The Q25 is the same
  die, so the layout should match; the first boot proves it (below).

Controllers sample at the stock 118 µs period unit (12 × 256 cycles of
26 MHz) with one unit between rounds, samples and sensors (0173, 0175).

## Trips and cooling

| Zones | Passive (throttle) | Hot | Critical | Cooling at the passive trip |
|---|---|---|---|---|
| `cpu-little0..3` | 85 °C | 105 °C | 113.5 °C | cpufreq-hw domain 0 (CPU0–5) |
| `cpu-big0..3` | 85 °C | 105 °C | 113.5 °C | cpufreq-hw domain 1 (CPU6–7) |
| `gpu0`, `gpu1` | 85 °C | 105 °C | 113.5 °C | Panfrost devfreq |
| `soc0`, `soc1` | 85 °C | 105 °C | 113.5 °C | both CPU domains and the GPU |
| `md` | — | 105 °C | 113.5 °C | — |
| `ap-ntc`, `ltepa-ntc` | — | — | — | — (report only) |

All hysteresis 2 °C. Governor: `step_wise` (the configured default).

- Critical 113.5 °C is the stock value (its `soc_max` critical trip and the
  hardware reboot threshold its driver programs). It is not set lower.
  Reaching it powers the phone off in an orderly way.
- Passive 85 °C on the GPU is the stock value (`gpu2`, the only stock trip with
  a cooling map). The stock CPU policy lives in MediaTek's thermal daemon, so
  the CPU and SoC passive trips take the MT8186's 85 °C; the hot trip only
  notifies.
- Polling: every LVTS zone polls every 2 s as a backstop to the LVTS
  threshold interrupt. The thermal core rounds delays above one second to
  whole seconds, so all thirteen zones are read in the same wakeup. A
  throttling zone polls every 150 ms. The NTC zones do not poll.

## Board NTCs (0182)

`ap-ntc` (AUXADC channel 0, by the AP) and `ltepa-ntc` (channel 1, by the LTE
PA) are `generic-adc-thermal` sensors with the stock lookup table: an NTC
divider from 1.8 V read in millivolts (900 mV at 25 °C), which matches what the
mainline AUXADC driver reports (raw × 1500 / 4096). Mainline skips the stock
AUXADC's efuse gain/offset correction; the error is small (about 0.5 °C at
25 °C, 1–2 °C near 80 °C for a 20-count offset). No trips: the stock tree has
none on them.

## Battery temperature: not done

The gauge (`mt6358-gauge`, 0064–0067) reports no `POWER_SUPPLY_PROP_TEMP`,
and this series does not add it. The battery NTC sits on the PMIC's BATON pin,
which `mt6359-auxadc` already exposes (`MT6358_AUXADC_BAT_TEMP`, the
`batt_temp` channel, voltage × 2). Converting it needs the BATON pull-up and
the pack's NTC curve. The stock tree only gives `RBAT_PULL_UP_VOLT` = 2800 mV;
the pull-up resistance (MediaTek's default is 24 kΩ) and the NTC type are
compiled into the stock gauge and are not confirmed for the Q25 pack. A table
built on guesses could read 10 °C off, and a battery temperature is what
charging policy would act on. The way forward:

1. On the phone, read `batt_temp` (`/sys/bus/iio/devices/iio:device*/
   in_temp2_input` on the MT6366 AUXADC) at a known room temperature, then
   with the phone in a fridge and warm, next to `ap-ntc`.
2. Fit the pull-up and the NTC B value to those points, then describe the
   battery NTC as a `generic-adc-thermal` zone, or give the gauge an
   `io-channels` battery-temperature channel and report `PROP_TEMP` from it
   (a binding change to `mediatek,mt6358-gauge`).

## Not covered

- Hardware thermal reset. The stock driver arms the LVTS stage-3 reboot at
  113.5 °C, and it expects LK to have set LVTS up already
  (`lvts_lk_init_check`), so whatever LK programs may still be live today,
  with no LVTS driver touching the controller (patch 0098 keeps its clock
  on). The LVTS driver resets the controller at probe, which clears any such
  setting, and mainline deliberately does not program stage 3. Protection is
  then the kernel's critical trip, which needs a running kernel. Re-arming
  PROTTC needs the TOPRGU thermal-reset path understood first.
- The PMIC buck temperatures (`mt6366_temp`, stock `pmic_temp.c` with efuse
  calibration) and the CONNSYS zone (vendor WMT) have no mainline driver.
- Measured RC calibration (the stock driver's boot-time RCK) is not
  implemented; see Calibration.

## What is verified

- Every patch applies in order, without fuzz, on `978b8b67` + 0001–0171.
- `lvts_thermal.o` builds with clang and W=1 without a warning after 0173,
  0174 and 0175 each; `mtk-efuse.o`, `mt6577_auxadc.o` and
  `thermal-generic-adc.o` build with the new config.
- `mt8781-zinwa-q25.dtb` and `mt6789-motorola-vicky.dtb` build; the Q25 DTB
  carries the thirteen LVTS zones and the two NTC zones.
- `dt-validate` (dtschema 2026.9, schemas of this tree) reports nothing on
  the efuse, LVTS, AUXADC, NTC, CPU and thermal-zone nodes of either DTB
  (a planted bad property in those nodes is reported, so they are checked);
  `dt-doc-validate` and yamllint pass on the three changed bindings.
- `checkpatch --strict`: clean apart from the From/Signed-off-by name
  spelling the whole series uses.
- Q25 phone 1, one-shot boots on 2026-12-05 (linux-zinwa-q25 r80 series):
  LVTS probes with `golden temp=60`; all thirteen die zones and both NTC
  zones read, the die zones within 2 °C of each other (25-26 °C after a
  cold start, 33-35 °C after a run of reboots) and `ap-ntc`/`ltepa-ntc`
  3-4 °C under them; cooling devices `cpufreq-cpu0`, `cpufreq-cpu6` and
  `devfreq-13000000.gpu`; no critical trip. Checks 4-7 below (load,
  throttling, interrupt, a day of use) are still open.
- Nothing has run on an MP01.

## Checks after flashing

Boot it with a one-shot (misc) boot first: if the readings are wrong enough to
hit 113.5 °C the phone powers itself off during boot, and the next boot must
come back to the known-good kernel.

1. Probe and calibration:
   `dmesg | grep -i -e lvts -e thermal -e golden`. Expect `golden temp=60`
   (or another value from 1 to 61), not `fake golden temp=50`, and no
   `Failed to initialize the lvts domain` or `Failed to connect`.
2. Zones present: `ls /sys/class/thermal/`; thirteen LVTS zones plus
   `ap-ntc-thermal` and `ltepa-ntc-thermal`, and cooling devices for both
   CPU policies and, once Panfrost loads, the GPU:
   `grep . /sys/class/thermal/cooling_device*/type`.
3. Plausible at idle: `paste <(cat /sys/class/thermal/thermal_zone*/type)
   <(cat /sys/class/thermal/thermal_zone*/temp)`. At idle after a few minutes
   the die sensors should read within about 5 °C of each other and some
   degrees above `ap-ntc`; `ap-ntc` should be within a few degrees of room
   temperature with the phone idle off the charger. Any die zone below room
   temperature or above 70 °C at idle means the calibration is wrong.
4. Under load: run a CPU load (all cores) and watch the A55/A76 zones rise
   together with load, the A76 zones fastest, and fall back once it stops.
   `hwmon` mirrors the zones (`sensors`).
5. Throttling engages: device-tree trips are writable in 7.0, so lower one
   zone's passive trip for the test (as root, `echo 45000 >
   /sys/class/thermal/thermal_zoneN/trip_point_0_temp` on a `cpu-big`
   zone), load the A76 cores and check its cooling device's `cur_state`
   rising and `cpufreq/policy6/scaling_cur_freq` dropping, then recovering
   when the load stops; put the trip back to 85000 (a reboot also restores
   it). A sustained all-core load should also reach the real 85 °C trip.
6. Interrupt: `grep lvts /proc/interrupts` should count up when a zone crosses
   a trip. The 2 s poll covers a missing interrupt, but a dead one should be
   known.
7. No false shutdowns: a day of normal use and a charge from low with no
   `critical temperature reached` in the journal, and no zone reading
   0 or 125+ °C.
