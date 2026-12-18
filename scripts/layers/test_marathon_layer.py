"""marathon-layer splits a device's root into a device layer and the system
image, and refuses a device layer that would break on another system."""

import importlib.machinery
import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).resolve().parent / "marathon-layer"
SBIN = os.pathsep.join([os.environ.get("PATH", ""), "/usr/sbin", "/sbin"])
TOOLS = ["mkfs.erofs", "dump.erofs", "fsck.erofs", "veritysetup", "readelf", "tar"]
MISSING = [t for t in TOOLS if not shutil.which(t, path=SBIN)]
if MISSING and os.environ.get("MARATHON_TEST_STRICT") == "1":
    sys.exit(f"MARATHON_TEST_STRICT: missing {MISSING}")

loader = importlib.machinery.SourceFileLoader("marathon_layer", str(TOOL))
layer = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
loader.exec_module(layer)

MANIFEST = """id = "acme-phone"
[layer]
packages = ["linux-acme", "device-acme-phone", "acme-modem"]
"""


def db_entry(name, version, files, depends=()):
    lines = [f"P:{name}", f"V:{version}"]
    if depends:
        lines.append("D:" + " ".join(depends))
    for d in sorted({str(Path(f).parent) for f in files}):
        lines.append(f"F:{d}")
        lines += [f"R:{Path(f).name}" for f in files if str(Path(f).parent) == d]
    return "\n".join(lines) + "\n"


def make_root(where, packages, passwd="root:x:0:0::/root:/bin/sh\n"):
    """A root with these {name: (version, {path: bytes}, depends)} installed."""
    db = []
    for name, (version, files, depends) in packages.items():
        for path, data in files.items():
            (where / path).parent.mkdir(parents=True, exist_ok=True)
            (where / path).write_bytes(data)
        db.append(db_entry(name, version, list(files), depends))
    (where / "usr/lib/apk/db").mkdir(parents=True, exist_ok=True)
    (where / "usr/lib/apk/db/installed").write_text("\n".join(db))
    (where / "etc").mkdir(exist_ok=True)
    (where / "etc/passwd").write_text(passwd)
    (where / "etc/group").write_text("root:x:0:\n")
    (where / "usr/lib/modules/6.18.0/modules.dep").write_text("")
    (where / "boot/initramfs").write_bytes(b"initramfs")
    return where


BASE = {
    "musl": ("1.2.5-r0", {"usr/lib/libc.so": b"libc"}, ()),
    "mesa": ("26.2.8-r100", {"usr/lib/libgallium.so": b"gallium"}, ()),
    "marathon-shell": ("1.0-r0", {"usr/bin/marathon-shell": b"#!/bin/sh\n",
                                  "usr/lib/os-release": b'ID=marathon\nIMAGE_ID=zinwa-q25\n'
                                  b'VARIANT_ID=marathon\nVERSION_ID=edge\n'}, ()),
    "linux-acme": ("6.18.0-r0", {"boot/vmlinuz": b"kernel", "boot/dtbs/acme.dtb": b"dtb",
                                 "usr/lib/modules/6.18.0/kernel/x.ko.zst": b"ko"}, ()),
    "device-acme-phone": ("1-r0", {"usr/share/marathon/device.conf": b"x=1\n",
                                   "usr/lib/firmware/acme.bin": b"\x7fELFfirmware"},
                          ("mesa>=26.2",)),
    "acme-modem": ("1-r0", {"usr/libexec/acme-modem": b"#!/bin/sh\n"}, ()),
}


