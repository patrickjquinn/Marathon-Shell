# Porting Marathon to a new device

A new port is one manifest and a device package holding its hardware.
Everything else comes from the layers below it, chosen by what the manifest
says the device is and has, so a fix there reaches every device at once.
The full checklist is in [DEVICE_OVERLAYS.md](DEVICE_OVERLAYS.md).

## Start one

```sh
tools/devices/devices.py new-port <vendor>/<codename>
```

This writes `devices/<vendor>/<codename>/device.toml` and
`packaging/packages/device-<vendor>-<codename>-marathon/APKBUILD`. Fill in
the `FILL` lines, then put the hardware in the device package: session,
drivers, firmware, mixer and board quirks. `devices.py check` then tells
you what still disagrees.

## The manifest is the source

- **`class`**: `phone`, `handheld`, `sbc` or `sim`.
- **`[capabilities]`**: what the device has and takes. Defaults come from
  its SoC's `socs/<soc>.toml`, and the device's own keys win. Every key is
  declared. A `false` one carries a comment saying why not yet; it is never
  left out.

| Key | Means | What follows from it |
|---|---|---|
| `carrier` | the root is a file on a userdata carrier | must match `[boot.carrier]` |
| `luks` | encrypted `/home`, PIN at boot | `marathon-carrier`; needs `carrier` |
| `boot_counting` | a new root boots counted and falls back | a carrier device must have it |
| `ota` | `generic`, `carrier`, `q25` or `pi` | `packaging/ota/.../sysupdate.d` (`devices.py ota`) |
| `plymouth` | Plymouth draws the splash | the splash's kernel arguments |
| `splash` | `animated`, or `static-eink` | `plymouth.splash=marathon-epaper` for `static-eink` |
| `eink` | e-paper panel | must match `profile.display_technology`; takes `static-eink` |
| `deckard` | Android apps | `marathon-android` and Android's images |
| `nfc` | NFC | `neard` |
| `modem`, `gnss`, `camera`, `keyboard`, `trackpad` | the hardware works | declared for every device |

## The layers

| Layer | Package | Taken when | Brings |
|---|---|---|---|
| Base | `postmarketos-ui-marathon`, `marathon-base-config` | always | the shell and its apps, NetworkManager, ModemManager, PipeWire, BlueZ; scheduler, I/O, cgroup, zram and governor policy; logind's key policy; the default-deny firewall and hardening sysctls; Plymouth with Marathon's themes and its hand-over to the shell |
| Class | `marathon-phone` | `class = "phone"` | USB networking from the phone's own port |
| Capability | `marathon-android` | `deckard` | Deckard and Android's images |
| Capability | `marathon-carrier` | `luks` | the encrypted `/home`, root growth, the over-the-air root install and its boot counting |
| Device | `device-<id>-marathon` | the device | hardware only |

`devices.py overlay <id>` prints the `depends=` the device's package starts
with: its base device package, its class's layer and its capabilities'
packages. `build-image.sh` builds those layers from `devices.py caps
<target>`, and takes the update templates from `devices.py ota <target>`.

## What CI checks

`tools/devices/devices.py layers` runs in CI and as part of `devices.py
check`. It fails when:

- a capability is undeclared, or disagrees with the boot path or panel;
- the device package misses what its class or capabilities name;
- it takes a layer or capability package its manifest doesn't ask for;
- it depends on something the base already brings;
- its `kernel-cmdline.conf` lacks the splash arguments its capabilities
  name (`console=tty0 loglevel=3 systemd.show_status=false
  vt.global_cursor_default=0 splash`, plus `plymouth.splash=marathon-epaper`
  for `static-eink`).
