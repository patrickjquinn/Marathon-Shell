#!/usr/bin/env python3
"""marathon-stock-firmware's list, metadata reading and choice of copy, on files."""
import hashlib
import importlib.machinery
import importlib.util
import os
import struct
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[2] / 'packaging/packages/marathon-phone/marathon-stock-firmware'
os.environ['MARATHON_PYTHON'] = str(SCRIPT.parent)
_loader = importlib.machinery.SourceFileLoader('stock_firmware', str(SCRIPT))
fw = importlib.util.module_from_spec(importlib.util.spec_from_loader('stock_firmware', _loader))
_loader.exec_module(fw)
lp = fw.marathon_lp

GOOD, OTHER = b'tested build', b'another build'
PIN = hashlib.sha256(GOOD).hexdigest()


def tmpdir(test):
    d = tempfile.TemporaryDirectory()
    test.addCleanup(d.cleanup)
    return Path(d.name)


def super_image(slots):
    """liblp metadata for SLOTS: one {name: [(offset, length)]} per slot."""
    meta_max = 16 << 10
    img = bytearray(4096 + 2 * 4096 + len(slots) * meta_max)
    struct.pack_into('<II32sIII', img, 4096, 0x616C4467, 52, bytes(32), meta_max, len(slots), 4096)
    for slot, parts in enumerate(slots):
        entries = extents = b''
        for name, runs in parts.items():
            entries += struct.pack('<36sIIII', name.encode(), 1, len(extents) // 24, len(runs), 0)
            extents += b''.join(struct.pack('<QIQI', r[1] // 512, r[2] if len(r) > 2 else 0, r[0] // 512, 0)
                                for r in runs)
        head = bytearray(256)
        struct.pack_into('<IHHI', head, 0, 0x414C5030, 10, 2, 256)
        struct.pack_into('<III', head, 80, 0, len(entries) // 52, 52)
        struct.pack_into('<III', head, 92, len(entries), len(extents) // 24, 24)
        meta = bytes(head) + entries + extents
        at = 4096 + 2 * 4096 + slot * meta_max
        img[at:at + len(meta)] = meta
    return bytes(img)


class Parse(unittest.TestCase):
    def test_sources_and_pins(self):
        sources, pins = fw.parse(f'# comment\nsource super/vendor_a firmware\n\n{PIN}  a/b.bin  # trailing\n')
        self.assertEqual(sources, [('super', 'vendor_a', 'firmware')])
        self.assertEqual(pins, {'a/b.bin': PIN})

    def test_rejects(self):
        for line in ('source vendor_a firmware', f'{PIN[:-1]}  x.bin', f'{PIN}  /etc/x', f'{PIN}  ../x', f'{PIN}'):
            with self.subTest(line=line), self.assertRaises(ValueError):
                fw.parse(line)


class Metadata(unittest.TestCase):
    def setUp(self):
        self.super = tmpdir(self) / 'super'

    def test_partitions_per_slot(self):
        # Android lists the other slot's partition without extents until an
        # update writes it; a multi-extent partition keeps its order.
        self.super.write_bytes(super_image([
            {'vendor_a': [(1 << 20, 4096), (3 << 20, 8192)], 'vendor_b': []},
            {'vendor_b': [(5 << 20, 4096)], 'zero_b': [(0, 4096, 1)]},
        ]))
        self.assertEqual(lp.partitions(str(self.super), 0),
                         {'vendor_a': [(1 << 20, 4096), (3 << 20, 8192)], 'vendor_b': []})
        self.assertEqual(lp.partitions(str(self.super), 1), {'vendor_b': [(5 << 20, 4096)], 'zero_b': [None]})

    def test_no_metadata(self):
        self.super.write_bytes(bytes(64 << 10))
        with self.assertRaisesRegex(ValueError, 'super holds no partition metadata'):
            lp.partitions(str(self.super), 0)

    def test_slot_of(self):
        self.assertEqual([lp.slot_of(n) for n in ('vendor_a', 'vendor_b', 'vendor', 'super')], [0, 1, 0, 0])


class Pick(unittest.TestCase):
    def setUp(self):
        self.root = tmpdir(self)

    def folder(self, name, files):
        d = self.root / name
        for f, body in files.items():
            (d / f).parent.mkdir(parents=True, exist_ok=True)
            (d / f).write_bytes(body)
        return name, str(d)

    def test_good_missing_and_mismatch(self):
        pins = {'good.bin': PIN, 'missing.bin': PIN, 'other.bin': PIN, 'sub/good.bin': PIN}
        found, other = fw.pick(pins, [self.folder('vendor_a', {'good.bin': GOOD, 'other.bin': OTHER,
                                                               'sub/good.bin': GOOD})])
        self.assertEqual(found, {'good.bin': ('vendor_a', GOOD), 'sub/good.bin': ('vendor_a', GOOD)})
        self.assertEqual(other, {'other.bin': ['vendor_a']})

    def test_later_source_has_the_pinned_build(self):
        found, other = fw.pick({'x.bin': PIN}, [self.folder('vendor_a', {'x.bin': OTHER}),
                                                self.folder('vendor_b', {'x.bin': GOOD})])
        self.assertEqual(found, {'x.bin': ('vendor_b', GOOD)})
        self.assertEqual(other, {'x.bin': ['vendor_a']})

    def test_stops_once_every_file_is_found(self):
        opened = []

        def folders():
            for name in ('vendor_a', 'vendor_b'):
                opened.append(name)
                yield self.folder(name, {'x.bin': GOOD})

        fw.pick({'x.bin': PIN}, folders())
        self.assertEqual(opened, ['vendor_a'])


class ServeAndReport(unittest.TestCase):
    def test_serve(self):
        dest = tmpdir(self)
        fw.serve({'a.bin': ('vendor_a', GOOD), 'mediatek/b.bin': ('vendor_a', GOOD)}, str(dest))
        self.assertEqual((dest / 'a.bin').read_bytes(), GOOD)
        self.assertEqual((dest / 'mediatek/b.bin').read_bytes(), GOOD)
        self.assertEqual(sorted(p.name for p in dest.rglob('*') if p.is_file()), ['a.bin', 'b.bin'])

    def test_report(self):
        shipped = tmpdir(self)
        (shipped / 'other.bin').write_bytes(GOOD)
        (shipped / 'missing.bin.zst').write_bytes(GOOD)
        pins = dict.fromkeys(('good.bin', 'other.bin', 'missing.bin', 'nowhere.bin'), PIN)
        lines = list(fw.report(pins, {'good.bin': ('super/vendor_a', GOOD)},
                               {'other.bin': ['super/vendor_a', 'super/vendor_b']}, str(shipped)))
        self.assertEqual(lines, [
            ('', "good.bin: the phone's, from super/vendor_a"),
            ('', "other.bin: Marathon's copy (another build on super/vendor_a, super/vendor_b)"),
            ('', "missing.bin: Marathon's copy (not on the phone)"),
            ('<4>', "nowhere.bin: no copy (not on the phone, and Marathon ships none)"),
        ])


def apkbuild_words(apkbuild, var):
    return apkbuild.split(f'{var}="', 1)[1].split('"', 1)[0].split()


class DeviceLists(unittest.TestCase):
    def test_every_pin_has_a_shipped_fallback(self):
        packages = SCRIPT.parents[1]
        lists = sorted(packages.glob('device-*-marathon/stock-firmware.list'))
        self.assertTrue(lists)
        for path in lists:
            with self.subTest(overlay=path.parent.name):
                sources, pins = fw.parse(path.read_text())
                self.assertTrue(sources)
                apkbuild = (path.parent / 'APKBUILD').read_text()
                self.assertIn('stock-firmware.list', apkbuild_words(apkbuild, 'source'))
                shipped = set()
                for dep in apkbuild_words(apkbuild, 'depends'):
                    dep_apkbuild = packages / dep.split('>')[0].split('=')[0] / 'APKBUILD'
                    if dep_apkbuild.is_file() and 'source="' in dep_apkbuild.read_text():
                        shipped |= set(apkbuild_words(dep_apkbuild.read_text(), 'source'))
                self.assertLessEqual(set(pins), shipped)


if __name__ == '__main__':
    unittest.main()
