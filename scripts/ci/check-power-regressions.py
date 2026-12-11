#!/usr/bin/env python3
"""check-power-regressions.py [ROOT]: the tree still has what the phones'
battery life was won with.

Fails when a kernel option, a kernel patch or a device rule that a measured
power win depends on is gone, or when anything would start or keep the CPU
in performance. Runs in CI and before every image build (build-image.sh);
scripts/power/power-check measures the result on a phone.
"""
import re
import sys
from pathlib import Path

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parents[2])
PKG = "packaging/packages/"
Q25_CONFIG = PKG + "linux-zinwa-q25/config-zinwa-q25.aarch64"
JOLLA_CONFIG = PKG + "linux-mt6858/marathon.config"

# config file: [(option line it must have, why)]
CONFIG = {
    Q25_CONFIG: [
        ("CONFIG_NO_HZ_IDLE=y", "the tick stops in idle"),
        ("CONFIG_ARM_PSCI_CPUIDLE_DOMAIN=y", "the cluster and SoC idle states, bus26m among them"),
        ("CONFIG_UCLAMP_TASK=y", "RT tasks don't run a cluster at fmax"),
        ("CONFIG_UCLAMP_TASK_GROUP=y", "the shell's per-slice clamps"),
        ("CONFIG_RCU_NOCB_CPU=y", "lazy RCU needs offloaded callbacks (#283)"),
        ("CONFIG_RCU_NOCB_CPU_DEFAULT_ALL=y", "callbacks offloaded on every CPU (#283)"),
        ("CONFIG_RCU_LAZY=y", "rcu_preempt wakes 0.84/s, not 9.7 (#283)"),
    ],
    JOLLA_CONFIG: [
        ("CONFIG_UCLAMP_TASK=y", "RT tasks don't run a cluster at fmax (#279)"),
        ("CONFIG_UCLAMP_TASK_GROUP=y", "the shell's per-slice clamps (#279)"),
    ],
}

# Options no power-tested kernel may have.
FORBIDDEN_CONFIG = {
    Q25_CONFIG: ["CONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE=y"],
    JOLLA_CONFIG: ["CONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE=y"],
}

# kernel package: [(patch file name without its number, why)]
PATCHES = {
    PKG + "linux-zinwa-q25": [
        ("scsi-ufs-mediatek-Power-the-M-PHY-through-its-guarde",
         "without it MSDCPLL stays on and bus26m is never entered (43 mA idle, not 24.5)"),
    ],
    PKG + "linux-mt6858": [
        ("power-supply-mt6720-battery-Read-the-ADCs-once-per-b",
         "UPower's polls go back to ~35 PMIC I2C transfers each (#279)"),
        ("pmdomain-mediatek-mtk-mfg-Keep-the-CPUs-awake-while-",
         "the GPUEB stalls in system idle and the GPU's runtime PM resets the phone"),
    ],
}

# device package: [(file, line it must have, why)]; the APKBUILD must also
# list the file in source and install it.
DEVICE_FILES = {
    PKG + "device-jolla-jp2601-marathon": [
        ("61-jp2601-gpu.rules",
         r'SUBSYSTEM=="devfreq".*KERNEL=="13000000\.gpu".*ATTR\{timer\}="deferrable"',
         "the GPU's 50 ms devfreq poll wakes idle CPUs again (#279)"),
        ("jp2601-power.sysctl",
         r"^kernel\.sched_util_clamp_min_rt_default\s*=\s*0\s*$",
         "RT tasks run a cluster at fmax again (#279)"),
    ],
}

# Source files whose code keeps performance a hold, never a boot default.
PROFILE_CODE = [
    ("crates/marathon-power-profiles/src/main.rs", r"fn a_boot_never_starts_in_performance\(",
     "the test that a boot never starts in performance (#278)"),
    ("packaging/packages/marathon-base-config/APKBUILD",
     r"(?m)^-kernel\.sched_util_clamp_min_rt_default = 0$",
     "the RT tasks' clamp default of 0 (without it each RT wakeup runs a cluster at fmax)"),
    ("crates/marathon-shell-native/src/power.rs", r'"HoldProfile"',
     "the shell's charger boost as a hold that ends with the shell (#278)"),
]

PERFORMANCE_GOVERNOR = re.compile(r"scaling_governor.*\bperformance\b|\bperformance\b.*scaling_governor")


def text(rel):
    path = ROOT / rel
    return path.read_text(errors="replace") if path.is_file() else None


def source_list(apkbuild):
    m = re.search(r'^source="(.*?)"', apkbuild, re.S | re.M)
    return m.group(1).split() if m else []


def check():
    errors = []

    for rel, rules in CONFIG.items():
        lines = set((text(rel) or "").splitlines())
        if not lines:
            errors.append(f"{rel}: missing")
            continue
        errors += [f"{rel}: needs {opt}: {why}" for opt, why in rules if opt not in lines]
        errors += [f"{rel}: has {opt}: the CPU boots pinned at its top clock"
                   for opt in FORBIDDEN_CONFIG.get(rel, []) if opt in lines]

    for pkg, rules in PATCHES.items():
        sources = source_list(text(pkg + "/APKBUILD") or "")
        for name, why in rules:
            pattern = re.compile(rf"\d{{4}}-{re.escape(name)}\.patch")
            listed = [s for s in sources if pattern.fullmatch(s)]
            if not listed:
                errors.append(f"{pkg}/APKBUILD: no *-{name}.patch in source: {why}")
            elif not (ROOT / pkg / listed[0]).is_file():
                errors.append(f"{pkg}/{listed[0]}: listed in source but missing")

    for pkg, rules in DEVICE_FILES.items():
        apkbuild = text(pkg + "/APKBUILD") or ""
        for name, line, why in rules:
            body = text(f"{pkg}/{name}")
            if body is None or not re.search(line, body, re.M):
                errors.append(f"{pkg}/{name}: no line like {line}: {why}")
            if name not in source_list(apkbuild) or f'$srcdir/{name}"' not in apkbuild:
                errors.append(f"{pkg}/APKBUILD: does not list and install {name}: {why}")

    for rel, pattern, what in PROFILE_CODE:
        if not re.search(pattern, text(rel) or ""):
            errors.append(f"{rel}: lost {what}")

    for toml in sorted([*ROOT.glob("devices/*/*/device.toml"), *ROOT.glob("socs/*.toml")]):
        if re.search(r'^cpu_governor\s*=\s*"performance"', toml.read_text(), re.M):
            errors.append(f"{toml.relative_to(ROOT)}: cpu_governor = \"performance\" at boot")

    for path in sorted((ROOT / "packaging/packages").rglob("*")):
        parts = path.relative_to(ROOT).parts
        # abuild's src/ and pkg/ hold a local build's kernel tree.
        if not path.is_file() or path.suffix == ".patch" or parts[3:4] in (("src",), ("pkg",)):
            continue
        try:
            body = path.read_text()
        except UnicodeDecodeError:
            continue
        for n, line in enumerate(body.splitlines(), 1):
            if PERFORMANCE_GOVERNOR.search(line) and not line.lstrip().startswith("#"):
                errors.append(f"{path.relative_to(ROOT)}:{n}: sets the performance governor")

    return errors


def main():
    errors = check()
    for e in errors:
        print(f"power regression: {e}", file=sys.stderr)
    if errors:
        print("Restore it, or change the rule in scripts/ci/check-power-regressions.py "
              "with the measurement that shows it no longer matters.", file=sys.stderr)
        return 1
    print("power regressions: none")
    return 0


if __name__ == "__main__":
    sys.exit(main())
