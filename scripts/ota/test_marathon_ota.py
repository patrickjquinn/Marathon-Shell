"""marathon-ota publishes a feed systemd-sysupdate can verify and consume."""

import functools
import hashlib
import http.server
import importlib.machinery
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
import unittest.mock
import xml.etree.ElementTree as ET
from pathlib import Path
from types import SimpleNamespace

TOOL = Path(__file__).resolve().parent / "marathon-ota"
TRANSFERS = Path(__file__).resolve().parents[2] / "packaging" / "ota" / "sysupdate.d"
PI_TRANSFERS = Path(__file__).resolve().parents[2] / "packaging" / "ota" / "pi" / "sysupdate.d"
Q25_TRANSFERS = Path(__file__).resolve().parents[2] / "packaging" / "ota" / "q25" / "sysupdate.d"
SYSUPDATE = Path("/usr/lib/systemd/systemd-sysupdate")
IMAGE_ID = "qemu-aarch64_marathon_edge"
PI_IMAGE_ID = "raspberry-pi5_marathon_edge"
Q25_IMAGE_ID = "zinwa-q25_marathon_edge"
BOOT_TYPE = "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7"
ROOT_TYPE = "B921B045-1DF0-41C3-AF44-4C6F280D3FAE"
UUID_A = "0123456789abcdef0123456789abcdef"
UUID_B = "fedcba9876543210fedcba9876543210"


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


@unittest.skipUnless(all(map(shutil.which, ["gpg", "gpgv", "zstd", "mkfs.ext4", "debugfs",
                                            "mkfs.erofs", "dump.erofs"])),
                     "needs gpg, gpgv, zstd, e2fsprogs and erofs-utils")
