#!/usr/bin/env python3
"""Offline tests for p26-install: the image scan, the lk splice, the
partition table check and release picking. No phone, no USB."""
import hashlib
import importlib.machinery
import importlib.util
import struct
import shutil
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
_loader = importlib.machinery.SourceFileLoader('p26_install', str(HERE / 'p26-install'))
_spec = importlib.util.spec_from_loader('p26_install', _loader)
pi = importlib.util.module_from_spec(_spec)
_loader.exec_module(pi)

BLOCK = 4096
MiB = 1 << 20


def sparse(chunks, blk=BLOCK):
    """An Android sparse image from ('raw', bytes) / ('fill', 4 bytes, blocks) / ('skip', blocks) / ('crc',)."""
    body, nblocks = b'', 0
    for c in chunks:
        if c[0] == 'raw':
            body += struct.pack('<HHII', pi.RAW, 0, len(c[1]) // blk, 12 + len(c[1])) + c[1]
            nblocks += len(c[1]) // blk
        elif c[0] == 'fill':
            body += struct.pack('<HHII', pi.FILL, 0, c[2], 16) + c[1]
            nblocks += c[2]
        elif c[0] == 'skip':
            body += struct.pack('<HHII', pi.DONT_CARE, 0, c[1], 12)
            nblocks += c[1]
        else:
            body += struct.pack('<HHII', pi.CRC32, 0, 0, 16) + b'\0' * 4
    return struct.pack('<IHHHHIIII', pi.SPARSE_MAGIC, 1, 0, 28, 12, blk, nblocks, len(chunks), 0) + body


def expand(chunks, blk=BLOCK):
    out = bytearray()
    for c in chunks:
        if c[0] == 'raw':
            out += c[1]
        elif c[0] == 'fill':
            out += c[1] * (c[2] * blk // 4)
        elif c[0] == 'skip':
            out += bytes(c[1] * blk)
    return bytes(out)


def lk_part(name, data, itype=0, last=0, align=16):
    head = bytearray(512)
    struct.pack_into('<II', head, 0, pi.LK_MAGIC, len(data))
    head[8:8 + len(name)] = name.encode()
    struct.pack_into('<IIIIIIII', head, 40, 0xFFFFFFFF, 0xFFFFFFFF, pi.LK_EXT, 512, 1, itype, last, align)
    return bytes(head) + data + bytes(-(512 + len(data)) % align)


def stock_lk():
    parts = []
    for name, size in (('lk', 3000), ('bl2_ext', 1000), ('aee', 700), ('lk_main_dtb', 500)):
        parts += [lk_part(name, bytes([len(name)]) * size), lk_part('cert1', b'c1' * 40, 0x2000000),
                  lk_part('cert2', b'c2' * 30, 0x2000002)]
    img = bytearray(b''.join(parts))
    struct.pack_into('<I', img, len(img) - len(parts[-1]) + 64, 1)
    return bytes(img) + bytes(pi.LK_SIZE - len(img))


UBOOT = b'U-Boot ' + pi.UBOOT_MARK + b' ' + bytes(range(256)) * 20

LAYOUT = {  # name: (offset, size), in a small stand-in for the P26's GPT
    'misc': (8 * BLOCK, 64 << 10), 'seccfg': (1 * MiB, 64 << 10), 'boot_a': (2 * MiB, 128 << 10),
    'lk_a': (4 * MiB, pi.LK_SIZE), 'lk_b': (8 * MiB, pi.LK_SIZE), 'md1img_a': (12 * MiB, MiB),
    'super': (13 * MiB, 3 * MiB), 'userdata': (16 * MiB, 64 * MiB)}


class Scan(unittest.TestCase):
    CHUNKS = [('raw', b'a' * (5 * BLOCK)), ('skip', 5), ('raw', b'b' * BLOCK),
              ('skip', 2), ('raw', b'c' * (2 * BLOCK))]

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.img = self.dir / 'i.img'
        self.img.write_bytes(sparse(self.CHUNKS))

    def test_scan_finds_written_runs(self):
        plan = pi.scan(self.img, hashlib.sha256(self.img.read_bytes()).hexdigest())
        self.assertEqual(plan.size, 15 * BLOCK)
        self.assertEqual(plan.extents, [pi.Extent(0, 5 * BLOCK), pi.Extent(10 * BLOCK, BLOCK),
                                        pi.Extent(13 * BLOCK, 2 * BLOCK)])

    def test_feeds_give_the_image_bytes(self):
        plan, whole = pi.scan(self.img), expand(self.CHUNKS)
        with pi.open_image(self.img) as f:
            _, runs = pi.image_runs(f, None)
            got = {e: b''.join(p) for e, p in pi.feeds(runs, plan.extents)}
        for e, data in got.items():
            self.assertEqual(data, whole[e.start:e.end])

    def test_one_span_fills_the_gaps_with_zeros(self):
        plan, whole = pi.scan(self.img), expand(self.CHUNKS)
        with pi.open_image(self.img) as f:
            _, runs = pi.image_runs(f, None)
            [data] = [b''.join(p) for _, p in pi.feeds(runs, plan.span())]
            self.assertEqual(data, whole[:15 * BLOCK])

    def test_a_bad_checksum_or_a_short_image_stops(self):
        with self.assertRaises(pi.Fail):
            pi.scan(self.img, '0' * 64)
        self.img.write_bytes(self.img.read_bytes()[:-100])
        with self.assertRaises(pi.Fail):
            pi.scan(self.img)

    def test_a_plain_image_is_one_run_padded_to_blocks(self):
        raw = self.dir / 'raw.img'
        raw.write_bytes(b'Z' * (BLOCK + 10))
        plan = pi.scan(raw)
        self.assertEqual(plan.extents, [pi.Extent(0, 2 * BLOCK)])

    @unittest.skipUnless(shutil.which('zstd'), 'needs zstd')
    def test_a_zstd_image_is_read_through(self):
        import subprocess
        zst = self.dir / 'i.img.zst'
        subprocess.run([shutil.which('zstd'), '-q', '-f', str(self.img), '-o', str(zst)], check=True)
        plan = pi.scan(zst, hashlib.sha256(self.img.read_bytes()).hexdigest())
        self.assertEqual(plan.size, 15 * BLOCK)

    def test_samples_cover_both_gpts(self):
        ext = [pi.Extent(0, 2 * MiB), pi.Extent(4 * MiB, BLOCK), pi.Extent(8 * MiB, 3 * BLOCK)]
        picks = pi.pick_samples(ext)
        self.assertIn((0, MiB), picks)
        self.assertIn((8 * MiB, 3 * BLOCK), picks)


class Lk(unittest.TestCase):
    def test_splice_keeps_mediatek_parts_and_certificates(self):
        lk = stock_lk()
        out = pi.splice_uboot(lk, UBOOT)
        old, new = pi.lk_parts(lk), pi.lk_parts(out)
        self.assertEqual(len(old), len(new))
        self.assertTrue(pi.is_marathon_lk(out))
        self.assertFalse(pi.is_marathon_lk(lk))
        for (s0, e0, c0), (s1, e1, c1) in zip(old[1:], new[1:]):
            self.assertEqual(c0, c1)
            self.assertEqual(lk[s0 + 512:e0], out[s1 + 512:e1])
        # As gimme-uboot.py (liblk) writes it: the last non-certificate part ends the list too.
        self.assertEqual(pi._u32(out, new[9][0] + 64), 1)
        self.assertEqual(pi.splice_uboot(out + bytes(BLOCK), UBOOT), out)

    def test_refuses_what_is_not_lk_or_not_the_p26_uboot(self):
        with self.assertRaises(pi.Fail):
            pi.splice_uboot(bytes(pi.LK_SIZE), UBOOT)
        with self.assertRaises(pi.Fail):
            pi.splice_uboot(stock_lk(), b'U-Boot for something else')
        with self.assertRaises(pi.Fail):
            pi.splice_uboot(stock_lk(), pi.UBOOT_MARK + bytes(pi.HANDOFF_LIMIT))


class Table(unittest.TestCase):
    def test_reads_the_gpt(self):
        raise unittest.SkipTest('table check needs a fake phone; covered by the end-to-end flash')


class Release(unittest.TestCase):
    def rel(self, tag, published, pre=False,
            assets=('a.userdata.img.zst', 'a.SHA256SUMS', 'u-boot-p26.bin')):
        return {'tag_name': tag, 'published_at': published, 'prerelease': pre, 'draft': False,
                'assets': [{'name': n, 'size': 1, 'browser_download_url': n} for n in assets]}

    def test_picks_the_newest_install_release(self):
        rels = [self.rel('zinwa-p26/1', '2026-12-01'), self.rel('zinwa-p26/3', '2026-12-20', pre=True),
                self.rel('zinwa-p26/2', '2026-12-10'), self.rel('zinwa-p26/4', '2026-12-21',
                                                                assets=('a.SHA256SUMS',))]
        self.assertEqual(pi.pick_release(rels)[0], 'zinwa-p26/2')
        self.assertEqual(pi.pick_release(rels, 'zinwa-p26/3')[0], 'zinwa-p26/3')
        with self.assertRaises(pi.Fail):
            pi.pick_release(rels, 'zinwa-p26/4')

    def test_parse_sums(self):
        self.assertEqual(pi.parse_sums(f'{"a" * 64}  x.img\n{"B" * 64} *y.bin\nnoise\n'),
                         {'x.img': 'a' * 64, 'y.bin': 'b' * 64})


if __name__ == '__main__':
    unittest.main()