@unittest.skipIf(MISSING, f"needs {MISSING}")
class LayerCase(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp)
        self.manifest = self.tmp / "device.toml"
        self.manifest.write_text(MANIFEST)

    def run_tool(self, *args, check=True):
        r = subprocess.run([sys.executable, str(TOOL), *map(str, args)], capture_output=True, text=True,
                           env={**os.environ, "TMPDIR": str(self.tmp)})
        if check and r.returncode:
            self.fail(r.stderr)
        return r

    def listing(self, image):
        out = self.tmp / ("x-" + image.name)
        subprocess.run(["fsck.erofs", f"--extract={out}", str(image)], check=True, capture_output=True)
        return out, {str(p.relative_to(out)) for p in out.rglob("*") if not p.is_dir()}

    def split(self, root, *extra, check=True):
        return self.run_tool("split", "--root", root, "--manifest", self.manifest, "--version", "26121901",
                             "--out", self.tmp / "out", *extra, check=check)

    def test_split_puts_device_files_in_the_layer_and_the_rest_in_the_system(self):
        root = make_root(self.tmp / "root", BASE)
        for rel in ("usr/lib/sysupdate.d/marathon-10-system.transfer",
                    "usr/lib/sysupdate.device.d/marathon-10-device.transfer"):
            (root / rel).parent.mkdir(parents=True)
            (root / rel).write_text("[Transfer]\nProtectVersion=@LAYER_VERSION@\n")
        self.split(root, "--system")
        device = self.tmp / "out/acme-phone-device_marathon_edge/acme-phone-device_marathon_edge_26121901.erofs"
        system = self.tmp / "out/marathon-system_marathon_edge/marathon-system_marathon_edge_26121901.erofs"
        tree, files = self.listing(device)
        self.assertEqual(files, {"boot/vmlinuz", "boot/dtbs/acme.dtb", "boot/initramfs",
                                 "usr/lib/modules/6.18.0/kernel/x.ko.zst", "usr/lib/modules/6.18.0/modules.dep",
                                 "usr/share/marathon/device.conf", "usr/lib/firmware/acme.bin",
                                 "usr/libexec/acme-modem", "usr/lib/marathon/layer/requires",
                                 "usr/lib/marathon/layer/packages",
                                 "usr/lib/sysupdate.d/marathon-10-system.transfer",
                                 "usr/lib/sysupdate.device.d/marathon-10-device.transfer",
                                 "usr/lib/extension-release.d/extension-release.acme-phone-device"})
        self.assertEqual((tree / "usr/lib/marathon/layer/requires").read_text(), "mesa>=26.2\n")
        self.assertEqual((tree / "usr/lib/sysupdate.device.d/marathon-10-device.transfer").read_text(),
                         "[Transfer]\nProtectVersion=26121901\n")
        self.assertIn("ARCHITECTURE=arm64", (tree / "usr/lib/extension-release.d/"
                                             "extension-release.acme-phone-device").read_text())
        tree, files = self.listing(system)
        self.assertFalse({f for f in files if f.startswith(("boot/", "usr/lib/modules/", "usr/lib/firmware/"))})
        self.assertIn("usr/bin/marathon-shell", files)
        release = (tree / "usr/lib/os-release").read_text()
        self.assertIn("IMAGE_ID=marathon-system\n", release)
        self.assertIn("IMAGE_VERSION=26121901\n", release)
        self.assertNotIn("IMAGE_ID=zinwa-q25", release)

        info = dict(line.split("=", 1) for line in self.run_tool("info", device).stdout.split())
        self.assertEqual((info["KIND"], info["ID"], info["SYSTEM_MIN"]), ("device", "acme-phone", "26121901"))
        self.assertEqual(info["PLATFORM_LEVEL"], layer.PLATFORM_LEVEL.read_text().strip())
        # The hash area verifies the erofs, and the trailer is where the superblock says.
        subprocess.run([shutil.which("veritysetup", path=SBIN), "verify", f"--hash-offset={info['HASH_OFFSET']}",
                        str(device), str(device), info["ROOT_HASH"]], check=True)
        self.assertEqual(int(info["HASH_OFFSET"]), (int(info["DATA_BLOCKS"]) + 1) * 4096)

    def test_a_device_layer_fits_the_system_it_was_split_from(self):
        root = make_root(self.tmp / "root", BASE)
        self.split(root, "--system")
        system = next((self.tmp / "out/marathon-system_marathon_edge").glob("*.erofs"))
        other = make_root(self.tmp / "other", BASE)
        self.run_tool("split", "--root", other, "--manifest", self.manifest, "--version", "26121902",
                      "--out", self.tmp / "out2", "--system-image", system)

    def test_a_package_the_system_lacks_is_refused(self):
        system = self.system_image()
        root = make_root(self.tmp / "root", {**BASE, "upower-q25": ("1.0-r0", {"usr/bin/upowerd": b"x"}, ())})
        r = self.split(root, "--system-image", system, check=False)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("upower-q25 1.0-r0 is in acme-phone's root but not in the system image", r.stderr)

    def test_a_user_the_system_lacks_is_refused(self):
        system = self.system_image()
        root = make_root(self.tmp / "root", BASE, passwd="root:x:0:0::/root:/bin/sh\nmodem:x:90:90::/:/bin/false\n")
        r = self.split(root, "--system-image", system, check=False)
        self.assertIn("/etc/passwd: modem is not in the system image", r.stderr)

    def test_an_exact_pin_on_a_system_package_is_refused(self):
        system = self.system_image()
        pinned = {**BASE, "device-acme-phone": (*BASE["device-acme-phone"][:2], ("mesa=26.2.7-r0",))}
        r = self.split(make_root(self.tmp / "root", pinned), "--system-image", system, check=False)
        self.assertIn("device-acme-phone needs mesa=26.2.7-r0; the system has 26.2.8-r100", r.stderr)

    def test_an_elf_that_links_a_system_library_is_refused(self):
        elf = os.path.realpath(sys.executable)
        if not set(layer.needed(Path(elf))) - {layer.LIBC}:
            self.skipTest("python links only libc")
        linked = {**BASE, "acme-modem": ("1-r0", {"usr/libexec/acme-modem": Path(elf).read_bytes()}, ())}
        r = self.split(make_root(self.tmp / "root", linked), "--system", check=False)
        self.assertNotEqual(r.returncode, 0)
        self.assertRegex(r.stderr, r"acme-modem: /usr/libexec/acme-modem needs \S+, which the system has")

    def test_a_manifest_package_not_installed_is_refused(self):
        root = make_root(self.tmp / "root", {k: v for k, v in BASE.items() if k != "acme-modem"})
        r = self.split(root, "--system", check=False)
        self.assertIn("[layer] packages not installed", r.stderr)

    def test_check_holds_another_devices_split_to_the_system(self):
        self.split(make_root(self.tmp / "root", BASE), "--system")
        system = next((self.tmp / "out/marathon-system_marathon_edge").glob("*.erofs"))
        device = next((self.tmp / "out/acme-phone-device_marathon_edge").glob("*.erofs"))
        def other_split(name, packages):
            self.run_tool("split", "--root", make_root(self.tmp / name, packages), "--manifest", self.manifest,
                          "--version", "26121901", "--out", self.tmp / f"{name}-out", "--system")
            return [next((self.tmp / f"{name}-out/{d}").glob("*.erofs"))
                    for d in ("marathon-system_marathon_edge", "acme-phone-device_marathon_edge")]

        self.assertIn("1 device layer(s) and 0 system image(s) fit",
                      self.run_tool("check", "--system", system, device).stdout)
        kernel = {**BASE, "linux-acme": ("6.19.0-r0", *BASE["linux-acme"][1:])}
        other, other_device = other_split("kernel", kernel)
        self.assertIn("2 device layer(s) and 1 system image(s) fit",
                      self.run_tool("check", "--system", system, "--subset", other, device, other_device).stdout)
        other, other_device = other_split("mesa", {**kernel, "mesa": ("26.3.2-r0", *BASE["mesa"][1:])})
        r = self.run_tool("check", "--system", system, "--subset", other, other_device, check=False)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn(f"{other.name}: mesa 26.3.2-r0, the system has 26.2.8-r100", r.stderr)
        self.assertNotIn("linux-acme", r.stderr)

    def system_image(self):
        self.split(make_root(self.tmp / "sysroot", BASE), "--system")
        return next((self.tmp / "out/marathon-system_marathon_edge").glob("*.erofs"))


