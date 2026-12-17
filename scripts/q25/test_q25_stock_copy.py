#!/usr/bin/env python3
"""q25-stock-copy against fake md1img and super partitions with real ext4 file systems."""
import io
import json
import os
import shutil
import struct
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[2] / 'packaging/packages/q25-modem/q25-stock-copy'
MiB = 1 << 20
DAEMONS = ('volte_stack', 'volte_ua', 'volte_imcb', 'volte_imsm_93')
FP = 'Xelex/Xelex10_Ultra/Xelex10_Ultra:14/20240427/UP1v:user/release-keys'


def elf32(needed):
    """A 32-bit ELF with one PT_LOAD over the whole file and a PT_DYNAMIC naming NEEDED."""
    strtab = b'\0' + b''.join(n.encode() + b'\0' for n in needed)
    dyn_at = 52 + 2 * 32
    dyn = b''.join(struct.pack('<iI', 1, 1 + sum(len(n) + 1 for n in needed[:i])) for i in range(len(needed)))
    dyn += struct.pack('<iI', 5, 0) + struct.pack('<iI', 0, 0)
    str_at = dyn_at + len(dyn)
    dyn = dyn.replace(struct.pack('<iI', 5, 0), struct.pack('<iI', 5, str_at))
    size = str_at + len(strtab)
    head = b'\x7fELF\x01\x01\x01' + bytes(9) + struct.pack('<HHIIIIIHHHHHH', 3, 40, 1, 0, 52, 0, 0, 52, 32, 2, 40, 0, 0)
    phdrs = struct.pack('<IIIIIIII', 1, 0, 0, 0, size, size, 5, 4096)
    phdrs += struct.pack('<IIIIIIII', 2, dyn_at, dyn_at, dyn_at, len(dyn), len(dyn), 6, 4)
    return head + phdrs + dyn + strtab


