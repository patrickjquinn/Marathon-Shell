#!/usr/bin/env python3
"""check-phone-baseline.py [ROOT]: every phone carries the same Marathon.

A phone is a device whose root boots from a userdata carrier
(devices/*/*/device.toml [boot.carrier]). Fails when a phone's overlay
(device-<id>-marathon):
  - does not depend on marathon-phone, or depends itself on what that
    already brings, which is how a port drifts from the others;
  - has no carrier runtime: marathon-carrier, or its own
    <carrier>-home-crypt.service (the Q25's, from before marathon-carrier);
or when its kernel command line (device-<id>/kernel-cmdline.conf) lacks
the boot splash's arguments, or an e-paper phone's lacks its still splash.
"""
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[2])
PKG = ROOT / "packaging/packages"
CMDLINE = ["console=tty0", "loglevel=3", "systemd.show_status=false", "vt.global_cursor_default=0", "splash"]
EPAPER_CMDLINE = ["plymouth.splash=marathon-epaper"]


def apkbuild_var(path: Path, name: str) -> list[str]:
    out = subprocess.run(["sh", "-c", f'set +u; . "$1" >/dev/null 2>&1; printf "%s\\n" ${name}', "sh", str(path)],
                         capture_output=True, text=True, check=True).stdout
    return [re.split(r"[<>=~]", w, maxsplit=1)[0] for w in out.split()]


def main() -> int:
    errors = []
    baseline = set(apkbuild_var(PKG / "marathon-phone/APKBUILD", "depends"))
    phones = 0
    for manifest in sorted((ROOT / "devices").glob("*/*/device.toml")):
        device = tomllib.loads(manifest.read_text())
        carrier = device.get("boot", {}).get("carrier")
        if not carrier:
            continue
        phones += 1
        dev_id = device["id"]
        overlay = PKG / f"device-{dev_id}-marathon"
        at = f"{dev_id} ({overlay.relative_to(ROOT)})"
        depends = apkbuild_var(overlay / "APKBUILD", "depends")
        if "marathon-phone" not in depends:
            errors.append(f"{at}: does not depend on marathon-phone")
        for pkg in sorted(baseline.intersection(depends)):
            errors.append(f"{at}: depends on {pkg}, which marathon-phone brings")
        if "marathon-carrier" not in depends and not (overlay / f"{carrier['name']}-home-crypt.service").exists():
            errors.append(f"{at}: no carrier runtime (marathon-carrier)")

        cmdline_file = PKG / f"device-{dev_id}/kernel-cmdline.conf"
        args = cmdline_file.read_text().split() if cmdline_file.exists() else []
        want = CMDLINE + (EPAPER_CMDLINE if device.get("profile", {}).get("display_technology") == "epaper" else [])
        for arg in want:
            if arg not in args:
                errors.append(f"{dev_id} ({cmdline_file.relative_to(ROOT)}): kernel command line lacks {arg}")

    for e in errors:
        print(f"FAIL {e}")
    if not phones:
        print("FAIL no phone found (no device.toml has [boot.carrier])")
        return 1
    if errors:
        return 1
    print(f"phone baseline: {phones} phones carry it")
    return 0


if __name__ == "__main__":
    sys.exit(main())
