#!/usr/bin/env python3
"""Marathon device manifests: devices/<vendor>/<codename>/device.toml + socs/<soc>.toml.

  devices.py check              validate the manifests against their schemas,
                                the overlay aports and the shell
  devices.py profile <package>  print the package's device-profile.conf
  devices.py carrier <target>   print the target's carrier.conf, nothing when
                                its root does not boot from a userdata carrier
  devices.py caps <target>      print the target's capabilities as KEY=value
                                lines for build-image.sh (CAP_DECKARD=1, ...)
  devices.py ota <target>       print the target's update templates directory
                                under packaging/ota (sysupdate.d, carrier/...)
  devices.py overlay <id>       print the depends= the device's overlay must
                                have, from its class and capabilities
  devices.py new-port <vendor>/<codename>
                                scaffold a manifest and an overlay aport
  devices.py layers             check each overlay against its class and
                                capabilities (also part of check; no jsonschema)
  devices.py boards <soc>       print <soc>-platform's <soc>-boards: each
                                board's dt_compatible and id

Exit: 0 ok, 1 invalid, 2 could not run.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PACKAGES = Path("packaging/packages")
SHELL_KEYS_SRC = Path("crates/marathon-shell-native/src/device.rs")
SESSION_SRC = PACKAGES / "marathon-shell/marathon-shell-session"
POWER_SRC = Path("crates/marathon-power-profiles/src/main.rs")
WIFI_COUNTRY_SRC = PACKAGES / "marathon-base-config/marathon-wifi-country"
# A SoC's boards that share one root: <soc>-platform picks each one's files
# at boot from its DT compatible (docs/DEVICE_OVERLAYS.md).
BOARD_FILES = "/usr/share/marathon/devices"
SELECTED = "/run/marathon/device"
UNIT_SUFFIXES = (".service", ".socket", ".target", ".path", ".timer", ".mount")


class Tree:
    def __init__(self, root: Path):
        self.root = root
        self.socs = {p.stem: _toml(p) for p in sorted((root / "socs").glob("*.toml"))}
        self.devices = {p.parent.relative_to(root / "devices").as_posix(): _toml(p)
                        for p in sorted((root / "devices").glob("*/*/device.toml"))}
        schema = json.loads((root / "devices/device.schema.json").read_text())
        self.profile_keys = list(schema["$defs"]["profile"]["properties"])

    def profile(self, device: dict) -> dict:
        return {**self.socs.get(device["soc"], {}).get("profile", {}), **device.get("profile", {})}

    def render_profile(self, where: str) -> str:
        device = self.devices[where]
        merged = self.profile(device)
        unknown = sorted(set(merged) - set(self.profile_keys))
        if unknown:
            raise ValueError(f"devices/{where}: unknown profile keys {unknown}")
        lines = [
            f"# Marathon device profile: {device['name']}",
            f"# Generated from devices/{where}/device.toml and socs/{device['soc']}.toml",
            "# by tools/devices/devices.py. Edit the manifests, not this file.",
            "",
            f"DEVICE_ID={device['id']}",
        ]
        lines += [f"{key.upper()}={_conf_value(merged[key])}" for key in self.profile_keys if key in merged]
        return "\n".join(lines) + "\n"

    def render_carrier(self, target: str) -> str:
        found = [(where, d) for where, d in self.devices.items()
                 if d["build"]["target"] == target and "carrier" in d["boot"]]
        if not found:
            return ""
        if len(found) > 1:
            raise KeyError(f"{len(found)} manifests give target {target!r} a carrier")
        where, device = found[0]
        carrier = device["boot"]["carrier"]
        return "\n".join([
            f"# Generated from devices/{where}/device.toml by tools/devices/devices.py.",
            f"CARRIER_NAME={carrier['name']}",
            f"CARRIER_DTB={carrier['dtb']}",
            f"CARRIER_CMDLINE=/usr/lib/kernel-cmdline.d/50-device-{device['id']}.conf",
            *(["CARRIER_BOOT_BEHIND_PIN=1"] if carrier.get("boot_behind_pin") else []),
        ]) + "\n"

    def capabilities(self, device: dict) -> dict:
        return {**self.socs.get(device["soc"], {}).get("capabilities", {}), **device.get("capabilities", {})}

    def target_capabilities(self, target: str) -> dict:
        """The target's capabilities: an image carries every device on it
        (an enclosure's overlay layered on its board's), so a flag is set
        when any of them sets it, and the ota templates must agree."""
        devices = [d for d in self.devices.values() if d["build"]["target"] == target]
        if not devices:
            raise KeyError(f"no manifest builds target {target!r}")
        caps: dict = {}
        for device in devices:
            for key, value in self.capabilities(device).items():
                if isinstance(value, bool):
                    caps[key] = caps.get(key, False) or value
                elif caps.setdefault(key, value) != value:
                    raise KeyError(f"manifests give target {target!r} different {key}: {caps[key]!r}, {value!r}")
        caps["class"] = devices[0]["class"]
        return caps

    def ota_templates(self, target: str) -> str:
        ota = self.target_capabilities(target).get("ota", "generic")
        return "sysupdate.d" if ota == "generic" else f"{ota}/sysupdate.d"

    def required_depends(self, device: dict) -> list[str]:
        """What a device's overlay depends on before its hardware: its base
        device package (or the overlay it layers on), its class's layer and
        its capabilities' packages."""
        caps = self.capabilities(device)
        under = self.devices.get(device.get("layers_on", ""))
        want = [under["package"] if under else f"device-{device['id']}"]
        if CLASS_LAYER.get(device["class"]):
            want.append(CLASS_LAYER[device["class"]])
        carrier = device["boot"].get("carrier")
        # The Q25 ships the original of marathon-carrier's units.
        own_crypt = carrier and "package" in device and \
            (self.root / PACKAGES / device["package"] / f"{carrier['name']}-home-crypt.service").exists()
        for cap, pkg in CAPABILITY_PACKAGE.items():
            if caps.get(cap) and not (under and self.capabilities(under).get(cap)) \
                    and not (pkg == "marathon-carrier" and own_crypt):
                want.append(pkg)
        return want

    def boards(self, soc: str) -> list[tuple[str, dict]]:
        return [(where, d) for where, d in self.devices.items() if d["soc"] == soc]

    def render_boards(self, soc: str) -> str:
        lines = ["# Generated from devices/*/*/device.toml (dt_compatible) by tools/devices/devices.py.",
                 "# The DT compatible, then the board's id: its files are in " + BOARD_FILES + "/<id>."]
        lines += [f"{d['dt_compatible']} {d['id']}" for _, d in self.boards(soc) if "dt_compatible" in d]
        return "\n".join(lines) + "\n"

    def by_package(self, package: str) -> str:
        found = [where for where, d in self.devices.items() if d.get("package") == package]
        if len(found) != 1:
            raise KeyError(f"{len(found)} manifests name package {package!r}")
        return found[0]