def ext4(tree, size=8 * MiB):
    """An ext4 image holding TREE: path -> bytes, or ('link', target)."""
    with tempfile.TemporaryDirectory() as d:
        src = Path(d) / 'src'
        for path, body in tree.items():
            p = src / path.lstrip('/')
            p.parent.mkdir(parents=True, exist_ok=True)
            if isinstance(body, tuple):
                p.symlink_to(body[1])
            else:
                p.write_bytes(body)
        img = Path(d) / 'img'
        subprocess.run(['mkfs.ext4', '-q', '-F', '-d', str(src), str(img), str(size // 1024)], check=True)
        return img.read_bytes()


def runtime_apex():
    payload = ext4({'/bin/linker': elf32([]), '/bin/linker64': b'linker64', '/lib/bionic/libc.so': elf32([]),
                    '/lib/bionic/libm.so': elf32([]), '/etc/linker.config.pb': b'cfg'})
    out = io.BytesIO()
    with zipfile.ZipFile(out, 'w', zipfile.ZIP_STORED) as z:
        z.writestr('apex_payload.img', payload)
        z.writestr('apex_manifest.pb', b'm')
    return out.getvalue()


def system_tree(fingerprint=FP):
    return {'/system/build.prop': f'ro.system.build.fingerprint={fingerprint}\n'.encode(),
            '/system/bin/linker': ('link', '/apex/com.android.runtime/bin/linker'),
            '/system/bin/linker64': ('link', '/apex/com.android.runtime/bin/linker64'),
            '/system/lib/libc.so': ('link', '/apex/com.android.runtime/lib/bionic/libc.so'),
            '/system/lib/libm.so': ('link', '/apex/com.android.runtime/lib/bionic/libm.so'),
            '/system/lib/libbase.so': elf32(['libc.so', 'libm.so']),
            '/system/lib/libnetd_client.so': elf32(['libc.so']),
            '/system/lib/unrelated.so': b'not needed',
            '/system/apex/com.android.runtime.apex': runtime_apex()}


def vendor_tree(modem='MOLY.LR13.R2.MP.V85.3', fingerprint=FP, libmnl=True):
    tree = {'/build.prop': f'ro.vendor.build.fingerprint={fingerprint}\n'.encode(),
            '/etc/init/init.md_apps.rc': f'on post-fs\n    setprop ro.vendor.md_apps.load_verno "{modem}"\n'.encode(),
            '/lib/libvolte_core_shr.so': elf32(['libbase.so', 'libc.so']),
            '/lib/libcamera.so': b'not needed'}
    tree.update({f'/bin/{d}': elf32(['libvolte_core_shr.so', 'libc.so']) for d in DAEMONS})
    if libmnl:
        tree['/lib64/mt6789/libmnl.so'] = b'libmnl' * 100
    return tree


def md1img(version='MOLY.LR13.R2.MP.V85.3'):
    img = bytearray(64 << 10)
    img[:4] = b'\x88\x16\x88\x58'
    img[8:14] = b'md1rom'
    img[0x640:0x640 + 40] = b'TK_MD_MDBIN_PCB01_MT6789_S00.MOLY_LR13.b'
    img[0x6c0:0x6c0 + len(version)] = version.encode()
    return bytes(img)


def super_image(slots):
    """super with liblp metadata: SLOTS is [{name: image bytes or ('extents', [...])}] for slots 0 and 1."""
    meta_max, data = 64 << 10, bytearray()
    start = 4 * MiB
    metas = []
    for parts in slots:
        entries, extents = b'', b''
        for i, (name, body) in enumerate(parts.items()):
            if isinstance(body, tuple):
                runs = body[1]
            else:
                runs = [(start + len(data), len(body))]
                data += body + bytes(-len(body) % MiB)
            entries += struct.pack('<36sIIII', name.encode(), 1, len(extents) // 24, len(runs), 0)
            extents += b''.join(struct.pack('<QIQI', n // 512, 0, off // 512, 0) for off, n in runs)
        head = bytearray(256)
        struct.pack_into('<IHHI', head, 0, 0x414C5030, 10, 2, 256)
        struct.pack_into('<III', head, 80, 0, len(entries) // 52, 52)
        struct.pack_into('<III', head, 92, len(entries), len(extents) // 24, 24)
        metas.append(bytes(head) + entries + extents)
    img = bytearray(start + len(data))
    geo = struct.pack('<II32sIII', 0x616C4467, 52, bytes(32), meta_max, 2, 4096)
    img[4096:4096 + len(geo)] = geo
    for i, m in enumerate(metas):
        at = 4096 + 2 * 4096 + i * meta_max
        img[at:at + len(m)] = m
    img[start:] = data
    return bytes(img)


@unittest.skipUnless(shutil.which('mkfs.ext4') and shutil.which('debugfs'), 'needs e2fsprogs')
class StockCopy(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.parts, self.store, self.missing = root / 'parts', root / 'carrier/stock-firmware', root / 'run/missing'
        self.parts.mkdir()

    def phone(self, slot_a=None, slot_b=None, md1_a=md1img(), md1_b=None):
        slot_a = {'system_a': ext4(system_tree()), 'vendor_a': ext4(vendor_tree())} if slot_a is None else slot_a
        (self.parts / 'super').write_bytes(super_image([slot_a, slot_b or {}]))
        for slot, img in (('a', md1_a), ('b', md1_b)):
            if img is not None:
                (self.parts / f'md1img_{slot}').write_bytes(img)

    def run_copy(self, *args):
        env = {**os.environ, 'Q25_STOCK_PARTS': str(self.parts), 'Q25_STOCK_STORE': str(self.store),
               'Q25_STOCK_MISSING': str(self.missing),
               'MARATHON_PYTHON': str(SCRIPT.parents[1] / 'marathon-phone')}
        return subprocess.run([str(SCRIPT), *args], env=env, capture_output=True, text=True, check=True)

    def manifest(self):
        return json.loads((self.store / 'manifest.json').read_text())

    def test_an_intact_slot_is_copied_whole_once(self):
        self.phone()
        self.run_copy()
        m = self.manifest()
        self.assertEqual((m['slot'], m['missing'], m['md1img']), ('a', [], 'MOLY.LR13.R2.MP.V85.3'))
        self.assertEqual((m['vendor_fingerprint'], m['system_fingerprint']), (FP, FP))
        ims = self.store / 'ims'
        self.assertEqual((self.store / 'md1img.img').read_bytes(), md1img())
        self.assertEqual((self.store / 'gnss/libmnl.so').read_bytes(), b'libmnl' * 100)
        for d in DAEMONS:
            self.assertTrue((ims / f'vendor/bin/{d}').is_file())
        self.assertTrue((ims / 'vendor/lib/libvolte_core_shr.so').is_file())
        self.assertTrue((ims / 'system/system/lib/libbase.so').is_file())
        self.assertTrue((ims / 'system/system/lib/libnetd_client.so').is_file(), 'bionic loads it by name')
        self.assertEqual(os.readlink(ims / 'system/system/lib/libc.so'), '/apex/com.android.runtime/lib/bionic/libc.so')
        self.assertEqual(os.readlink(ims / 'system/system/bin/linker'), '/apex/com.android.runtime/bin/linker')
        self.assertFalse((ims / 'system/system/bin/linker64').exists(), 'the daemons are 32-bit')
        self.assertTrue((ims / 'runtime/lib/bionic/libm.so').is_file())
        self.assertTrue((ims / 'runtime/etc/linker.config.pb').is_file())
        self.assertFalse((ims / 'system/system/lib/unrelated.so').exists())
        self.assertFalse((ims / 'vendor/lib/libcamera.so').exists())
        self.assertFalse(self.missing.exists())
        self.assertIn('matches', self.run_copy('verify').stdout)
        before = (self.store / 'manifest.json').stat().st_mtime_ns
        (self.parts / 'super').write_bytes(b'\0' * 8192)
        self.run_copy()
        self.assertEqual((self.store / 'manifest.json').stat().st_mtime_ns, before, 'a complete copy is never redone')
        self.assertEqual(sorted(p.name for p in self.store.parent.iterdir()), ['stock-firmware'])

    def test_verify_finds_a_changed_file(self):
        self.phone()
        self.run_copy()
        (self.store / 'gnss/libmnl.so').write_bytes(b'x')
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_copy('verify')

    def test_an_overwritten_system_keeps_the_modem_and_says_ims_is_missing(self):
        self.phone(slot_a={'system_a': bytes(8 * MiB), 'vendor_a': ext4(vendor_tree())})
        err = self.run_copy().stderr
        self.assertIn('system_a holds no ext4 file system', err)
        m = self.manifest()
        self.assertEqual(m['missing'], ['ims'])
        self.assertTrue((self.store / 'md1img.img').is_file())
        self.assertTrue((self.store / 'gnss/libmnl.so').is_file())
        self.assertFalse((self.store / 'ims').exists())
        self.assertEqual(self.missing.read_text(), 'ims\n')
        # Android's partitions put right again: the next boot completes the copy.
        self.phone()
        self.run_copy()
        self.assertEqual(self.manifest()['missing'], [])
        self.assertTrue((self.store / 'ims/vendor/bin/volte_stack').is_file())
        self.assertFalse(self.missing.exists())

    def test_a_vendor_for_another_modem_build_is_refused(self):
        self.phone(slot_a={'system_a': ext4(system_tree()), 'vendor_a': ext4(vendor_tree(modem='MOLY.LR13.R2.MP.V90'))})
        err = self.run_copy().stderr
        self.assertIn('vendor_a is for modem MOLY.LR13.R2.MP.V90, but md1img_a holds MOLY.LR13.R2.MP.V85.3', err)
        self.assertEqual(self.manifest()['missing'], ['ims'])

    def test_a_system_from_another_build_is_refused(self):
        self.phone(slot_a={'system_a': ext4(system_tree(fingerprint='lineage/q25:15/x')), 'vendor_a': ext4(vendor_tree())})
        self.assertIn('are different builds', self.run_copy().stderr)
        self.assertEqual(self.manifest()['missing'], ['ims'])

    def test_the_other_slot_is_used_when_slot_a_is_gone(self):
        good = {'system_b': ext4(system_tree()), 'vendor_b': ext4(vendor_tree())}
        self.phone(slot_a={'system_a': bytes(MiB), 'vendor_a': bytes(MiB)}, slot_b=good,
                   md1_a=bytes(MiB), md1_b=md1img())
        err = self.run_copy().stderr
        self.assertIn('md1img_a holds no modem image', err)
        m = self.manifest()
        self.assertEqual((m['slot'], m['missing']), ('b', []))

    def test_a_slot_in_the_middle_of_an_update_is_not_read(self):
        a = {'system_a': ext4(system_tree()), 'vendor_a': ext4(vendor_tree())}
        b = {'system_b': ('extents', [(4 * MiB, MiB)]), 'vendor_b': ('extents', [(4 * MiB, MiB)]),
             'system_b-cow': ('extents', [(4 * MiB, MiB)])}
        self.phone(slot_a=a, slot_b=b, md1_b=md1img())
        self.run_copy()
        self.assertEqual(self.manifest()['slot'], 'a')
        self.phone(slot_a={'system_a': bytes(MiB)}, slot_b=b, md1_a=bytes(MiB), md1_b=md1img())
        shutil.rmtree(self.store)
        self.assertIn('system_b is in the middle of an Android update', self.run_copy().stderr)

    def test_a_vendor_without_libmnl_still_gives_ims(self):
        self.phone(slot_a={'system_a': ext4(system_tree()), 'vendor_a': ext4(vendor_tree(libmnl=False))})
        self.run_copy()
        self.assertEqual(self.manifest()['missing'], ['gnss'])
        self.assertEqual(self.missing.read_text(), 'gnss\n')

    def test_nothing_usable_copies_nothing_and_says_so(self):
        self.phone(slot_a={}, md1_a=None)
        self.assertIn('no slot holds the modem software', self.run_copy().stderr)
        self.assertFalse(self.store.exists())
        self.assertEqual(self.missing.read_text(), 'modem\nims\ngnss\n')


if __name__ == '__main__':
    unittest.main()
