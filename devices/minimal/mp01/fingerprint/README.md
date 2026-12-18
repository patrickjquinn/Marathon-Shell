# MP01 fingerprint: capture tool, offline bench and runbook

The side key's FocalTech FT9392 (40 x 196) runs under libfprint's
`focaltech_ft93xx` driver (`packaging/packages/libfprint`, patch 0011),
which matches with goodixmilan's matcher at 196 x 36. Its kernel side is
`linux-minimal-mp01` r22 (`mp01-0056`..`0058`: binding, spidev id, the
sensor on a bit-banged bus); its system side is
`device-minimal-mp01-marathon` (modules, fprintd drop-ins, the print store
on the encrypted home).

| File | What |
|---|---|
| `ft93xx-capture.c` | Captures touches through the driver's own sensor code and saves the raw frames, their no-finger backgrounds and the ridge images |
| `strip-bench.c` | Scores probes against templates with the driver's normaliser and matcher |
| `make-prints.py` | Synthetic touches from public prints: crops turned and placed as on a side key, as FT9392 raw frames over real no-finger frames, or as ridge images |
| `captures-to-bench.py` | ft93xx-capture's touches as bench records |
| `rates.py` | FRR and FAR from the bench's scores |
| `build.sh` | Builds the capture tool and the bench against a patched libfprint tree |
| `linenames.c` | Test shim for r21 kernels, whose devicetree names no GPIO lines: names GPIO8 `FP_INT` and GPIO10 `FP_RST_N` as r22 does |

Captured frames are biometric data. They live on the host under
`~/q25-build/fp-PRIVATE-biometric-do-not-commit/`, never in this
repository, and only the phone's owner's own fingers are ever captured.
Public prints for the bench come from research databases under their
terms (FVC2002 DB1/DB3 set B was used); the bench never needs anyone's
real touches but the owner's.

## Building

```sh
# a libfprint tree with the series applied
tar xf libfprint-v1.94.9.tar.gz && cd libfprint-v1.94.9
for p in ../packaging/packages/libfprint/0*.patch; do patch -p1 < "$p"; done
# the bench, on the host
devices/minimal/mp01/fingerprint/build.sh libfprint-v1.94.9 out bench
# the capture tool, for the phone: in an Alpine aarch64 container with
# gcc, musl-dev and glib-dev
devices/minimal/mp01/fingerprint/build.sh libfprint-v1.94.9 out capture
```

## Runbook: capturing touches

The phone is on USB at 172.16.42.1. Only the side key is touched; every
step below runs over ssh.

```sh
ssh root@172.16.42.1
```

1. Make sure the sensor's bus is up: `ls /sys/class/spidev/*/device/of_node/compatible`
   and `cat` it; one node must read `focaltech,ft9392`.
   - On r22 the devicetree describes it and `mp01-fprint.conf` loads the
     modules at boot.
   - On r21 after a reboot, load the test overlay again (nothing else on
     the phone changes):
     ```sh
     cd /root/fp-test
     insmod spi-bitbang.ko && insmod spi-gpio.ko && insmod spidev.ko
     insmod dtovl.ko path=/root/fp-test/fp-node.dtbo
     ```
2. Stop fprintd, which holds the sensor while anything has it claimed:
   `systemctl stop fprintd`.
3. Capture. On r21 the devicetree has no GPIO line names, so preload the
   shim that names GPIO8 `FP_INT` and GPIO10 `FP_RST_N` as r22 does; on
   r22 leave `LD_PRELOAD` out.
   ```sh
   D=/root/ft93xx-captures/$(date +%Y%m%d-%H%M)
   LD_PRELOAD=/usr/local/lib/ft93xx-linenames.so /root/ft93xx-test/ft93xx-capture "$D" 40 60
   ```
   It opens and calibrates the sensor (about a second), then for each of
   the 40 touches prints `touch N of 40: touch the side key ...`, waits
   up to 60 s for finger detection, saves the frame, two more frames of
   the finger and the no-finger frame it was taken against, prints the
   contact share, and says `lift your thumb`. A prompt that times out is
   logged and skipped. Ask for touches in four sets of ten: the thumb as
   you unlock; slid towards the top of the key; towards the bottom; turned
   20-30 degrees.
4. Bring them to the host and off the phone:
   ```sh
   P=~/q25-build/fp-PRIVATE-biometric-do-not-commit/mp01-captures
   mkdir -p "$P" && scp -r root@172.16.42.1:"$D" "$P"/
   ssh root@172.16.42.1 rm -r "$D"
   ```
5. `systemctl start fprintd` on the phone.

## Tuning on the captures

```sh
B=out/strip-bench
# synthetic other fingers over the phone's own no-finger frames (a
# directory of nothing but no-finger *.u16, e.g. a capture's touch-*-bg.u16)
make-prints.py raw FVC_DIR NOFINGER_DIR synth
captures-to-bench.py "$P/<date>" owner --enrol 20
cat synth.bin owner.bin > all.bin; cat synth.labels owner.labels > all.labels
$B raw all.bin all.labels > scores.txt
rates.py scores.txt
```

The owner's probes give the FRR; the synthetic fingers against the
owner's template, and the owner's probes against theirs, give the FAR.
`MATCH_THRESHOLD` in `focaltech_ft93xx.c` is then set from the FAR the
lock screen needs, and the contact level (`CONTACT_LEVEL`,
`ft93xx-image.c`) from the real frames' skin signal, which the synthetic
frames only guess at.