def _toml(path: Path) -> dict:
    return tomllib.loads(path.read_text(encoding="utf-8"))


def _conf_value(value) -> str:
    if isinstance(value, bool):
        return "1" if value else "0"
    return str(value)


def parse_conf(text: str) -> dict[str, str]:
    """KEY=VALUE pairs the way DeviceProfile reads them."""
    out = {}
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line or line.startswith("="):
            continue
        key, value = (part.strip() for part in line.split("=", 1))
        if len(value) >= 2 and value[0] in "\"'" and value[-1] == value[0]:
            value = value[1:-1]
        out[key] = value
    return out


class Apkbuild:
    def __init__(self, path: Path):
        text = path.read_text()
        self.pkgver = _var(text, "pkgver")
        self.depends = _var(text, "depends").split()
        self.sources = [s.split("::")[0].rsplit("/", 1)[-1] for s in _var(text, "source").split()]
        sums = (line.split(None, 1) for line in _var(text, "sha512sums").splitlines() if line.strip())
        self.sha512 = {name: digest for digest, name in sums}


def _var(text: str, name: str) -> str:
    m = re.search(rf'^{name}="(.*?)"', text, re.S | re.M) or re.search(rf"^{name}=(\S*)", text, re.M)
    return m.group(1) if m else ""


