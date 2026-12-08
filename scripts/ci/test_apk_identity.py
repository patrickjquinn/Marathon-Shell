#!/usr/bin/env python3
"""apk-identity, and fetch-packages placing CI's builds by identity."""
import base64
import gzip
import hashlib
import importlib.machinery
import importlib.util
import io
import tarfile
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, str(path))
    spec = importlib.util.spec_from_loader(name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


apk = load("apk_identity", HERE / "apk-identity")


def tar_gz(files):
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as t:
        for name, data in files.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            t.addfile(info, io.BytesIO(data))
    return gzip.compress(buf.getvalue(), mtime=0)


def make_apk(path, name, version, payload, signed=True):
    """An apk as abuild writes it: signature, control and data gzip members."""
    data = tar_gz({"usr/bin/" + name: payload})
    info = (f"pkgname = {name}\npkgver = {version}\n"
            f"datahash = {hashlib.sha256(data).hexdigest()}\n").encode()
    control = tar_gz({".PKGINFO": info})
    signature = tar_gz({".SIGN.RSA.key.rsa.pub": b"sig"}) if signed else b""
    path.write_bytes(signature + control + data)
    return "Q1" + base64.b64encode(hashlib.sha1(control).digest()).decode()


class Identity(unittest.TestCase):
    def test_identity_is_the_control_member_sha1(self):
        with tempfile.TemporaryDirectory() as d:
            for signed in (True, False):
                p = Path(d) / "marathon-shell-1.0.0-r598.apk"
                want = make_apk(p, "marathon-shell", "1.0.0-r598", b"new", signed)
                self.assertEqual(apk.identity(p), ("marathon-shell", "1.0.0-r598", want))

    def test_two_builds_of_one_version_differ(self):
        with tempfile.TemporaryDirectory() as d:
            a, b = Path(d) / "a.apk", Path(d) / "b.apk"
            make_apk(a, "marathon-shell", "1.0.0-r598", b"dec 6")
            make_apk(b, "marathon-shell", "1.0.0-r598", b"dec 8")
            self.assertEqual(apk.identity(a)[:2], apk.identity(b)[:2])
            self.assertNotEqual(apk.identity(a)[2], apk.identity(b)[2])


class Place(unittest.TestCase):
    def test_replaces_a_different_build_and_older_versions_only(self):
        fetch = load("fetch_packages", HERE / "fetch-packages")
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            dest, ci, tmp = root / "mkosi.packages", root / "ci", root / "tmp"
            for p in (dest, ci, tmp):
                p.mkdir()
            make_apk(dest / "deckard-0.1.0-r64.apk", "deckard", "0.1.0-r64", b"old")
            make_apk(dest / "deckard-images-23.2-r2.apk", "deckard-images", "23.2-r2", b"images")
            make_apk(dest / "marathon-shell-1.0.0-r598.apk", "marathon-shell", "1.0.0-r598", b"dec 6")
            same = make_apk(dest / "keel-silica-0.1.0-r24.apk", "keel-silica", "0.1.0-r24", b"keel")
            shell = make_apk(ci / "marathon-shell-1.0.0-r598.apk", "marathon-shell", "1.0.0-r598", b"dec 8")
            make_apk(ci / "deckard-0.1.0-r65.apk", "deckard", "0.1.0-r65", b"new")
            make_apk(ci / "keel-silica-0.1.0-r24.apk", "keel-silica", "0.1.0-r24", b"keel")
            tar = root / "group.tar"
            with tarfile.open(tar, "w") as t:
                for f in ci.iterdir():
                    t.add(f, arcname=f.name)
            fetch.place(tar, dest, tmp)
            self.assertEqual(sorted(p.name for p in dest.iterdir()), [
                "deckard-0.1.0-r65.apk", "deckard-images-23.2-r2.apk",
                "keel-silica-0.1.0-r24.apk", "marathon-shell-1.0.0-r598.apk"])
            self.assertEqual(apk.identity(dest / "marathon-shell-1.0.0-r598.apk")[2], shell)
            self.assertEqual(apk.identity(dest / "keel-silica-0.1.0-r24.apk")[2], same)


if __name__ == "__main__":
    unittest.main()