class RulesCase(unittest.TestCase):
    def test_a_device_layer_fits_by_level_minimum_system_and_packages(self):
        system = {"VERSION": "26121902", "PLATFORM_LEVEL": "2"}
        device = {"PLATFORM_LEVEL": "2", "SYSTEM_MIN": "26121901", "REQUIRES": "mesa>=26.2"}
        mesa = {"mesa": {"version": "26.2.8-r100"}}
        self.assertIsNone(layer.fits(system, device, mesa))
        self.assertEqual(layer.fits(system, {**device, "PLATFORM_LEVEL": "1"}, mesa),
                         "its platform level 1 is below the system's 2")
        self.assertEqual(layer.fits(system, {**device, "SYSTEM_MIN": "26121903"}, mesa),
                         "it needs system 26121903 or newer")
        self.assertEqual(layer.fits(system, device, {}), "it needs mesa>=26.2; the system has none")

    def test_versions_order_as_apk_orders_them(self):
        order = ["1.0_rc1", "1.0", "1.0-r1", "1.0a", "1.0.1", "1.0.1_p1", "1.2", "26.2.8-r99", "26.2.8-r100"]
        self.assertEqual(sorted(reversed(order), key=layer.version_key)[:7], order[:7])
        self.assertTrue(layer.satisfies("26.2.8-r100", ">=", "26.2.8-r99"))
        self.assertFalse(layer.satisfies("26.2.8-r100", "=", "26.2.7-r0"))

    def test_libraries_in_the_layer_satisfy_its_elf(self):
        orig = layer.needed, layer.is_elf
        self.addCleanup(lambda: (setattr(layer, "needed", orig[0]), setattr(layer, "is_elf", orig[1])))
        layer.needed = lambda path: ["libc.musl-aarch64.so.1", "libacme.so.1"]
        layer.is_elf = lambda path: True
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for f in ("usr/bin/a", "usr/lib/libacme.so.1", "usr/lib/firmware/b"):
                (root / f).parent.mkdir(parents=True, exist_ok=True)
                (root / f).write_bytes(b"x")
            self.assertEqual(layer.elf_problems(root, ["usr/bin/a", "usr/lib/libacme.so.1",
                                                       "usr/lib/firmware/b"], {}), [])
            self.assertEqual(layer.elf_problems(root, ["usr/bin/a", "usr/lib/firmware/b"], {"usr/bin/a": "p"}),
                             ["p: /usr/bin/a needs libacme.so.1, which the system has"])


if __name__ == "__main__":
    unittest.main()