# Kernel arguments every device with Plymouth and a kernel-cmdline.conf
# boots with, and the still splash's on e-paper.
SPLASH_CMDLINE = ["console=tty0", "loglevel=3", "systemd.show_status=false", "vt.global_cursor_default=0", "splash"]
EPAPER_CMDLINE = ["plymouth.splash=marathon-epaper"]
# A DT panel's rotation (counter-clockwise) as the panel orientation the boot
# framebuffer, simpledrm's connector, is given on the command line: it has no
# DT panel of its own, and Plymouth draws on it first.
BOOT_FB_ORIENTATION = {90: "right_side_up", 180: "upside_down", 270: "left_side_up"}
# A class's layer, and the package a capability takes.
CLASS_LAYER = {"phone": "marathon-phone"}
CAPABILITY_PACKAGE = {"deckard": "marathon-android", "luks": "marathon-carrier", "nfc": "neard"}
CAPABILITY_KEYS = ["carrier", "luks", "boot_counting", "ota", "plymouth", "splash", "eink", "deckard",
                   "modem", "gnss", "camera", "nfc", "keyboard", "trackpad"]


def dt_rotations(kernel: Path) -> set[int]:
    """The rotation = <N> the kernel package's patches add to device trees."""
    found, dts = set(), False
    for patch in sorted(kernel.glob("*.patch")):
        for line in patch.read_text(errors="replace").splitlines():
            if line.startswith("+++ "):
                dts = line.endswith((".dts", ".dtsi"))
            elif dts and (m := re.match(r"\+\s*rotation = <(\d+)>;", line)):
                found.add(int(m.group(1)))
    return found


def check_layers(root: Path, tree: "Tree") -> list[str]:
    """Each device declares every capability (its SoC's defaults count);
    its overlay depends on what its class and capabilities name and on
    nothing the base already brings; its kernel command line carries the
    splash its capabilities name."""
    errors = []
    pkgs = root / PACKAGES
    base = {"marathon-base-config", "postmarketos-ui-marathon", "marathon-shell"}
    for aport in ("marathon-base-config", "postmarketos-ui-marathon"):
        base |= {re.split(r"[<>=~]", d)[0] for d in Apkbuild(pkgs / aport / "APKBUILD").depends}

    def depends(device: dict) -> list[str]:
        return Apkbuild(pkgs / device["package"] / "APKBUILD").depends if "package" in device else []

    def names(deps: list[str]) -> set[str]:
        return {re.split(r"[<>=~]", d)[0] for d in deps}

    for where, device in tree.devices.items():
        at = f"devices/{where}/device.toml"
        caps = tree.capabilities(device)
        missing = [k for k in CAPABILITY_KEYS if k not in caps]
        if missing:
            errors.append(f"{at}: capabilities {', '.join(missing)} are not declared (here or by socs/{device['soc']}.toml)")
            continue
        carrier = device["boot"].get("carrier")
        if caps["carrier"] != bool(carrier):
            errors.append(f"{at}: capabilities.carrier = {str(caps['carrier']).lower()} but boot.carrier is {'set' if carrier else 'absent'}")
        if caps["luks"] and not carrier:
            errors.append(f"{at}: capabilities.luks needs boot.carrier")
        if carrier and not (caps["luks"] and caps["boot_counting"]):
            errors.append(f"{at}: a carrier device takes the encrypted /home and boot counting")
        if carrier and caps["ota"] not in ("carrier", "q25"):
            errors.append(f"{at}: a carrier device updates through the carrier's templates, not {caps['ota']!r}")
        if caps["eink"] != (tree.profile(device).get("display_technology") == "epaper"):
            errors.append(f"{at}: capabilities.eink must match profile.display_technology = \"epaper\"")
        if (caps["splash"] == "static-eink") != caps["eink"]:
            errors.append(f"{at}: an e-paper device takes splash = \"static-eink\", and only it")

        if "package" not in device:
            for cap, pkg in CAPABILITY_PACKAGE.items():
                if caps[cap] and cap != "nfc":
                    errors.append(f"{at}: capabilities.{cap} needs an overlay to depend on {pkg}")
            continue
        own = depends(device)
        under = tree.devices.get(device.get("layers_on", ""), {})
        have = names(own) | names(depends(under))
        for pkg in sorted(set(own) & base):
            errors.append(f"{at}: {device['package']} depends on {pkg}, which the base already brings")
        for pkg in tree.required_depends(device):
            if pkg not in have:
                errors.append(f"{at}: {device['package']} must depend on {pkg} (devices.py overlay {device['id']})")
        for cls, pkg in CLASS_LAYER.items():
            if pkg in have and device["class"] != cls:
                errors.append(f"{at}: class {device['class']!r} must not take {pkg}")
        for cap, pkg in CAPABILITY_PACKAGE.items():
            if pkg in have and not caps[cap]:
                errors.append(f"{at}: the overlay depends on {pkg} but capabilities.{cap} = false")
        cmdline = pkgs / f"device-{device['id']}" / "kernel-cmdline.conf"
        if cmdline.exists():
            args = cmdline.read_text().split()
            want = (SPLASH_CMDLINE if caps["plymouth"] else []) + (EPAPER_CMDLINE if caps["splash"] == "static-eink" else [])
            for arg in want:
                if arg not in args:
                    errors.append(f"{cmdline.relative_to(root)}: lacks {arg} ({where}'s capabilities)")
            if caps["splash"] != "static-eink" and EPAPER_CMDLINE[0] in args:
                errors.append(f"{cmdline.relative_to(root)}: {EPAPER_CMDLINE[0]} on a device whose splash is animated")
            if tree.profile(device).get("panel_orientation") == "kms" and "kernel" in device:
                rotations = dt_rotations(pkgs / device["kernel"]["package"])
                if len(rotations) != 1 or not rotations <= BOOT_FB_ORIENTATION.keys():
                    errors.append(f"{at}: profile.panel_orientation = \"kms\" but {device['kernel']['package']}'s "
                                  f"device tree turns its panel by {sorted(rotations)}, not one rotation")
                else:
                    arg = f"video=Unknown-1:panel_orientation={BOOT_FB_ORIENTATION[rotations.pop()]}"
                    if arg not in args:
                        errors.append(f"{cmdline.relative_to(root)}: lacks {arg}, so the splash is drawn turned")
    return errors