class FeedCase(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = Path(tempfile.mkdtemp())
        cls.gnupg = cls.tmp / "gnupg"
        cls.pubkey = cls.tmp / "marathon-ota.asc"
        cls.run_tool("keygen", "--gnupghome", cls.gnupg, "--export", cls.pubkey)
        # What mkosi.finalize installs as /usr/lib/systemd/import-pubring.pgp.
        cls.keyring = cls.tmp / "import-pubring.pgp"
        with open(cls.pubkey, "rb") as armored, open(cls.keyring, "wb") as out:
            subprocess.run(["gpg", "--dearmor"], stdin=armored, stdout=out, check=True)

    @classmethod
    def tearDownClass(cls):
        subprocess.run(["gpgconf", "--homedir", str(cls.gnupg), "--kill", "all"],
                       stderr=subprocess.DEVNULL, check=False)
        shutil.rmtree(cls.tmp)

    @staticmethod
    def run_tool(*args, check=True):
        return subprocess.run([sys.executable, str(TOOL), *map(str, args)],
                              capture_output=True, text=True, check=check)

    image_id = IMAGE_ID

    def setUp(self):
        self.case = Path(tempfile.mkdtemp(dir=self.tmp))
        self.image_dir = self.case / self.image_id
        self.image_dir.mkdir()
        self.feed = self.case / "feed"

    def filesystem(self, path, payload, erofs=False, size="1M", dev=False):
        """An ext4 root, or an erofs /usr, as publish reads it; dev is what
        MARATHON_DEV_SSH_KEY adds."""
        tree = Path(tempfile.mkdtemp(dir=self.case))
        usr = tree if erofs else tree / "usr"
        (usr / "share").mkdir(parents=True)
        (usr / "share/payload").write_bytes(payload * 1024)
        if dev:
            (usr / "lib/systemd/system-preset").mkdir(parents=True)
            (usr / "lib/systemd/system-preset/10-marathon.preset").write_text("enable sshd.service\n")
            (usr / "share/factory/root/.ssh").mkdir(parents=True)
            (usr / "share/factory/root/.ssh/authorized_keys").write_text("ssh-ed25519 AAAA dev\n")
        mkfs = ["mkfs.erofs", str(path), str(tree)] if erofs else ["mkfs.ext4", "-q", "-d", str(tree), str(path), size]
        subprocess.run(mkfs, capture_output=True, check=True)
        return path

    def build(self, version, uuid=UUID_A, payload=b"usr", dev=False):
        stem = f"{IMAGE_ID}_{version}"
        (self.image_dir / f"{stem}.efi").write_bytes(b"MZ" + version.encode())
        self.filesystem(self.image_dir / f"{stem}.usr-arm64.{uuid}.raw", payload + version.encode(), erofs=True, dev=dev)
        (self.image_dir / f"{stem}.usr-arm64-verity.{uuid}.raw").write_bytes(b"verity" + version.encode())
        # Splits that are not part of an update.
        (self.image_dir / f"{stem}.esp.raw").write_bytes(b"esp")
        (self.image_dir / f"{stem}.raw").write_bytes(b"disk")

    def publish(self, version, *extra, check=True):
        return self.run_tool("publish", "--image-dir", self.image_dir, "--version", version,
                             "--feed", self.feed, "--gnupghome", self.gnupg, *extra, check=check)

    def build_pi(self, version, uuid=UUID_A, payload=b"slot"):
        stem = f"{self.image_id}_{version}"
        (self.image_dir / f"{stem}.boot.{uuid}.raw").write_bytes(b"boot" + payload * 1024)
        self.filesystem(self.image_dir / f"{stem}.root.{uuid}.raw", payload + version.encode())
        # mkosi still writes a UKI and the whole disk; neither is an update.
        (self.image_dir / f"{stem}.efi").write_bytes(b"MZ")
        (self.image_dir / f"{stem}.raw").write_bytes(b"disk")

    @property
    def out(self):
        return self.feed / self.image_id



class PublishTest(FeedCase):
    def manifest(self):
        entries = {}
        for line in (self.out / "SHA256SUMS").read_text().splitlines():
            digest, name = line.split("  ", 1)
            entries[name] = digest
        return entries

    def test_feed_holds_compressed_partitions_and_the_uki(self):
        self.build("26101701")
        self.publish("26101701")
        stem = f"{IMAGE_ID}_26101701"
        self.assertEqual(sorted(p.name for p in self.out.iterdir()), sorted([
            "SHA256SUMS", "SHA256SUMS.gpg", "marathon-os.metainfo.xml",
            f"{stem}.efi",
            f"{stem}.usr-arm64.{UUID_A}.raw.zst",
            f"{stem}.usr-arm64-verity.{UUID_A}.raw.zst",
        ]))
        restored = subprocess.run(["zstd", "-dc", str(self.out / f"{stem}.usr-arm64.{UUID_A}.raw.zst")],
                                  capture_output=True, check=True).stdout
        self.assertEqual(restored, (self.image_dir / f"{stem}.usr-arm64.{UUID_A}.raw").read_bytes())

    def test_manifest_lists_every_file_with_its_hash(self):
        self.build("26101701")
        self.publish("26101701")
        entries = self.manifest()
        self.assertEqual(set(entries), {p.name for p in self.out.iterdir()} - {"SHA256SUMS", "SHA256SUMS.gpg"})
        for name, digest in entries.items():
            self.assertEqual(digest, hashlib.sha256((self.out / name).read_bytes()).hexdigest(), name)

    def test_signature_verifies_against_the_image_keyring(self):
        self.build("26101701")
        self.publish("26101701")
        verify = ["gpgv", "--keyring", str(self.keyring), str(self.out / "SHA256SUMS.gpg"),
                  str(self.out / "SHA256SUMS")]
        subprocess.run(verify, capture_output=True, check=True)
        with open(self.out / "SHA256SUMS", "a") as f:
            f.write("0" * 64 + "  evil.efi\n")
        self.assertNotEqual(subprocess.run(verify, capture_output=True).returncode, 0)

    def test_catalog_carries_size_and_notes_per_release(self):
        self.build("26101701")
        self.publish("26101701")
        self.build("26101801", UUID_B, b"usr2")
        notes = self.case / "notes.txt"
        notes.write_text("Faster boot & <shell>\n\nFixes Wi-Fi\n")
        self.publish("26101801", "--notes", notes)
        root = ET.parse(self.out / "marathon-os.metainfo.xml").getroot()
        component = root.find("component")
        self.assertIsNotNone(component.find("bundle[@type='systemd'][@class='sysupdate']"))
        releases = {r.get("version"): r for r in component.iter("release")}
        self.assertEqual(list(releases), ["26101801", "26101701"])
        new = releases["26101801"]
        self.assertEqual([p.text for p in new.iter("p")], ["Faster boot & <shell>", "Fixes Wi-Fi"])
        payload = [p for p in self.out.iterdir() if p.name.startswith(f"{IMAGE_ID}_26101801.")
                   and not p.name.endswith(".notes")]
        self.assertEqual(int(new.find("artifacts/artifact/size[@type='download']").text),
                         sum(p.stat().st_size for p in payload))
        self.assertIsNone(releases["26101701"].find("description"))

    def test_notes_list_items_become_an_appstream_list(self):
        self.build("26101801")
        notes = self.case / "notes.txt"
        notes.write_text("What's new:\n- Updates arrive\n  in the background\n* Faster <boot>\n\n"
                         "Thanks for\ntesting.\n")
        self.publish("26101801", "--notes", notes)
        root = ET.parse(self.out / "marathon-os.metainfo.xml").getroot()
        description = root.find("component/releases/release/description")
        self.assertEqual([(e.tag, e.text) for e in description],
                         [("p", "What's new:"), ("ul", None), ("p", "Thanks for testing.")])
        self.assertEqual([li.text for li in description.find("ul")],
                         ["Updates arrive in the background", "Faster <boot>"])

    def test_keeps_the_newest_versions(self):
        for i, version in enumerate(["26101701", "26101801", "26101901"]):
            self.build(version, f"{i:032x}")
            self.publish(version)
        names = {p.name for p in self.out.iterdir()}
        self.assertFalse(any("26101701" in n for n in names), names)
        self.assertIn(f"{IMAGE_ID}_26101901.efi", names)
        self.assertIn(f"{IMAGE_ID}_26101801.efi", names)
        self.assertFalse(any("26101701" in n for n in self.manifest()))

    def test_refuses_republishing_or_going_backwards(self):
        self.build("26101801")
        self.publish("26101801")
        again = self.publish("26101801", check=False)
        self.assertNotEqual(again.returncode, 0)
        self.assertIn("already in the feed", again.stderr)
        self.build("26101701", UUID_B)
        older = self.publish("26101701", check=False)
        self.assertNotEqual(older.returncode, 0)
        self.assertIn("older than", older.stderr)

    def test_refuses_an_image_with_developer_ssh(self):
        self.build("26101701", dev=True)
        result = self.publish("26101701", check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("MARATHON_DEV_SSH_KEY", result.stderr)
        self.assertFalse((self.out / "SHA256SUMS").exists())

    def test_refuses_a_single_partition_image(self):
        stem = f"{IMAGE_ID}_26101701"
        (self.image_dir / f"{stem}.efi").write_bytes(b"MZ")
        (self.image_dir / f"{stem}.root-arm64.{UUID_A}.raw").write_bytes(b"root")
        result = self.publish("26101701", check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("MARATHON_IMAGE_LAYOUT=ab", result.stderr)
        self.assertFalse((self.out / "SHA256SUMS").exists())


class PiPublishTest(FeedCase):
    image_id = PI_IMAGE_ID

    def test_feed_holds_the_boot_and_root_slots(self):
        self.build_pi("26101701")
        self.publish("26101701")
        stem = f"{PI_IMAGE_ID}_26101701"
        self.assertEqual(sorted(p.name for p in self.out.iterdir()), sorted([
            "SHA256SUMS", "SHA256SUMS.gpg", "marathon-os.metainfo.xml",
            f"{stem}.boot.{UUID_A}.raw.zst",
            f"{stem}.root.{UUID_A}.raw.zst",
        ]))

    def test_keeps_the_newest_versions_and_refuses_going_backwards(self):
        for i, version in enumerate(["26101701", "26101801", "26101901"]):
            self.build_pi(version, f"{i:032x}")
            self.publish(version)
        names = {p.name for p in self.out.iterdir()}
        self.assertFalse(any("26101701" in n for n in names), names)
        self.assertTrue(any("26101801.boot." in n for n in names), names)
        self.build_pi("26101801", UUID_B)
        older = self.publish("26101801", check=False)
        self.assertIn("already in the feed", older.stderr)

    def test_refuses_a_boot_slot_without_its_root(self):
        self.build_pi("26101701")
        (self.image_dir / f"{PI_IMAGE_ID}_26101701.root.{UUID_A}.raw").unlink()
        result = self.publish("26101701", check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("no root slot image", result.stderr)


@unittest.skipUnless(SYSUPDATE.exists(), "needs systemd-sysupdate")
class SysupdateTest(FeedCase):
    """The image's own transfer definitions, run by systemd-sysupdate."""

    def serve(self):
        handler = functools.partial(QuietHandler, directory=str(self.feed))
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        return f"http://127.0.0.1:{server.server_port}"

    def device(self, url):
        root = self.case / "root"
        (root / "usr/lib/sysupdate.d").mkdir(parents=True)
        (root / "etc").mkdir()
        (root / "boot/EFI/Linux").mkdir(parents=True)
        (root / "usr/lib/os-release").write_text(
            "ID=postmarketos\nIMAGE_ID=qemu-aarch64\nVARIANT_ID=marathon\nVERSION_ID=edge\n"
            "IMAGE_VERSION=26101701\n")
        (root / "boot/EFI/Linux" / f"{IMAGE_ID}_26101701.efi").write_bytes(b"MZ")
        # Partitions need a real disk; the UKI transfer is the one sysupdate
        # can run unprivileged.
        template = (TRANSFERS / "marathon-20-uki.transfer.in").read_text()
        (root / "usr/lib/sysupdate.d/marathon-20-uki.transfer").write_text(
            template.replace("@MARATHON_OTA_URL@", url))
        return root

    def sysupdate(self, root, *args):
        env = dict(os.environ, SYSTEMD_ESP_PATH="/boot", SYSTEMD_RELAX_ESP_CHECKS="1",
                   SYSTEMD_RELAX_XBOOTLDR_CHECKS="1", SYSTEMD_LOG_LEVEL="info")
        return subprocess.run([str(SYSUPDATE), f"--root={root}", "--sync=no", *args],
                              capture_output=True, text=True, env=env)

    def test_installs_the_new_uki_with_boot_counting(self):
        self.build("26101801")
        self.publish("26101801")
        root = self.device(self.serve())
        check = self.sysupdate(root, "--verify=no", "check-new")
        self.assertEqual(check.returncode, 0, check.stderr)
        self.assertEqual(check.stdout.strip(), "26101801")
        update = self.sysupdate(root, "--verify=no", "update")
        self.assertEqual(update.returncode, 0, update.stderr)
        installed = sorted(p.name for p in (root / "boot/EFI/Linux").iterdir())
        self.assertEqual(installed, [f"{IMAGE_ID}_26101701.efi", f"{IMAGE_ID}_26101801+3-0.efi"])
        self.assertEqual((root / "boot/EFI/Linux" / f"{IMAGE_ID}_26101801+3-0.efi").read_bytes(),
                         b"MZ26101801")

    def test_refuses_a_feed_signed_by_an_untrusted_key(self):
        # The host keyring does not hold the test key, as a device's would
        # not hold an attacker's.
        self.build("26101801")
        self.publish("26101801")
        root = self.device(self.serve())
        check = self.sysupdate(root, "check-new")
        self.assertNotEqual(check.returncode, 0)
        self.assertIn("Signature verification failed", check.stderr)
        self.assertEqual(len(list((root / "boot/EFI/Linux").iterdir())), 1)


@unittest.skipUnless(SYSUPDATE.exists() and shutil.which("sfdisk"), "needs systemd-sysupdate and sfdisk")
class PiSysupdateTest(SysupdateTest):
    """The Pi transfers writing slot partitions of a GPT disk image."""

    image_id = PI_IMAGE_ID
    test_installs_the_new_uki_with_boot_counting = None
    test_refuses_a_feed_signed_by_an_untrusted_key = None

    def device(self, url, running="26101701", first="26101701"):
        root = self.case / "root"
        (root / "usr/lib/sysupdate.d").mkdir(parents=True)
        (root / "etc").mkdir()
        (root / "usr/lib/os-release").write_text(
            "ID=postmarketos\nIMAGE_ID=raspberry-pi5\nVARIANT_ID=marathon\nVERSION_ID=edge\n"
            f"IMAGE_VERSION={running}\n")
        disk = root / "disk.raw"
        with open(disk, "wb") as f:
            f.truncate(32 << 20)
        # mkosi.repart.ab-pi in miniature.
        layout = (
            "label: gpt\n"
            'start=2048, size=2048, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name="marathon_autoboot"\n'
            f'size=2048, type={BOOT_TYPE}, name="marathon_{first}_boot"\n'
            f'size=2048, type={BOOT_TYPE}, name="_empty"\n'
            f'size=4096, type={ROOT_TYPE}, name="marathon_{first}_root"\n'
            f'size=4096, type={ROOT_TYPE}, name="_empty"\n'
            'size=2048, type=4D21B016-B534-45C2-A9FB-5C16E091FD2D, name="marathon_data"\n')
        subprocess.run(["sfdisk", "-q", str(disk)], input=layout, text=True, check=True)
        for t in PI_TRANSFERS.glob("*.transfer.in"):
            text = t.read_text().replace("@MARATHON_OTA_URL@", url).replace("Path=auto", "Path=/disk.raw")
            (root / "usr/lib/sysupdate.d" / t.name.removesuffix(".in")).write_text(text)
        return root

    def table(self, root):
        dump = json.loads(subprocess.run(["sfdisk", "--json", str(root / "disk.raw")],
                                         capture_output=True, text=True, check=True).stdout)
        return [(p["name"], p["type"], p["start"]) for p in dump["partitiontable"]["partitions"]]

    def slot(self, root, start, size):
        with open(root / "disk.raw", "rb") as f:
            f.seek(start * 512)
            return f.read(size)

    def test_writes_the_free_slot_pair_and_labels_it(self):
        self.build_pi("26101801")
        self.publish("26101801")
        root = self.device(self.serve())
        check = self.sysupdate(root, "--verify=no", "check-new")
        self.assertEqual(check.stdout.strip(), "26101801", check.stderr)
        update = self.sysupdate(root, "--verify=no", "update")
        self.assertEqual(update.returncode, 0, update.stderr)
        table = self.table(root)
        self.assertEqual([name for name, _, _ in table], [
            "marathon_autoboot", "marathon_26101701_boot", "marathon_26101801_boot",
            "marathon_26101701_root", "marathon_26101801_root", "marathon_data"])
        self.assertEqual([t for _, t, _ in table][1:5], [BOOT_TYPE, BOOT_TYPE, ROOT_TYPE, ROOT_TYPE])
        stem = f"{PI_IMAGE_ID}_26101801"
        boot = (self.image_dir / f"{stem}.boot.{UUID_A}.raw").read_bytes()
        rootfs = (self.image_dir / f"{stem}.root.{UUID_A}.raw").read_bytes()
        self.assertEqual(self.slot(root, table[2][2], len(boot)), boot)
        self.assertEqual(self.slot(root, table[4][2], len(rootfs)), rootfs)

    def test_never_overwrites_the_running_slot(self):
        self.build_pi("26101801")
        self.publish("26101801")
        url = self.serve()
        root = self.device(url, running="26101801")
        # Booted 26101801 from the second pair; 26101701 is the other one.
        subprocess.run(["sfdisk", "-q", "--part-label", str(root / "disk.raw"), "3", "marathon_26101801_boot"],
                       check=True)
        subprocess.run(["sfdisk", "-q", "--part-label", str(root / "disk.raw"), "5", "marathon_26101801_root"],
                       check=True)
        self.build_pi("26101901", UUID_B, b"new")
        self.publish("26101901")
        update = self.sysupdate(root, "--verify=no", "update")
        self.assertEqual(update.returncode, 0, update.stderr)
        names = [name for name, _, _ in self.table(root)]
        self.assertEqual(names[1:5], ["marathon_26101901_boot", "marathon_26101801_boot",
                                      "marathon_26101901_root", "marathon_26101801_root"])


class Q25Feed(FeedCase):
    image_id = Q25_IMAGE_ID

    def build_q25(self, version, payload=b"root", dev=False):
        # build-zinwa-q25-image.sh's <image-id>_<version>.ext4, mostly holes.
        return self.filesystem(self.image_dir / f"{self.image_id}_{version}.ext4",
                               payload + version.encode(), size="8M", dev=dev)


class Q25PublishTest(Q25Feed):
    def test_feed_holds_the_compressed_root_file(self):
        self.build_q25("26110201")
        self.publish("26110201")
        stem = f"{Q25_IMAGE_ID}_26110201"
        self.assertEqual(sorted(p.name for p in self.out.iterdir()), sorted([
            "SHA256SUMS", "SHA256SUMS.gpg", "marathon-os.metainfo.xml", f"{stem}.ext4.zst"]))

    def test_refuses_a_root_with_developer_ssh(self):
        self.build_q25("26110201", dev=True)
        result = self.publish("26110201", check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("MARATHON_DEV_SSH_KEY", result.stderr)

    def test_refuses_a_root_it_cannot_read(self):
        (self.image_dir / f"{Q25_IMAGE_ID}_26110201.ext4").write_bytes(b"not ext4" * 1024)
        result = self.publish("26110201", check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cannot read", result.stderr)

    def test_keeps_the_newest_versions_and_refuses_going_backwards(self):
        for version in ["26110101", "26110201", "26110301"]:
            self.build_q25(version)
            self.publish(version)
        names = {p.name for p in self.out.iterdir()}
        self.assertEqual({n for n in names if n.endswith(".ext4.zst")},
                         {f"{Q25_IMAGE_ID}_26110201.ext4.zst", f"{Q25_IMAGE_ID}_26110301.ext4.zst"})
        older = self.publish("26110201", check=False)
        self.assertIn("already in the feed", older.stderr)


@unittest.skipUnless(SYSUPDATE.exists(), "needs systemd-sysupdate")
class Q25SysupdateTest(Q25Feed, SysupdateTest):
    """The Q25 transfer writing root files onto the carrier."""

    test_installs_the_new_uki_with_boot_counting = None
    test_refuses_a_feed_signed_by_an_untrusted_key = None

    def device(self, url, running="26110101", instances=()):
        root = self.case / "root"
        (root / "usr/lib/sysupdate.d").mkdir(parents=True)
        (root / "etc").mkdir()
        (root / "usr/lib/os-release").write_text(
            "ID=nura\nIMAGE_ID=zinwa-q25\nVARIANT_ID=marathon\nVERSION_ID=edge\n"
            f"IMAGE_VERSION={running}\n")
        images = root / ".q25-carrier/root/var/lib/marathon/images"
        images.mkdir(parents=True)
        # The root flashed by hand, and /home, are not sysupdate's.
        (images / "q25-duranium-20261101-85f6c974.ext4").write_bytes(b"by hand")
        (images / "home.luks").write_bytes(b"luks")
        for version in instances:
            (images / f"{Q25_IMAGE_ID}_{version}.ext4").write_bytes(version.encode())
        for t in Q25_TRANSFERS.glob("*.transfer.in"):
            (root / "usr/lib/sysupdate.d" / t.name.removesuffix(".in")).write_text(
                t.read_text().replace("@MARATHON_OTA_URL@", url))
        return root, images

    def test_writes_the_root_file_beside_the_running_one(self):
        built = self.build_q25("26110201")
        self.publish("26110201")
        root, images = self.device(self.serve())
        check = self.sysupdate(root, "--verify=no", "check-new")
        self.assertEqual(check.stdout.strip(), "26110201", check.stderr)
        update = self.sysupdate(root, "--verify=no", "update")
        self.assertEqual(update.returncode, 0, update.stderr)
        new = images / f"{Q25_IMAGE_ID}_26110201.ext4"
        self.assertEqual(sorted(p.name for p in images.iterdir()),
                         sorted(["home.luks", "q25-duranium-20261101-85f6c974.ext4", new.name]))
        self.assertEqual(new.read_bytes(), built.read_bytes())
        self.assertEqual(new.stat().st_mode & 0o777, 0o600)
        listed = json.loads(self.sysupdate(root, "--json=short", "--offline", "list").stdout)
        self.assertEqual(listed["current"], "26110201")

    def test_keeps_two_roots_and_never_the_running_one(self):
        self.build_q25("26110301")
        self.publish("26110301")
        # Booted 26110201, the newest; 26110101 is the fallback before it.
        root, images = self.device(self.serve(), running="26110201", instances=("26110101", "26110201"))
        update = self.sysupdate(root, "--verify=no", "update")
        self.assertEqual(update.returncode, 0, update.stderr)
        self.assertEqual(sorted(p.name for p in images.iterdir() if p.name.startswith(Q25_IMAGE_ID)),
                         [f"{Q25_IMAGE_ID}_26110201.ext4", f"{Q25_IMAGE_ID}_26110301.ext4"])
        self.assertEqual((images / f"{Q25_IMAGE_ID}_26110201.ext4").read_bytes(), b"26110201")
        self.assertTrue((images / "q25-duranium-20261101-85f6c974.ext4").exists())


@unittest.skipUnless(shutil.which("gpg") and shutil.which("gpgv"), "needs gpg and gpgv")
class SignInstallCase(unittest.TestCase):
    """sign-install against a stand-in for GitHub's release API."""

    SUMS = "q.SHA256SUMS"

    @classmethod
    def setUpClass(cls):
        loader = importlib.machinery.SourceFileLoader("marathon_ota", str(TOOL))
        cls.ota = importlib.util.module_from_spec(importlib.util.spec_from_loader("marathon_ota", loader))
        loader.exec_module(cls.ota)
        cls.tmp = Path(tempfile.mkdtemp())
        cls.gnupg = cls.tmp / "gnupg"
        cls.pubkey = cls.tmp / "marathon-ota.asc"
        FeedCase.run_tool("keygen", "--gnupghome", cls.gnupg, "--export", cls.pubkey)

    @classmethod
    def tearDownClass(cls):
        subprocess.run(["gpgconf", "--homedir", str(cls.gnupg), "--kill", "all"],
                       stderr=subprocess.DEVNULL, check=False)
        shutil.rmtree(cls.tmp)

    def setUp(self):
        self.files = {"q.userdata.img.zst": b"image", "u-boot-q25.bin": b"uboot"}
        self.sums = "".join(f"{hashlib.sha256(b).hexdigest()}  {n}\n" for n, b in self.files.items()).encode()
        self.uploaded = {}

    def assets(self):
        out = [{"name": n, "digest": "sha256:" + hashlib.sha256(b).hexdigest()}
               for n, b in {**self.files, self.SUMS: self.sums, **self.uploaded}.items()]
        return json.dumps({"assets": out})

    def gh(self, *args, **_):
        if args[0] == "api":
            return SimpleNamespace(stdout=self.assets())
        if args[:2] == ("release", "download"):
            (Path(args[args.index("--dir") + 1]) / self.SUMS).write_bytes(self.sums)
        elif args[:2] == ("release", "upload"):
            self.uploaded[Path(args[-1]).name] = Path(args[-1]).read_bytes()
        return SimpleNamespace(stdout="")

    def served(self, url):
        name = url.rsplit("/", 1)[1]
        return self.sums if name == self.SUMS else self.uploaded.get(name)

    def sign(self):
        args = SimpleNamespace(github="o/r", tag="zinwa-q25/1", gnupghome=self.gnupg, key=None,
                               pubkey=self.pubkey)
        with unittest.mock.patch.object(self.ota, "gh", self.gh), \
                unittest.mock.patch.object(self.ota, "served", self.served):
            self.ota.sign_install(args)

    def test_uploads_a_signature_that_verifies(self):
        self.sign()
        self.assertEqual(list(self.uploaded), [self.SUMS + ".gpg"])
        sig = self.tmp / "sig"
        sig.write_bytes(self.uploaded[self.SUMS + ".gpg"])
        manifest = self.tmp / "manifest"
        manifest.write_bytes(self.sums)
        self.assertTrue(self.ota.verifies(sig.read_bytes(), manifest, self.pubkey, self.tmp))

    def test_a_signed_release_is_left_as_it_is(self):
        self.sign()
        first = dict(self.uploaded)
        self.sign()
        self.assertEqual(self.uploaded, first)

    def test_refuses_a_file_that_does_not_match_the_list(self):
        self.files["u-boot-q25.bin"] = b"other"
        with self.assertRaises(SystemExit):
            self.sign()
        self.assertEqual(self.uploaded, {})

    def test_refuses_a_file_missing_from_the_list(self):
        self.sums = self.sums.splitlines(keepends=True)[0]
        with self.assertRaises(SystemExit):
            self.sign()
        self.assertEqual(self.uploaded, {})


LAYER_TOOL = Path(__file__).resolve().parents[1] / "layers" / "marathon-layer"
LAYER_TRANSFERS = Path(__file__).resolve().parents[2] / "packaging" / "ota" / "layers"
SYSTEM_ID = "marathon-system_marathon_edge"
DEVICE_ID = "minimal-mp01-device_marathon_edge"
SBIN = os.pathsep.join([os.environ.get("PATH", ""), "/usr/sbin", "/sbin"])


@unittest.skipUnless(shutil.which("veritysetup", path=SBIN), "needs veritysetup")
class LayerFeed(FeedCase):
    """A split device's feeds: the system image and its device layer."""

    def layer(self, kind, version, level=1, system_min=None, dev=False, files=None):
        ident = {"system": "marathon-system", "device": "minimal-mp01"}[kind]
        tree = Path(tempfile.mkdtemp(dir=self.case))
        (tree / "usr/lib/apk/db").mkdir(parents=True)
        (tree / "usr/lib/apk/db/installed").write_text("P:mesa\nV:26.2.8-r100\n\n")
        (tree / "usr/share").mkdir()
        (tree / "usr/share/payload").write_bytes(kind.encode() + version.encode())
        for rel, data in (files or {}).items():
            (tree / rel).parent.mkdir(parents=True, exist_ok=True)
            (tree / rel).write_bytes(data)
        if dev:
            (tree / "usr/share/factory/root/.ssh").mkdir(parents=True)
            (tree / "usr/share/factory/root/.ssh/authorized_keys").write_text("ssh-ed25519 AAAA dev\n")
        image_id = SYSTEM_ID if kind == "system" else DEVICE_ID
        out = self.case / image_id / f"{image_id}_{version}.erofs"
        cmd = [sys.executable, str(LAYER_TOOL), "make", "--tree", str(tree), "--kind", kind, "--id", ident,
               "--version", version, "--out", str(out)] + (["--system-min", system_min] if system_min else [])
        subprocess.run(cmd, check=True, capture_output=True, env={**os.environ, "TMPDIR": str(self.case)})
        if level != 1:
            # The trailer's level, as a later platform would write it.
            data = out.read_bytes().replace(b"PLATFORM_LEVEL=1\n", f"PLATFORM_LEVEL={level}\n".encode(), 1)
            out.write_bytes(data)
        return out

    def publish_layer(self, image, *extra, check=True):
        version = image.stem.rsplit("_", 1)[1]
        return self.run_tool("publish", "--image-dir", image.parent, "--version", version,
                             "--feed", self.feed, "--gnupghome", self.gnupg, *extra, check=check)



class LayerPublishTest(LayerFeed):
    def test_feeds_hold_the_compressed_layer_and_its_trailer(self):
        self.publish_layer(self.layer("device", "26121901"))
        self.publish_layer(self.layer("system", "26121902"))
        system = self.feed / SYSTEM_ID
        self.assertEqual(sorted(p.name for p in system.iterdir()), sorted([
            "SHA256SUMS", "SHA256SUMS.gpg", "marathon-os.metainfo.xml",
            f"{SYSTEM_ID}_26121902.erofs.zst", f"{SYSTEM_ID}_26121902.layer"]))
        self.assertIn(f"{SYSTEM_ID}_26121902.layer", (system / "SHA256SUMS").read_text())
        self.assertIn("KIND=system\n", (system / f"{SYSTEM_ID}_26121902.layer").read_text())
        component = ET.parse(self.feed / DEVICE_ID / "marathon-os.metainfo.xml").getroot().find("component")
        values = {v.get("key"): v.text for v in component.iter("value")}
        self.assertEqual(values, {"marathon:platform-level:26121901": "1", "marathon:system-min:26121901": "26121901"})
        size = int(component.find("releases/release/artifacts/artifact/size").text)
        self.assertEqual(size, (self.feed / DEVICE_ID / f"{DEVICE_ID}_26121901.erofs.zst").stat().st_size)

    def test_refuses_a_system_no_device_layer_runs(self):
        self.publish_layer(self.layer("device", "26121901"))
        r = self.publish_layer(self.layer("system", "26121902", level=2), check=False)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn(f"no {DEVICE_ID} layer runs system 26121902", r.stderr)
        self.assertIn("platform level 1 is below the system's 2", r.stderr)
        self.assertFalse((self.feed / SYSTEM_ID / f"{SYSTEM_ID}_26121902.erofs.zst").exists())
        self.publish_layer(self.layer("device", "26121903", level=2, system_min="26121902"))
        self.publish_layer(self.layer("system", "26121902", level=2))

    def test_refuses_a_system_older_than_every_layer_needs(self):
        self.publish_layer(self.layer("device", "26121903"))
        r = self.publish_layer(self.layer("system", "26121902"), check=False)
        self.assertIn("it needs system 26121903 or newer", r.stderr)

    def test_refuses_a_system_with_developer_ssh(self):
        r = self.publish_layer(self.layer("system", "26121902", dev=True), check=False)
        self.assertIn("MARATHON_DEV_SSH_KEY", r.stderr)

    def test_a_device_layer_needs_its_packages_in_the_system(self):
        ota = importlib.machinery.SourceFileLoader("marathon_ota", str(TOOL))
        module = importlib.util.module_from_spec(importlib.util.spec_from_loader(ota.name, ota))
        ota.exec_module(module)
        layer = module.layer_tool()
        system = {"VERSION": "26121902", "PLATFORM_LEVEL": "1"}
        device = {"PLATFORM_LEVEL": "1", "SYSTEM_MIN": "26121901", "REQUIRES": "mesa=26.2.8-r100"}
        packages = {"mesa": {"version": "26.2.8-r100"}}
        self.assertIsNone(layer.fits(system, device, packages))
        self.assertEqual(layer.fits(system, device, {"mesa": {"version": "26.3.2-r0"}}),
                         "it needs mesa=26.2.8-r100; the system has 26.3.2-r0")


@unittest.skipUnless(SYSUPDATE.exists() and shutil.which("veritysetup", path=SBIN),
                     "needs systemd-sysupdate and veritysetup")
class LayerSysupdateTest(LayerFeed, SysupdateTest):
    """The split transfers: the system image as the host target, the device
    layer as the component "device", both files on the carrier."""

    test_installs_the_new_uki_with_boot_counting = None
    test_refuses_a_feed_signed_by_an_untrusted_key = None

    def device(self, url, running="26121801", device_running="26121801", instances=()):
        root = self.case / "root"
        (root / "etc").mkdir(parents=True)
        (root / "usr/lib").mkdir(parents=True)
        (root / "usr/lib/os-release").write_text(
            "ID=postmarketos\nIMAGE_ID=marathon-system\nVARIANT_ID=marathon\nVERSION_ID=edge\n"
            f"IMAGE_VERSION={running}\n")
        images = root / ".mp01-carrier/root/var/lib/marathon/images"
        images.mkdir(parents=True)
        (images / "home.luks").write_bytes(b"luks")
        for name in instances:
            (images / f"{name}.erofs").write_bytes(name.encode())
        for d in ("sysupdate.d", "sysupdate.device.d"):
            (root / "usr/lib" / d).mkdir(parents=True)
            for t in (LAYER_TRANSFERS / d).glob("*.transfer.in"):
                (root / "usr/lib" / d / t.name.removesuffix(".in")).write_text(
                    t.read_text().replace("@MARATHON_OTA_URL@", url).replace("@CARRIER_NAME@", "mp01")
                    .replace("@CARRIER_LAYER@", "minimal-mp01-device").replace("@LAYER_VERSION@", device_running))
        return root, images

    def test_installs_the_system_and_the_device_layer_separately(self):
        device = self.layer("device", "26121901")
        system = self.layer("system", "26121902")
        self.publish_layer(device)
        self.publish_layer(system)
        root, images = self.device(self.serve())
        check = self.sysupdate(root, "--verify=no", "check-new")
        self.assertEqual(check.stdout.strip(), "26121902", check.stderr)
        self.assertEqual(self.sysupdate(root, "--verify=no", "update").returncode, 0)
        self.assertEqual(sorted(p.name for p in images.iterdir()), ["home.luks", system.name])
        dev = self.sysupdate(root, "--verify=no", "--component=device", "update")
        self.assertEqual(dev.returncode, 0, dev.stderr)
        self.assertEqual(sorted(p.name for p in images.iterdir()), sorted(["home.luks", system.name, device.name]))
        self.assertEqual((images / device.name).read_bytes(), device.read_bytes())
        self.assertEqual((images / device.name).stat().st_mode & 0o777, 0o600)
        components = json.loads(self.sysupdate(root, "--json=short", "components").stdout)
        self.assertIn("device", components["components"])

    def test_a_new_device_layer_never_replaces_the_running_one(self):
        self.publish_layer(self.layer("device", "26121903"))
        # Running 26121801; 26121902 was installed but never booted.
        root, images = self.device(self.serve(), device_running="26121801",
                                   instances=(f"{DEVICE_ID}_26121801", f"{DEVICE_ID}_26121902"))
        update = self.sysupdate(root, "--verify=no", "--component=device", "update")
        self.assertEqual(update.returncode, 0, update.stderr)
        self.assertEqual(sorted(p.name for p in images.iterdir() if p.name.startswith(DEVICE_ID)),
                         [f"{DEVICE_ID}_26121801.erofs", f"{DEVICE_ID}_26121903.erofs"])


CARRIER_PKG = Path(__file__).resolve().parents[2] / "packaging" / "packages" / "marathon-carrier"
MP01_ID = "minimal-mp01_marathon_edge"
MP01_CONF = ("CARRIER_NAME=mp01\nCARRIER_DTB=mediatek/mp01.dtb\n"
             "CARRIER_CMDLINE=/usr/lib/kernel-cmdline.d/50-device-minimal-mp01.conf\n")
MP01_BOOT = {"boot/linux.efi": b"kernel", "boot/initramfs": b"initramfs", "boot/dtbs/mediatek/mp01.dtb": b"dtb",
             "usr/lib/kernel-cmdline.d/50-device-minimal-mp01.conf": b"console=tty0 quiet\n"}


def os_release(image_id, version):
    return f"ID=postmarketos\nIMAGE_ID={image_id}\nVARIANT_ID=marathon\nVERSION_ID=edge\nIMAGE_VERSION={version}\n"


def render(template, url, version=""):
    return (template.read_text().replace("@MARATHON_OTA_URL@", url).replace("@CARRIER_NAME@", "mp01")
            .replace("@CARRIER_LAYER@", "minimal-mp01-device").replace("@LAYER_VERSION@", version))


class BridgeFeed(LayerFeed):
    """A carrier device's legacy feed beside its layer feeds."""

    image_id = MP01_ID

    def bridge(self, version, carrier=True):
        """The bridge root as a layered build makes it: its own kernel, the
        split transfers, and a carrier.conf naming the device layer."""
        tree = Path(tempfile.mkdtemp(dir=self.case))
        files = {**MP01_BOOT,
                 "usr/lib/os-release": os_release("minimal-mp01", version).encode(),
                 "etc/shadow": b"root:*:1::::::\n",
                 "usr/share/marathon/carrier.conf": (MP01_CONF + "CARRIER_LAYER=minimal-mp01-device\n").encode(),
                 "usr/lib/sysupdate.d/marathon-10-system.transfer":
                     render(LAYER_TRANSFERS / "sysupdate.d/marathon-10-system.transfer.in", self.url).encode(),
                 "usr/lib/sysupdate.device.d/marathon-10-device.transfer":
                     render(LAYER_TRANSFERS / "sysupdate.device.d/marathon-10-device.transfer.in", self.url,
                            version).encode()}
        if carrier:
            for name in ("marathon-carrier-root-install", "marathon-carrier-bridge"):
                files[f"usr/libexec/marathon/{name}"] = (CARRIER_PKG / name).read_bytes()
        for rel, data in files.items():
            (tree / rel).parent.mkdir(parents=True, exist_ok=True)
            (tree / rel).write_bytes(data)
        return self.ext4(tree, self.image_dir / f"{MP01_ID}_{version}.ext4")

    def ext4(self, tree, path):
        subprocess.run(["mkfs.ext4", "-q", "-d", str(tree), str(path), "4M"], capture_output=True, check=True)
        return path

    def pair(self, system, device):
        self.publish_layer(self.layer("device", device, files=MP01_BOOT))
        self.publish_layer(self.layer("system", system, files={
            "usr/lib/os-release": os_release("marathon-system", system).encode(),
            "etc/shadow": b"root:*:1::::::\n"}))


class BridgePublishTest(BridgeFeed):
    """marathon-ota publishes a bridge root only beside a pair it can move to."""

    image_id = MP01_ID

    def setUp(self):
        super().setUp()
        self.url = "http://feed.invalid"

    def test_refuses_a_bridge_before_its_pair(self):
        self.bridge("26121901")
        r = self.publish("26121901", check=False)
        self.assertIn(f"no {SYSTEM_ID} newer than 26121901", r.stderr)
        self.assertFalse((self.out / f"{MP01_ID}_26121901.ext4.zst").exists())

    def test_refuses_a_bridge_as_new_as_its_pair(self):
        # Settings would offer the version the phone already runs.
        self.pair("26121901", "26121901")
        self.bridge("26121901")
        self.assertIn(f"no {SYSTEM_ID} newer than 26121901", self.publish("26121901", check=False).stderr)

    def test_refuses_a_bridge_whose_system_no_device_layer_runs(self):
        self.publish_layer(self.layer("system", "26121902"))
        self.publish_layer(self.layer("device", "26121903", system_min="26121903", files=MP01_BOOT))
        self.bridge("26121901")
        r = self.publish("26121901", check=False)
        self.assertIn(f"no {DEVICE_ID} layer in", r.stderr)
        self.assertIn("runs system 26121902", r.stderr)

    def test_refuses_a_root_with_the_split_transfers_but_no_marathon_carrier(self):
        # The Q25, until it runs marathon-carrier (#589).
        self.pair("26121902", "26121902")
        self.bridge("26121901", carrier=False)
        r = self.publish("26121901", check=False)
        self.assertIn("not marathon-carrier's bridge", r.stderr)

    def test_publishes_a_bridge_beside_its_pair(self):
        self.pair("26121902", "26121902")
        self.bridge("26121901")
        self.publish("26121901")
        self.assertTrue((self.out / f"{MP01_ID}_26121901.ext4.zst").is_file())


CARRIER_TRANSFERS = Path(__file__).resolve().parents[2] / "packaging" / "ota" / "carrier" / "sysupdate.d"
ROOT_INSTALL = CARRIER_PKG / "marathon-carrier-root-install"
# The arm's loop mounts, as links to each image's tree beside it, and its
# bind mount of the running pair's layer.
LOOP_MOUNT = ('#!/bin/sh\ncase "$1 $2" in\n'
              '"-o loop") rmdir "$4" && ln -s "$3.d" "$4" ;;\n'
              '"-t erofs") rmdir "$6" && ln -s "$5.d" "$6" ;;\n'
              '"--bind --make-private") rmdir "$4" && ln -s "$3" "$4" ;;\n'
              '*) exit 1 ;;\nesac\n')
LOOP_UMOUNT = '#!/bin/sh\nfor m; do rm "$m"; done\n'



@unittest.skipUnless(SYSUPDATE.exists() and shutil.which("veritysetup", path=SBIN) and shutil.which("fsck.erofs"),
                     "needs systemd-sysupdate, veritysetup and fsck.erofs")
class BridgeTest(BridgeFeed, SysupdateTest):
    """A phone on a whole root moves to a pair through a bridge release
    (docs/design/SYSTEM_DEVICE_SPLIT.md, Migration): the bridge root the
    old way, then the system image Settings installs and the device layer
    the bridge fetches, armed with the bridge as the fallback."""

    test_installs_the_new_uki_with_boot_counting = None
    test_refuses_a_feed_signed_by_an_untrusted_key = None
    def setUp(self):
        super().setUp()
        self.feed.mkdir()
        self.url = self.serve()
        self.phone = self.case / "phone"
        self.esp = self.case / "esp"
        self.bin = self.case / "bin"
        self.bin.mkdir()
        for name, text in (("mount", LOOP_MOUNT), ("umount", LOOP_UMOUNT)):
            (self.bin / name).write_text(text)
            (self.bin / name).chmod(0o755)
        wrapper = self.bin / "sysupdate"
        wrapper.write_text(f'#!/bin/sh\nexec {SYSUPDATE} --root={self.phone} --sync=no --verify=no "$@"\n')
        wrapper.chmod(0o755)

    def phone_on(self, version):
        """An MP01 on whole root `version`, updating from the legacy feed."""
        images = self.phone / ".mp01-carrier/root/var/lib/marathon/images"
        images.mkdir(parents=True)
        (images / "home.luks").write_bytes(b"luks")
        (images / f"{MP01_ID}_{version}.ext4").write_bytes(b"the whole root")
        (self.phone / "usr/lib/sysupdate.d").mkdir(parents=True)
        (self.phone / "usr/lib/os-release").write_text(os_release("minimal-mp01", version))
        (self.phone / "usr/lib/sysupdate.d/marathon-10-carrier-root.transfer").write_text(
            render(CARRIER_TRANSFERS / "marathon-10-carrier-root.transfer.in", self.url))
        (self.phone / "usr/share/marathon").mkdir(parents=True)
        (self.phone / "usr/share/marathon/carrier.conf").write_text(MP01_CONF)
        for rel, text in (("etc/os-release", os_release("minimal-mp01", version)),
                          ("etc/machine-id", "a" * 32 + "\n"),
                          ("etc/shadow", "root:$6$pw:1::::::\n"),
                          ("etc/NetworkManager/system-connections/Home.nmconnection", "[connection]\nid=Home\n"),
                          ("var/lib/bluetooth/0A:91/info", "paired\n")):
            (self.phone / rel).parent.mkdir(parents=True, exist_ok=True)
            (self.phone / rel).write_text(text)
        (self.phone / "run").mkdir()
        entries = self.esp / "loader/entries"
        entries.mkdir(parents=True)
        (self.esp / "loader/loader.conf").write_text("default marathon-mp01-*\n")
        entry = entries / f"marathon-mp01-b-{MP01_ID}_{version}.conf"
        entry.write_text(f"title Marathon\nlinux /linux.efi\ninitrd /initramfs\noptions console=tty0 pmos_boot_uuid=F362 "
                         f"mp01.rootfs_file=/var/lib/marathon/images/{MP01_ID}_{version}.ext4\n"
                         f"sort-key marathon-mp01\nversion {version}\n")
        self.boot(entry)
        return images

    def boot(self, entry):
        """Boot `entry`, as systemd-boot would, and bless it."""
        options = next(line for line in entry.read_text().splitlines() if line.startswith("options "))
        (self.phone / "proc").mkdir(exist_ok=True)
        (self.phone / "proc/cmdline").write_text("initrd=\\initramfs " + options.removeprefix("options ") + "\n")
        blessed = entry.with_name(re.sub(r"\+[0-9-]+\.conf$", ".conf", entry.name))
        entry.rename(blessed)
        return blessed

    def run_as(self, conf_root, *args):
        """marathon-carrier-root-install as the running root ships it."""
        cmd = ["sh", str(conf_root / "usr/libexec/marathon/marathon-carrier-root-install")
               if (conf_root / "usr/libexec/marathon/marathon-carrier-root-install").exists() else str(ROOT_INSTALL),
               "--conf", str(conf_root / "usr/share/marathon/carrier.conf"), "--esp", str(self.esp),
               "--carrier", str(self.phone / ".mp01-carrier/root"), "--root", str(self.phone), "--no-remount", *args]
        return subprocess.run(cmd, capture_output=True, text=True, env=dict(os.environ, PATH=f"{self.bin}:{os.environ['PATH']}"))

    def extract(self, image):
        """What the arm's loop mount of `image` shows."""
        tree = Path(f"{image}.d")
        tree.mkdir()
        if image.suffix == ".ext4":
            subprocess.run(["debugfs", "-R", f"rdump / {tree}", str(image)], capture_output=True, check=True)
        else:
            subprocess.run(["fsck.erofs", f"--extract={tree}", "--no-preserve", str(image)], capture_output=True, check=True)
        return tree

    def entries(self):
        return sorted(p.name for p in (self.esp / "loader/entries").iterdir())

    def test_a_whole_root_moves_to_a_pair_through_the_bridge(self):
        images = self.phone_on("26121801")
        self.pair("26121902", "26121902")
        self.bridge("26121901")
        self.publish("26121901")

        # 1. The bridge, the old way: the root transfer, armed by the old root.
        self.assertEqual(self.sysupdate(self.phone, "--verify=no", "check-new").stdout.strip(), "26121901")
        self.assertEqual(self.sysupdate(self.phone, "--verify=no", "update").returncode, 0)
        bridge_root = self.extract(images / f"{MP01_ID}_26121901.ext4")
        armed = self.run_as(self.phone, "arm")
        self.assertEqual(armed.returncode, 0, armed.stderr)
        bridge = self.esp / f"loader/entries/marathon-mp01-b-{MP01_ID}_26121901+3.conf"
        self.assertTrue(bridge.is_file(), self.entries())
        self.assertTrue((self.esp / f"mp01-boot/{MP01_ID}_26121901/linux.efi").is_file())

        # 2. The bridge boots: its own transfers, carrier.conf and arm.
        bridge = self.boot(bridge)
        shutil.rmtree(self.phone / "usr")
        shutil.copytree(bridge_root / "usr", self.phone / "usr", symlinks=True)
        shutil.copy(bridge_root / "usr/lib/os-release", self.phone / "etc/os-release")
        listed = json.loads(self.sysupdate(self.phone, "--json=short", "components").stdout)
        self.assertIn("device", listed["components"])

        # 3. Settings offers the pair's system, a newer version than the
        # bridge, and installs it; with no device layer yet it is not armed.
        self.assertEqual(self.sysupdate(self.phone, "--verify=no", "check-new").stdout.strip(), "26121902")
        self.assertEqual(self.sysupdate(self.phone, "--verify=no", "update").returncode, 0)
        armed = self.run_as(self.phone, "arm")
        self.assertEqual(armed.returncode, 0, armed.stderr)
        self.assertEqual((self.phone / "run/marathon-update-arm-failed").read_text(),
                         "version=26121902\nreason=device\n")

        # 4. The bridge fetches the device layer; the next arm pairs them.
        env = dict(os.environ, MARATHON_CARRIER_BRIDGE_ROOT=str(self.phone), MARATHON_SYSUPDATE=str(self.bin / "sysupdate"),
                   SYSTEMD_ESP_PATH="/boot", SYSTEMD_RELAX_ESP_CHECKS="1", SYSTEMD_RELAX_XBOOTLDR_CHECKS="1")
        fetched = subprocess.run(["sh", str(self.phone / "usr/libexec/marathon/marathon-carrier-bridge")],
                                 capture_output=True, text=True, env=env)
        self.assertEqual(fetched.returncode, 0, fetched.stderr)
        system = images / f"{SYSTEM_ID}_26121902.erofs"
        device = images / f"{DEVICE_ID}_26121902.erofs"
        self.extract(system)
        self.extract(device)
        armed = self.run_as(self.phone, "arm")
        self.assertEqual(armed.returncode, 0, armed.stderr)
        self.assertFalse((self.phone / "run/marathon-update-arm-failed").exists())
        pair = self.esp / "loader/entries/marathon-mp01-b-26121902_26121902+3.conf"
        self.assertEqual(self.entries(), ["marathon-mp01-a-fallback.conf", pair.name])
        options = pair.read_text()
        for image, kind in ((system, "system"), (device, "device")):
            fields = dict(line.split("=", 1) for line in subprocess.run(
                [sys.executable, str(LAYER_TOOL), "info", str(image)], capture_output=True, text=True,
                check=True).stdout.splitlines())
            self.assertIn(f"mp01.{kind}=/var/lib/marathon/images/{image.name} "
                          f"mp01.{kind}_hash={fields['ROOT_HASH']}:{fields['HASH_OFFSET']}", options)
            subprocess.run([shutil.which("veritysetup", path=SBIN), "verify", f"--hash-offset={fields['HASH_OFFSET']}",
                            f"--data-blocks={fields['DATA_BLOCKS']}", str(image), str(image), fields["ROOT_HASH"]],
                           check=True, capture_output=True)
        self.assertIn("mp01.rootfs_file=/var/lib/marathon/images/" + f"{MP01_ID}_26121901.ext4",
                      (self.esp / "loader/entries/marathon-mp01-a-fallback.conf").read_text())
        upper = self.phone / ".mp01-carrier/root/var/lib/marathon/state/26121902_26121902/upper"
        self.assertEqual((upper / "etc/machine-id").read_text(), "a" * 32 + "\n")
        self.assertEqual((upper / "etc/shadow").read_text(), "root:$6$pw:1::::::\n")
        self.assertTrue((upper / "etc/NetworkManager/system-connections/Home.nmconnection").is_file())
        self.assertTrue((upper / "var/lib/bluetooth/0A:91/info").is_file())
        # The whole root before the bridge has no entry left, so it goes.
        self.assertEqual(sorted(p.name for p in images.iterdir() if not p.name.endswith(".d")),
                         sorted(["home.luks", f"{MP01_ID}_26121901.ext4", system.name, device.name]))

        # 5. The pair fails its tries: back on the bridge, which arms no
        # pair twice and moves at the next update.
        failed = pair.rename(pair.with_name("marathon-mp01-b-26121902_26121902+0-3.conf"))
        self.boot(self.esp / "loader/entries/marathon-mp01-a-fallback.conf")
        self.assertIn("was armed before", self.run_as(self.phone, "arm").stdout)
        self.assertTrue(failed.exists())
        self.pair("26121903", "26121903")
        self.assertEqual(self.sysupdate(self.phone, "--verify=no", "update").returncode, 0)
        self.assertEqual(subprocess.run(["sh", str(self.phone / "usr/libexec/marathon/marathon-carrier-bridge")],
                                        capture_output=True, env=env).returncode, 0)
        for v in (SYSTEM_ID, DEVICE_ID):
            self.extract(images / f"{v}_26121903.erofs")
        armed = self.run_as(self.phone, "arm")
        self.assertEqual(armed.returncode, 0, armed.stderr)
        pair = self.esp / "loader/entries/marathon-mp01-b-26121903_26121903+3.conf"
        self.assertEqual(self.entries(), ["marathon-mp01-a-fallback.conf", pair.name])
        self.assertIn(f"{MP01_ID}_26121901.ext4", (self.esp / "loader/entries/marathon-mp01-a-fallback.conf").read_text())

        # 6. Once the pair has booted, the next pair's arm drops the bridge.
        pair = self.boot(pair)
        (self.phone / "etc/os-release").write_text(os_release("marathon-system", "26121903"))
        self.publish_layer(self.layer("system", "26121904", files={
            "usr/lib/os-release": os_release("marathon-system", "26121904").encode()}))
        self.assertEqual(self.sysupdate(self.phone, "--verify=no", "update").returncode, 0)
        self.extract(images / f"{SYSTEM_ID}_26121904.erofs")
        (self.phone / ".marathon").mkdir()
        (self.phone / ".marathon/device").symlink_to(Path(f"{images / DEVICE_ID}_26121903.erofs.d"))
        armed = self.run_as(self.phone, "arm")
        self.assertEqual(armed.returncode, 0, armed.stderr)
        self.assertEqual(self.entries(), ["marathon-mp01-a-fallback.conf", "marathon-mp01-b-26121904_26121903+3.conf"])
        self.assertIn("mp01.system=", (self.esp / "loader/entries/marathon-mp01-a-fallback.conf").read_text())
        self.assertFalse((images / f"{MP01_ID}_26121901.ext4").exists())
        self.assertFalse((self.esp / f"mp01-boot/{MP01_ID}_26121901").exists())
        self.assertEqual(sorted(p.name for p in images.iterdir() if p.suffix in (".ext4", ".luks")), ["home.luks"])

if __name__ == "__main__":
    unittest.main()