OVERLAY_TEMPLATE = """\
# {name}: its session, drivers and board policy. The base, its class's layer
# and its capabilities' packages come first in depends (devices.py overlay
# {id}); add only the hardware's packages after them.
pkgname=device-{id}-marathon
pkgver=1.0.0
pkgrel=0
pkgdesc="{name} Marathon session, UI profile and board policy"
url="https://github.com/patrickjquinn/Marathon-Shell"
arch="aarch64"
license="Apache-2.0"
options="!check"
depends="{depends}"
source="device-profile.conf"

package() {{
\tinstall -Dm644 "$srcdir/device-profile.conf" "$pkgdir/etc/marathon/device-profile.conf"
}}
"""

MANIFEST_TEMPLATE = """\
# {name}: what the device is and has. tools/devices/devices.py renders its
# device-profile.conf and checks its overlay against it (docs/PORTING.md).
schema = 1
vendor = "{vendor}"
codename = "{codename}"
id = "{id}"
name = "{name}"
soc = "FILL: socs/<soc>.toml stem"
status = "bring-up"
class = "phone"
package = "device-{id}-marathon"

# Every capability, true or false; a false one says why not yet.
[capabilities]
carrier = false
luks = false
boot_counting = false
ota = "generic"
plymouth = true
splash = "animated"
eink = false
deckard = false
modem = false
gnss = false
camera = false
nfc = false
keyboard = false
trackpad = false

[build]
target = "{id}"
bootloader = "uki"

[boot]
method = "uefi"
partition_table = "gpt"

[display]
interface = "dsi"

[input]
touch = "FILL"
keyboard = "none"

[hardware]

[profile]
"""


def new_port(root: Path, where: str) -> int:
    """Scaffold devices/<vendor>/<codename>/device.toml and its overlay."""
    if not re.fullmatch(r"[a-z0-9-]+/[a-z0-9-]+", where):
        print("devices.py new-port: want <vendor>/<codename>, lower case", file=sys.stderr)
        return 1
    vendor, codename = where.split("/")
    dev_id = f"{vendor}-{codename}"
    manifest = root / "devices" / where / "device.toml"
    overlay = root / PACKAGES / f"device-{dev_id}-marathon" / "APKBUILD"
    for path in (manifest, overlay):
        if path.exists():
            print(f"devices.py new-port: {path.relative_to(root)} exists", file=sys.stderr)
            return 1
    name = f"{vendor.title()} {codename.title()}"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(MANIFEST_TEMPLATE.format(vendor=vendor, codename=codename, id=dev_id, name=name))
    overlay.parent.mkdir(parents=True)
    overlay.write_text(OVERLAY_TEMPLATE.format(id=dev_id, name=name, depends=f"device-{dev_id} marathon-phone"))
    print(f"wrote {manifest.relative_to(root)} and {overlay.relative_to(root)}; fill in the FILL lines, then "
          f"tools/devices/devices.py check")
    return 0


def _installs(apkbuild: Path) -> set[str]:
    """The files and links an APKBUILD's package() puts in $pkgdir; not
    directories."""
    text = apkbuild.read_text()
    for var, under in re.findall(r'^\s*(?:local )?(\w+)="\$pkgdir(/[^"$]*)"$', text, re.M):
        text = text.replace(f'"${var}/', f'"$pkgdir{under}/')
    paths = set()
    for line in text.splitlines():
        line = line.strip()
        if not (line.startswith("install -D") or line.startswith("ln -s")):
            continue
        dest = re.findall(r'"\$pkgdir(/[^"]*)"', line)
        if dest and not dest[-1].endswith("/"):
            paths.add(dest[-1])
    return paths


def _board_packages(root: Path, device: dict) -> list[str]:
    """The device's overlay and the board aports it depends on, which are
    named for its codename (q25-modem, ...)."""
    deps = {re.split(r"[<>=~]", d)[0] for d in Apkbuild(root / PACKAGES / device["package"] / "APKBUILD").depends}
    return [device["package"]] + sorted(d for d in deps if d.startswith(f"{device['codename']}-")
                                        and (root / PACKAGES / d / "APKBUILD").is_file())


def _gles(version: str) -> tuple[int, int]:
    major, minor = version.split(".")
    return int(major), int(minor)


class Checker:
    def __init__(self, root: Path, jsonschema, referencing):
        self.root = root
        self.errors: list[str] = []
        schemas = {name: json.loads((root / name).read_text())
                   for name in ("devices/device.schema.json", "socs/soc.schema.json")}
        registry = referencing.Registry().with_resources(
            (s["$id"], referencing.Resource.from_contents(s)) for s in schemas.values())
        self.validators = {}
        for name, schema in schemas.items():
            jsonschema.Draft202012Validator.check_schema(schema)
            self.validators[name] = jsonschema.Draft202012Validator(schema, registry=registry)

    def error(self, where: str, message: str) -> None:
        self.errors.append(f"{where}: {message}")

    def validate(self, document: dict, schema: str, where: str) -> None:
        for problem in sorted(self.validators[schema].iter_errors(document), key=lambda e: list(e.path)):
            location = "/".join(str(part) for part in problem.path) or "(top)"
            self.error(where, f"{location}: {problem.message}")

    def run(self) -> list[str]:
        try:
            tree = Tree(self.root)
        except (OSError, tomllib.TOMLDecodeError) as exc:
            return [f"cannot load manifests: {exc}"]
        for stem, soc in tree.socs.items():
            self.validate(soc, "socs/soc.schema.json", f"socs/{stem}.toml")
            if soc.get("id") != stem:
                self.error(f"socs/{stem}.toml", "id must match the file name")
        for where, device in tree.devices.items():
            before = len(self.errors)
            self.validate(device, "devices/device.schema.json", f"devices/{where}/device.toml")
            if len(self.errors) == before:
                self.check_device(tree, where, device)
        self.check_unique(tree)
        self.check_board_units(tree)
        self.check_boards(tree)
        self.check_packages(tree)
        self.check_shell_keys(tree)
        if not self.errors:
            self.errors += check_layers(self.root, tree)
        return self.errors

    def check_device(self, tree: Tree, where: str, device: dict) -> None:
        at = f"devices/{where}/device.toml"
        vendor, codename = where.split("/")
        if (device["vendor"], device["codename"]) != (vendor, codename):
            self.error(at, "vendor/codename must match the directory path")
        if device["id"] != f"{vendor}-{codename}":
            self.error(at, f"id must be {vendor}-{codename}")
        soc = tree.socs.get(device["soc"])
        if soc is None:
            self.error(at, f"soc {device['soc']!r} has no socs/{device['soc']}.toml")
            return

        build = device["build"]
        if "carrier" in device["boot"] and build.get("bootloader") != "none":
            self.error(at, "boot.carrier: the image is the root alone, so build.bootloader must be \"none\"")
        for key in ("wrapper", "flash"):
            if key in build and not (self.root / build[key]).is_file():
                self.error(at, f"build.{key} {build[key]} does not exist")
        wrapper = self.root / build.get("wrapper", "")
        if wrapper.is_file() and not re.search(rf"(build-image\.sh\"?|MARATHON_TARGET_DEVICE=)\s*{re.escape(build['target'])}\b",
                                               wrapper.read_text()):
            self.error(at, f"{build['wrapper']} does not build target {build['target']}")

        if "layers_on" in device:
            base = tree.devices.get(device["layers_on"])
            if base is None:
                self.error(at, f"layers_on {device['layers_on']!r} has no manifest")
            elif base["build"]["target"] != build["target"]:
                self.error(at, f"build.target must be {base['build']['target']}, the target of the device it layers on")

        profile = tree.profile(device)
        stack_name = profile.get("gpu_stack")
        if stack_name:
            stack = soc["gpu"]["stacks"].get(stack_name)
            if stack is None:
                self.error(at, f"gpu_stack {stack_name!r} is not one of {device['soc']}'s stacks {sorted(soc['gpu']['stacks'])}")
            else:
                if "gles_level" in profile and _gles(profile["gles_level"]) > _gles(stack["gles_max"]):
                    self.error(at, f"gles_level {profile['gles_level']} is above {stack_name}'s {stack['gles_max']}")
                if profile.get("gpu_msaa", 0) > 0 and not stack["msaa"]:
                    self.error(at, f"gpu_msaa {profile['gpu_msaa']} on {stack_name}, which can't do MSAA at a usable frame rate")
        depth = device["display"].get("depth_bits", 8)
        if depth < 8 and profile.get("panel_depth") != depth:
            self.error(at, f"a {depth}-bit panel needs profile.panel_depth = {depth} so the shell dithers")

        package = device.get("package")
        apkbuild = None
        if package:
            if package != f"device-{device['id']}-marathon":
                self.error(at, f"package must be device-{device['id']}-marathon")
            path = self.root / PACKAGES / package / "APKBUILD"
            if not path.is_file():
                self.error(at, f"package {package} has no {path.relative_to(self.root)}")
            else:
                apkbuild = Apkbuild(path)
        if apkbuild:
            self.check_overlay(tree, where, device, apkbuild)
        self.check_scale_dpi(at, device, profile)
        self.check_pinned_versions(at, device)

    def check_overlay(self, tree: Tree, where: str, device: dict, apkbuild: Apkbuild) -> None:
        at = f"devices/{where}/device.toml"
        package = device["package"]
        script = device["boot"].get("script")
        if script and script not in apkbuild.sources:
            self.error(at, f"boot.script {script} is not a source of {package}")
        base = tree.devices.get(device.get("layers_on", ""))
        if base and base.get("package") not in apkbuild.depends:
            self.error(at, f"{package} must depend on {base.get('package')}, the overlay it layers on")
        ships = "device-profile.conf" in apkbuild.sources
        if ships != ("profile" in device):
            self.error(at, f"{package} {'ships' if ships else 'does not ship'} device-profile.conf but the manifest "
                           f"{'has no' if ships else 'has a'} [profile]")
        if (self.root / PACKAGES / package / "device-profile.conf").exists():
            self.error(f"{PACKAGES}/{package}/device-profile.conf",
                       "is generated from the manifests at build time; delete the checked-in copy")
        if ships:
            digest = hashlib.sha512(tree.render_profile(where).encode()).hexdigest()
            if apkbuild.sha512.get("device-profile.conf") != digest:
                self.error(f"{PACKAGES}/{package}/APKBUILD",
                           f"device-profile.conf sha512 is stale; the manifests now generate {digest} "
                           "(update it and bump pkgrel)")

    def check_scale_dpi(self, at: str, device: dict, profile: dict) -> None:
        want = device["display"].get("scale_dpi")
        if want is None:
            return
        found = set()
        if "force_dpi" in profile:
            found.add(float(profile["force_dpi"]))
        package = device.get("package")
        source = (PACKAGES / package / "greetd-marathon.toml") if package else SESSION_SRC
        if (self.root / source).is_file():
            found |= {float(v) for v in re.findall(r"MARATHON_FORCE_DPI=([0-9.]+)", (self.root / source).read_text())}
        if float(want) not in found:
            self.error(at, f"display.scale_dpi {want} is set neither by profile.force_dpi nor MARATHON_FORCE_DPI in {source}")

    def check_pinned_versions(self, at: str, device: dict) -> None:
        entries = [("kernel", device["kernel"])] if "kernel" in device else []
        entries += [(f"firmware {f['package']}", f) for f in device.get("firmware", [])]
        for label, entry in entries:
            path = self.root / PACKAGES / entry["package"] / "APKBUILD"
            if not path.is_file():
                continue
            apkbuild = Apkbuild(path)
            if "version" in entry and entry["version"] != apkbuild.pkgver:
                self.error(at, f"{label} version {entry['version']} but its APKBUILD has pkgver {apkbuild.pkgver}")
            if "sha512" in entry and apkbuild.sha512.get(entry["file"]) != entry["sha512"]:
                self.error(at, f"{label}: {entry['file']} sha512 differs from its APKBUILD's")

    def check_unique(self, tree: Tree) -> None:
        for key in ("id", "package", "dt_compatible"):
            seen: dict[str, str] = {}
            for where, device in tree.devices.items():
                value = device.get(key)
                if value is None:
                    continue
                if value in seen:
                    self.error(f"devices/{where}/device.toml", f"{key} {value!r} is also used by devices/{seen[value]}")
                seen[value] = where

    def check_boards(self, tree: Tree) -> None:
        """Boards whose <soc>-platform lists them share one root: their
        overlays install nothing to the same path, and put the files the
        platform's shared paths select in their own directory."""
        for soc in tree.socs:
            platform = self.root / PACKAGES / f"{soc}-platform"
            table = platform / f"{soc}-boards"
            if not table.is_file():
                continue
            at = f"{PACKAGES}/{soc}-platform/{soc}-boards"
            if table.read_text() != tree.render_boards(soc):
                self.error(at, f"is stale; regenerate it with tools/devices/devices.py boards {soc}")
            digest = hashlib.sha512(table.read_bytes()).hexdigest()
            if Apkbuild(platform / "APKBUILD").sha512.get(table.name) != digest:
                self.error(f"{PACKAGES}/{soc}-platform/APKBUILD", f"{table.name} sha512 is stale (update it and bump pkgrel)")
            selected = sorted(set(re.findall(rf"ln -s {SELECTED}/([\w.-]+)", (platform / "APKBUILD").read_text())))
            owner: dict[str, str] = {}
            for where, device in tree.boards(soc):
                dev_at = f"devices/{where}/device.toml"
                if "dt_compatible" not in device:
                    self.error(dev_at, f"needs dt_compatible: {at} picks the board's files by it")
                    continue
                if "package" not in device:
                    continue
                paths = _installs(self.root / PACKAGES / device["package"] / "APKBUILD")
                for path in sorted(paths):
                    if path in owner:
                        self.error(dev_at, f"{device['package']} and {owner[path]} both install {path}")
                    owner[path] = device["package"]
                for name in selected:
                    if f"{BOARD_FILES}/{device['id']}/{name}" not in paths:
                        self.error(dev_at, f"{device['package']} must install {BOARD_FILES}/{device['id']}/{name}, "
                                           f"which {SELECTED}/{name} points at on this board")

    def check_board_units(self, tree: Tree) -> None:
        """A board that names its DT compatible shares its root with other
        boards: every unit of its overlay, and of the aports it depends on
        that are named for its codename, runs only on it."""
        for device in tree.devices.values():
            if "dt_compatible" not in device or "package" not in device:
                continue
            condition = f"ConditionFirmware=device-tree-compatible({device['dt_compatible']})"
            for package in _board_packages(self.root, device):
                for unit in sorted((self.root / PACKAGES / package).iterdir()):
                    if unit.suffix in UNIT_SUFFIXES and condition not in unit.read_text():
                        self.error(f"{PACKAGES}/{package}/{unit.name}", f"runs only on the {device['name']}: needs {condition}")

    def check_packages(self, tree: Tree) -> None:
        named = {d.get("package") for d in tree.devices.values()}
        for aport in sorted((self.root / PACKAGES).glob("device-*-marathon")):
            if aport.name not in named:
                self.error(f"{PACKAGES}/{aport.name}", "no devices/<vendor>/<codename>/device.toml names this package")

    def check_shell_keys(self, tree: Tree) -> None:
        """The schema's profile keys are exactly the keys the shell and its session read."""
        read = set(re.findall(r'"MARATHON_\w+",\s*"([A-Z0-9_]+)"', (self.root / SHELL_KEYS_SRC).read_text()))
        read |= set(re.findall(r"\^\[\[:space:\]\]\*([A-Z0-9_]+)\[\[:space:\]\]\*=", (self.root / SESSION_SRC).read_text()))
        read |= set(re.findall(r'strip_prefix\("([A-Z0-9_]+)="\)', (self.root / POWER_SRC).read_text()))
        read |= set(re.findall(r"grep -qx '([A-Z0-9_]+)=1'", (self.root / WIFI_COUNTRY_SRC).read_text()))
        declared = {key.upper() for key in tree.profile_keys} | {"DEVICE_ID"}
        for key in sorted(read - declared):
            self.error("devices/device.schema.json", f"profile has no {key.lower()}, which the shell reads as {key}")
        for key in sorted(declared - read):
            self.error("devices/device.schema.json", f"profile key {key.lower()} is read by neither "
                                                    f"{SHELL_KEYS_SRC}, {SESSION_SRC}, {POWER_SRC} nor {WIFI_COUNTRY_SRC}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--root", type=Path, default=ROOT)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("check")
    sub.add_parser("profile").add_argument("package")
    sub.add_parser("carrier").add_argument("target")
    sub.add_parser("caps").add_argument("target")
    sub.add_parser("ota").add_argument("target")
    sub.add_parser("overlay").add_argument("id")
    sub.add_parser("new-port").add_argument("where", help="<vendor>/<codename>")
    sub.add_parser("layers")
    sub.add_parser("boards").add_argument("soc")
    args = parser.parse_args(argv)
    root = args.root.resolve()

    if args.command == "caps":
        caps = Tree(root).target_capabilities(args.target)
        for key in sorted(caps):
            value = caps[key]
            print(f"CAP_{key.upper()}={int(value) if isinstance(value, bool) else value}")
        return 0

    if args.command == "overlay":
        tree = Tree(root)
        found = [d for d in tree.devices.values() if d["id"] == args.id]
        if not found:
            print(f"devices.py overlay: no manifest has id {args.id!r}", file=sys.stderr)
            return 1
        print(OVERLAY_TEMPLATE.format(id=args.id, name=found[0]["name"], depends=" ".join(tree.required_depends(found[0]))))
        return 0

    if args.command == "new-port":
        return new_port(root, args.where)

    if args.command == "ota":
        print(Tree(root).ota_templates(args.target))
        return 0

    if args.command == "layers":
        tree = Tree(root)
        errors = check_layers(root, tree)
        for message in errors:
            print(f"error: {message}")
        if errors:
            return 1
        print(f"layers: {len(tree.devices)} devices match their class and capabilities")
        return 0

    if args.command == "boards":
        sys.stdout.write(Tree(root).render_boards(args.soc))
        return 0

    if args.command == "carrier":
        sys.stdout.write(Tree(root).render_carrier(args.target))
        return 0

    if args.command == "profile":
        tree = Tree(root)
        sys.stdout.write(tree.render_profile(tree.by_package(args.package)))
        return 0

    try:
        import jsonschema
        import referencing
    except ImportError:
        print("devices.py check: needs the jsonschema module (apk add py3-jsonschema, dnf install python3-jsonschema)",
              file=sys.stderr)
        return 2
    errors = Checker(root, jsonschema, referencing).run()
    for message in errors:
        print(f"error: {message}")
    if errors:
        print(f"{len(errors)} problem(s) found")
        return 1
    print(f"devices: {len(Tree(root).devices)} valid")
    return 0


if __name__ == "__main__":
    sys.exit(main())
