#!/usr/bin/env python3
import hashlib
import importlib.machinery
import importlib.util
import json
import re
import shutil
import struct
import subprocess
import tempfile
import unittest
import unittest.mock
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
_loader = importlib.machinery.SourceFileLoader('q25_install', str(HERE / 'q25-install'))
_spec = importlib.util.spec_from_loader('q25_install', _loader)
qi = importlib.util.module_from_spec(_spec)
_loader.exec_module(qi)

try:
    from mtkclient.Library.DA.xmlflash.xml_lib import DAXML
    from mtkclient.Library.DA.xmlflash.xml_cmd import XMLCmd
except ImportError:
    DAXML = None

BLOCK = 4096
MiB = 1 << 20


def sparse(chunks, blk=BLOCK):
    """An Android sparse image from ('raw', bytes) / ('fill', 4 bytes, blocks) / ('skip', blocks) / ('crc',)."""
    body, nblocks = b'', 0
    for c in chunks:
        if c[0] == 'raw':
            body += struct.pack('<HHII', qi.RAW, 0, len(c[1]) // blk, 12 + len(c[1])) + c[1]
            nblocks += len(c[1]) // blk
        elif c[0] == 'fill':
            body += struct.pack('<HHII', qi.FILL, 0, c[2], 16) + c[1]
            nblocks += c[2]
        elif c[0] == 'skip':
            body += struct.pack('<HHII', qi.DONT_CARE, 0, c[1], 12)
            nblocks += c[1]
        else:
            body += struct.pack('<HHII', qi.CRC32, 0, 0, 16) + b'\0' * 4
    return struct.pack('<IHHHHIIII', qi.SPARSE_MAGIC, 1, 0, 28, 12, blk, nblocks, len(chunks), 0) + body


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
    struct.pack_into('<II', head, 0, qi.LK_MAGIC, len(data))
    head[8:8 + len(name)] = name.encode()
    struct.pack_into('<IIIIIIII', head, 40, 0xFFFFFFFF, 0xFFFFFFFF, qi.LK_EXT, 512, 1, itype, last, align)
    return bytes(head) + data + bytes(-(512 + len(data)) % align)


def stock_lk():
    parts = []
    for name, size in (('lk', 3000), ('bl2_ext', 1000), ('aee', 700), ('lk_main_dtb', 500)):
        parts += [lk_part(name, bytes([len(name)]) * size), lk_part('cert1', b'c1' * 40, 0x2000000),
                  lk_part('cert2', b'c2' * 30, 0x2000002)]
    img = bytearray(b''.join(parts))
    struct.pack_into('<I', img, len(img) - len(parts[-1]) + 64, 1)
    return bytes(img) + bytes(qi.LK_SIZE - len(img))


UBOOT = b'U-Boot mt6789-q25 ' + bytes(range(256)) * 20

LAYOUT = {  # name: (offset, size), in a small stand-in for the Q25's GPT
    'misc': (8 * BLOCK, 64 << 10), 'seccfg': (1 * MiB, 64 << 10), 'boot_a': (2 * MiB, 128 << 10),
    'lk_a': (4 * MiB, qi.LK_SIZE), 'lk_b': (8 * MiB, qi.LK_SIZE), 'md1img_a': (12 * MiB, MiB),
    'super': (13 * MiB, 3 * MiB), 'userdata': (16 * MiB, 64 * MiB)}


def stock(store, system_ok=True, cow=False):
    """Android's slot a as Marathon finds it: md1img_a, and super listing system_a and vendor_a."""
    md1 = bytearray(BLOCK)
    md1[8:14] = b'md1rom'
    store.write(LAYOUT['md1img_a'][0], bytes(md1))
    sup = LAYOUT['super'][0]
    geo = struct.pack('<II32sIII', qi.LP_GEOMETRY_MAGIC, 52, bytes(32), 64 << 10, 2, BLOCK)
    store.write(sup + BLOCK, geo + bytes(BLOCK - len(geo)))
    names = ['system_a', 'vendor_a'] + (['system_a-cow'] if cow else [])
    parts = b''.join(struct.pack('<36sIIII', n.encode(), 1, i, 1, 0) for i, n in enumerate(names))
    extents = b''.join(struct.pack('<QIQI', 8, 0, (1 + i) * MiB // 512, 0) for i in range(len(names)))
    head = bytearray(256)
    struct.pack_into('<IHHI', head, 0, qi.LP_HEADER_MAGIC, 10, 2, 256)
    struct.pack_into('<III', head, 80, 0, len(names), 52)
    struct.pack_into('<III', head, 92, len(parts), len(names), 24)
    store.write(sup + 3 * BLOCK, bytes(head) + parts + extents + bytes(16 * BLOCK - 256 - len(parts) - len(extents)))
    for i in range(2):
        sb = bytearray(BLOCK)
        if system_ok or i:
            struct.pack_into('<H', sb, 1024 + 56, 0xEF53)
        store.write(sup + (1 + i) * MiB, bytes(sb))


def gpt(layout, disk_end):
    entries = bytearray(128 * 128)
    for i, (name, (off, size)) in enumerate(layout.items()):
        e = memoryview(entries)[i * 128:(i + 1) * 128]
        e[:16] = b'\x11' * 16
        e[16:32] = bytes([i + 1]) * 16
        struct.pack_into('<QQ', e, 32, off // BLOCK, (off + size) // BLOCK - 1)
        name16 = name.encode('utf-16-le')
        e[56:56 + len(name16)] = name16
    head = bytearray(BLOCK)
    head[:8] = b'EFI PART'
    struct.pack_into('<Q', head, 32, disk_end // BLOCK - 1)
    struct.pack_into('<QII', head, 72, 2, 128, 128)
    return bytes(BLOCK) + bytes(head) + bytes(entries)


class Store:
    """The phone's storage: 4 KiB blocks, unwritten ones read as 0xAA."""

    def __init__(self):
        self.blocks = {}

    def write(self, off, data):
        for i in range(0, len(data), BLOCK):
            self.blocks[(off + i) // BLOCK] = bytes(data[i:i + BLOCK])

    def read(self, off, n):
        return b''.join(self.blocks.get(b, b'\xaa' * BLOCK) for b in range(off // BLOCK, (off + n) // BLOCK))


class FakePhone:
    def __init__(self, store, log, one_write=False, lose_on_read=None, tail_lost=False):
        self.store, self.log, self.one_write, self.lose_on_read = store, log, one_write, lose_on_read
        self.tail_lost = tail_lost
        self.ident, self.hwcode, self.is_brom, self.boot_lu_size = 'abc123', qi.MT6789, False, 64 << 10
        self.wrote = self.dead = False
        self.reads = 0

    def read(self, off, n, lu='user'):
        self.reads += 1
        if self.dead or self.reads == self.lose_on_read:
            raise qi.SessionLost('read')
        return b'P' * n if lu == 'boot1' else self.store.read(off, n)

    def write(self, off, length, pieces, progress):
        if self.dead:
            raise qi.SessionLost('write')
        data = b''.join(pieces)
        assert len(data) == length
        self.store.write(off, data)
        self.log.append(('write', off, length))
        progress(length)
        self.wrote = True
        self.dead = self.one_write or self.tail_lost
        if self.tail_lost:
            raise qi.SessionLost('the phone did not finish the write')

    def reboot(self):
        if self.dead:
            raise qi.SessionLost('reboot')
        self.log.append(('reboot',))

    def close(self):
        self.log.append(('close',))


class QuietUi(qi.Ui):
    def __init__(self):
        self.text = []
        self.asked = []

    def say(self, text=''):
        self.text.append(text)

    def step(self, text):
        self.text.append(text)

    def ask(self, prompt):
        self.asked.append(prompt)
        return ''

    def progress(self, label, total):
        return _Bar()


class _Bar:
    def __call__(self, n):
        pass

    def end(self):
        pass


class Sparse(unittest.TestCase):
    CHUNKS = [('raw', b'G' * BLOCK * 2), ('fill', b'\1\2\3\4', 3), ('skip', 5), ('crc',),
              ('raw', b'R' * BLOCK), ('skip', 2), ('fill', b'\0\0\0\0', 2), ('skip', 1)]

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.img = self.dir / 'x.userdata.img'
        self.img.write_bytes(sparse(self.CHUNKS))

    def test_scan_finds_written_runs(self):
        plan = qi.scan(self.img, hashlib.sha256(self.img.read_bytes()).hexdigest())
        self.assertEqual(plan.size, 16 * BLOCK)
        self.assertEqual(plan.extents, [qi.Extent(0, 5 * BLOCK), qi.Extent(10 * BLOCK, BLOCK),
                                        qi.Extent(13 * BLOCK, 2 * BLOCK)])

    def test_feeds_give_the_image_bytes(self):
        plan, whole = qi.scan(self.img), expand(self.CHUNKS)
        with qi.open_image(self.img) as f:
            _, runs = qi.image_runs(f, None)
            got = {e: b''.join(p) for e, p in qi.feeds(runs, plan.extents)}
        for e, data in got.items():
            self.assertEqual(data, whole[e.start:e.end])

    def test_one_span_fills_the_gaps_with_zeros(self):
        plan, whole = qi.scan(self.img), expand(self.CHUNKS)
        with qi.open_image(self.img) as f:
            _, runs = qi.image_runs(f, None)
            [data] = [b''.join(p) for _, p in qi.feeds(runs, plan.span())]
            self.assertEqual(data, whole[:15 * BLOCK])

    def test_a_bad_checksum_or_a_short_image_stops(self):
        with self.assertRaises(qi.Fail):
            qi.scan(self.img, '0' * 64)
        self.img.write_bytes(self.img.read_bytes()[:-100])
        with self.assertRaises(qi.Fail):
            qi.scan(self.img)

    def test_a_plain_image_is_one_run_padded_to_blocks(self):
        raw = self.dir / 'raw.img'
        raw.write_bytes(b'Z' * (BLOCK + 10))
        plan = qi.scan(raw)
        self.assertEqual(plan.extents, [qi.Extent(0, 2 * BLOCK)])

    @unittest.skipUnless(shutil.which('zstd'), 'needs zstd')
    def test_a_zstd_image_is_read_through(self):
        subprocess.run(['zstd', '-q', str(self.img)], check=True)
        zst = self.dir / 'x.userdata.img.zst'
        self.assertEqual(qi.scan(zst, hashlib.sha256(self.img.read_bytes()).hexdigest()).size, 16 * BLOCK)

    def test_samples_cover_both_gpts(self):
        ext = [qi.Extent(0, 2 * MiB), qi.Extent(4 * MiB, BLOCK), qi.Extent(8 * MiB, 3 * BLOCK)]
        picks = qi.pick_samples(ext)
        self.assertIn((0, MiB), picks)
        self.assertIn((8 * MiB, 3 * BLOCK), picks)


class Lk(unittest.TestCase):
    def test_splice_keeps_mediatek_parts_and_certificates(self):
        lk = stock_lk()
        out = qi.splice_uboot(lk, UBOOT)
        old, new = qi.lk_parts(lk), qi.lk_parts(out)
        self.assertEqual(len(old), len(new))
        self.assertTrue(qi.is_marathon_lk(out))
        self.assertFalse(qi.is_marathon_lk(lk))
        for (s0, e0, c0), (s1, e1, c1) in zip(old[1:], new[1:]):
            self.assertEqual(c0, c1)
            self.assertEqual(lk[s0 + 512:e0], out[s1 + 512:e1])
        # As gimme-uboot.py (liblk) writes it: the last non-certificate part ends the list too.
        self.assertEqual(qi._u32(out, new[9][0] + 64), 1)
        self.assertEqual(qi.splice_uboot(out + bytes(BLOCK), UBOOT), out)

    def test_refuses_what_is_not_lk_or_not_the_q25_uboot(self):
        with self.assertRaises(qi.Fail):
            qi.splice_uboot(bytes(qi.LK_SIZE), UBOOT)
        with self.assertRaises(qi.Fail):
            qi.splice_uboot(stock_lk(), b'U-Boot for something else')
        with self.assertRaises(qi.Fail):
            qi.splice_uboot(stock_lk(), b'mt6789-q25' + bytes(qi.HANDOFF_LIMIT))


class Table(unittest.TestCase):
    def test_reads_the_gpt(self):
        store = Store()
        store.write(0, gpt(LAYOUT, 128 * MiB))
        t = qi.read_table(FakePhone(store, []))
        self.assertEqual(t.parts['lk_b'], qi.Part(8 * MiB, qi.LK_SIZE))
        self.assertEqual(t.primary, qi.Extent(0, 8 * BLOCK))
        self.assertEqual(t.backup, qi.Extent(80 * MiB, 48 * MiB))
        qi.check_q25(t, qi.MT6789, 64 * MiB)
        with self.assertRaises(qi.Fail):
            qi.check_q25(t, 0x1234)
        with self.assertRaises(qi.Fail):
            qi.check_q25(t, qi.MT6789, 65 * MiB)


class Release(unittest.TestCase):
    def rel(self, tag, published, pre=False,
            assets=('a.userdata.img.zst', 'a.SHA256SUMS', 'a.SHA256SUMS.gpg', 'u-boot-q25.bin')):
        return {'tag_name': tag, 'published_at': published, 'prerelease': pre, 'draft': False,
                'assets': [{'name': n, 'size': 1, 'browser_download_url': n} for n in assets]}

    def test_picks_the_newest_install_release(self):
        rels = [self.rel('zinwa-q25/1', '2026-11-01'), self.rel('zinwa-q25/3', '2026-11-20', pre=True),
                self.rel('zinwa-q25/2', '2026-11-10'), self.rel('stable/zinwa-q25_marathon_edge', '2026-11-22'),
                self.rel('zinwa-q25/4', '2026-11-21', assets=('a.SHA256SUMS',))]
        self.assertEqual(qi.pick_release(rels)[0], 'zinwa-q25/2')
        self.assertEqual(qi.pick_release(rels, 'zinwa-q25/3')[0], 'zinwa-q25/3')
        with self.assertRaises(qi.Fail):
            qi.pick_release(rels, 'zinwa-q25/4')
        self.assertEqual(qi.pick_release(rels)[4]['name'], 'a.SHA256SUMS.gpg')
        unsigned = self.rel('zinwa-q25/5', '2026-11-30', assets=('a.userdata.img.zst', 'a.SHA256SUMS', 'u-boot-q25.bin'))
        with self.assertRaises(qi.Fail):
            qi.pick_release(rels + [unsigned])

    def test_the_embedded_key_is_the_update_key(self):
        self.assertEqual(qi.RELEASE_KEY, (HERE.parents[1] / 'packaging/ota/marathon-ota.asc').read_text())

    def test_parse_sums(self):
        self.assertEqual(qi.parse_sums(f'{"a" * 64}  x.img\n{"B" * 64} *y.bin\nnoise\n'),
                         {'x.img': 'a' * 64, 'y.bin': 'b' * 64})


@unittest.skipUnless(shutil.which('gpg') and shutil.which('gpgv'), 'needs gpg and gpgv')
class Signature(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = Path(tempfile.mkdtemp())
        cls.keys = {}
        for who in ('release', 'other'):
            home = cls.tmp / who
            home.mkdir(mode=0o700)
            gpg = ['gpg', '--batch', '--quiet', '--homedir', str(home)]
            subprocess.run(gpg + ['--passphrase', '', '--pinentry-mode', 'loopback',
                                  '--quick-generate-key', f'{who} <{who}@example.com>', 'ed25519', 'sign', 'never'],
                           check=True)
            armored = subprocess.run(gpg + ['--armor', '--export'], capture_output=True, text=True, check=True).stdout
            cls.keys[who] = (gpg, armored)

    @classmethod
    def tearDownClass(cls):
        for who in cls.keys:
            subprocess.run(['gpgconf', '--homedir', str(cls.tmp / who), '--kill', 'all'], check=False)
        shutil.rmtree(cls.tmp)

    def signed(self, signer='release'):
        d = Path(tempfile.mkdtemp(dir=self.tmp))
        sums = d / 'a.SHA256SUMS'
        sums.write_text(f'{"a" * 64}  a.userdata.img.zst\n')
        subprocess.run(self.keys[signer][0] + ['--detach-sign', '-o', str(d / 'a.SHA256SUMS.gpg'), str(sums)],
                       check=True)
        return sums, d / 'a.SHA256SUMS.gpg'

    def test_a_good_signature(self):
        qi.check_signature(*self.signed(), key=self.keys['release'][1])

    def test_refuses_tampered_checksums(self):
        sums, sig = self.signed()
        sums.write_text(f'{"b" * 64}  a.userdata.img.zst\n')
        with self.assertRaises(qi.Fail):
            qi.check_signature(sums, sig, key=self.keys['release'][1])

    def test_refuses_another_key(self):
        with self.assertRaises(qi.Fail):
            qi.check_signature(*self.signed('other'), key=self.keys['release'][1])

    def test_refuses_a_missing_signature(self):
        sums, sig = self.signed()
        sig.unlink()
        with self.assertRaises(qi.Fail):
            qi.check_signature(sums, sig, key=self.keys['release'][1])

    def test_a_local_image_with_a_bad_signature_is_refused(self):
        sums, sig = self.signed('other')
        image = sums.with_name('a.userdata.img.zst')
        image.write_bytes(b'')
        with self.assertRaises(qi.Fail):
            qi.local_source(image, None)


def usb_dev(root, name, vid, pid, devnum=1):
    dev = Path(root) / name
    dev.mkdir(exist_ok=True)
    for f, v in (('idVendor', f'{vid:04x}'), ('idProduct', f'{pid:04x}'), ('devnum', str(devnum))):
        (dev / f).write_text(v + '\n')
    return dev


class Usb(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = self.tmp.name

    def test_waits_for_a_stale_session_to_be_unplugged(self):
        dev = usb_dev(self.root, '1-1', 0x0e8d, 0x2001)
        self.assertEqual(qi.download_devices(self.root), {('1-1', 1)})
        ui = QuietUi()
        qi.plug_in(ui, 2, self.root, sleep=lambda s: shutil.rmtree(dev))
        self.assertFalse(dev.exists())
        self.assertTrue(any('still connected' in t for t in ui.text))
        self.assertEqual(ui.asked, [], 'nothing waits for a phone that is "off": it never switches off')

    def test_a_restart_with_the_cable_in_ends_the_stale_session(self):
        usb_dev(self.root, '1-1', 0x0e8d, 0x2001, devnum=7)
        restarted = []

        def sleep(s):  # the phone restarts into the boot ROM on the same port
            usb_dev(self.root, '1-1', 0x0e8d, 0x0003, devnum=8)
            restarted.append(s)
        qi.plug_in(QuietUi(), 2, self.root, sleep=sleep)
        self.assertEqual(len(restarted), 1)

    def test_a_phone_already_in_download_mode_is_not_stale_at_first(self):
        usb_dev(self.root, '1-1', 0x0e8d, 0x0003)
        qi.plug_in(QuietUi(), 1, self.root, sleep=lambda s: self.fail('waited on a live phone'))

    def test_the_instructions_restart_the_phone_with_the_keys_held(self):
        ui = QuietUi()
        qi.plug_in(ui, 1, self.root)
        text = '\n'.join(ui.text)
        self.assertIn('BOTH volume keys', text)
        self.assertIn('hold the power key until the phone restarts', text)
        self.assertNotIn('until the phone is off', text)

    def test_a_started_phone_is_told_apart_from_download_mode(self):
        ui = QuietUi()
        w = qi.Watch(ui, self.root, quiet_after=30, every=60)
        usb_dev(self.root, '1-1', 0x0e8d, 0x0003)
        w.check(1)
        self.assertEqual(ui.text, [], 'the boot ROM is download mode')
        shutil.rmtree(Path(self.root) / '1-1')
        usb_dev(self.root, '1-1', *qi.USB_MARATHON)
        w.check(2)
        w.check(3)
        self.assertEqual(ui.text, [qi.BOOTED])
        shutil.rmtree(Path(self.root) / '1-1')
        w.check(4)
        usb_dev(self.root, '1-1', 0x0e8d, 0x201c)  # Android's MTP
        w.check(5)
        self.assertEqual(ui.text, [qi.BOOTED, qi.BOOTED])

    def test_a_silent_phone_gets_a_hint(self):
        ui = QuietUi()
        w = qi.Watch(ui, self.root, quiet_after=30, every=60)
        for t in (1, 29, 30, 31, 89, 90):
            w.check(t)
        self.assertEqual(ui.text, [qi.QUIET, qi.QUIET])

    def test_the_watch_thread_stops(self):
        with qi.Watch(QuietUi(), self.root) as w:
            pass
        self.assertFalse(w.thread.is_alive())


class Flow(unittest.TestCase):
    CHUNKS = [('raw', b'G' * BLOCK * 3), ('skip', 50), ('raw', b'D' * BLOCK * 4), ('fill', b'\7\7\7\7', 8),
              ('skip', 20), ('raw', b'T' * BLOCK)]

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.store = Store()
        self.store.write(0, gpt(LAYOUT, 128 * MiB))
        self.store.write(LAYOUT['lk_a'][0], stock_lk())
        self.store.write(LAYOUT['lk_b'][0], stock_lk()[:-BLOCK] + b'B' * BLOCK)
        stock(self.store)
        self.image = self.dir / 'm.userdata.img'
        self.image.write_bytes(sparse(self.CHUNKS))
        self.args = SimpleNamespace(backup_dir=self.dir / 'backups', from_backup=None, yes=False)
        self.log = []

    def job(self):
        return qi.Job(self.args, self.image, qi.scan(self.image), UBOOT)

    def run_install(self, **phone):
        phones = []

        def opener(ui, attempt):
            phones.append(FakePhone(self.store, self.log, **phone))
            return phones[-1]
        job = self.job()
        return qi.run_sessions(QuietUi(), job, qi.install_session, opener), job, len(phones)

    def ud(self, off, n):
        return self.store.read(LAYOUT['userdata'][0] + off, n)

    def check_installed(self):
        lk = qi.pad_block(qi.splice_uboot(stock_lk(), UBOOT))
        self.assertEqual(self.store.read(LAYOUT['lk_a'][0], len(lk)), lk)
        self.assertEqual(self.store.read(LAYOUT['lk_b'][0], len(lk)), lk)
        whole = expand(self.CHUNKS)
        self.assertEqual(self.ud(0, 3 * BLOCK), whole[:3 * BLOCK])
        self.assertEqual(self.ud(53 * BLOCK, 12 * BLOCK), whole[53 * BLOCK:65 * BLOCK])
        self.assertEqual(self.ud(85 * BLOCK, BLOCK), whole[85 * BLOCK:86 * BLOCK])

    def writes(self):
        names = {v[0]: k for k, v in LAYOUT.items()}
        return [names.get(e[1], 'userdata') for e in self.log if e[0] == 'write']

    def test_one_session_backs_up_then_writes_lk_before_userdata(self):
        rebooted, job, sessions = self.run_install()
        self.assertTrue(rebooted)
        self.assertEqual(sessions, 1)
        self.assertEqual(self.writes(), ['lk_a', 'lk_b', 'userdata', 'userdata', 'userdata'])
        self.assertIn(('reboot',), self.log)
        self.check_installed()
        self.assertEqual(self.ud(3 * BLOCK, BLOCK), b'\xaa' * BLOCK, 'DONT_CARE blocks are left alone')
        [bdir] = (self.dir / 'backups/q25-abc123').glob('2*')
        manifest = json.loads((bdir / 'manifest.json').read_text())
        self.assertTrue(manifest['complete'] and manifest['lk_a_is_stock'])
        self.assertEqual((bdir / 'lk_a.bin').read_bytes(), stock_lk())
        sums = qi.parse_sums((bdir / 'SHA256SUMS').read_text())
        self.assertEqual(set(sums), {f'{n}.bin' for n in ('gpt-primary', 'gpt-backup', 'lk_a', 'lk_b', 'boot_a',
                                                           'seccfg', 'preloader')})
        self.assertTrue(job.state['multiwrite'])

    def test_a_phone_with_one_write_per_session_gets_one_write_per_session(self):
        rebooted, job, sessions = self.run_install(one_write=True)
        self.assertFalse(rebooted, 'the last write leaves the phone for the user to restart')
        self.assertEqual(sessions, 3)
        self.assertEqual(self.writes(), ['lk_a', 'lk_b', 'userdata'])
        self.assertIs(job.state['multiwrite'], False)
        self.check_installed()
        self.assertEqual(self.ud(3 * BLOCK, BLOCK), bytes(BLOCK), 'one span: gaps are written as zeros')

    def test_a_phone_that_drops_every_write_tail_is_checked_not_rewritten(self):
        """The tester's phone of 2026-12-07: each write landed, then the DA never sent CMD:END."""
        rebooted, job, sessions = self.run_install(tail_lost=True)
        self.assertTrue(rebooted, 'the last connection reads userdata back, then restarts the phone')
        self.assertEqual(sessions, 4)
        self.assertEqual(self.writes(), ['lk_a', 'lk_b', 'userdata'])
        self.check_installed()

    def test_a_cut_userdata_write_is_written_again(self):
        orig, cut = FakePhone.write, []

        def write(phone, off, length, pieces, progress):
            if off >= LAYOUT['userdata'][0] and not cut:
                cut.append(off)
                next(iter(pieces))
                raise qi.SessionLost('cable out')
            orig(phone, off, length, pieces, progress)
        with unittest.mock.patch.object(FakePhone, 'write', write):
            rebooted, _, sessions = self.run_install()
        self.assertFalse(rebooted, 'a lost connection after writes means one write per connection')
        self.assertEqual(sessions, 2)
        self.assertEqual(self.writes(), ['lk_a', 'lk_b', 'userdata'])
        self.check_installed()

    def test_the_user_is_told_before_u_boot_goes_in(self):
        ui = QuietUi()
        job = self.job()
        qi.run_sessions(ui, job, qi.install_session, lambda ui, a: FakePhone(self.store, self.log))
        self.assertIn(qi.LK_NOTICE, ui.text)
        self.assertLess(ui.text.index(qi.LK_NOTICE), ui.text.index('Writing Marathon to userdata'))
        ui = QuietUi()
        qi.run_sessions(ui, self.job(), qi.install_session, lambda ui, a: FakePhone(self.store, self.log))
        self.assertNotIn(qi.LK_NOTICE, ui.text, 'not again once U-Boot is in')

    def test_userdata_is_never_written_while_android_can_still_start(self):
        for one_write in (False, True):
            with self.subTest(one_write=one_write):
                self.setUp()
                seen = []
                orig = FakePhone.write

                def write(phone, off, length, pieces, progress):
                    if off >= LAYOUT['userdata'][0]:
                        seen.append(all(qi.is_marathon_lk(self.store.read(LAYOUT[n][0], qi.LK_SIZE))
                                        for n in ('lk_a', 'lk_b')))
                    orig(phone, off, length, pieces, progress)
                with unittest.mock.patch.object(FakePhone, 'write', write):
                    self.run_install(one_write=one_write)
                self.assertTrue(seen and all(seen))

    def test_a_phone_without_its_modem_software_is_warned_about_before_any_write(self):
        for kind in ('overwritten', 'updating'):
            with self.subTest(kind=kind):
                self.setUp()
                stock(self.store, system_ok=kind != 'overwritten', cow=kind == 'updating')
                ui = QuietUi()
                with self.assertRaises(qi.Fail):
                    qi.run_sessions(ui, self.job(), qi.install_session, lambda ui, a: FakePhone(self.store, self.log))
                self.assertEqual(self.writes(), [])
                self.assertEqual(ui.asked, ['Install anyway? [y/N] '])
                said = '\n'.join(ui.text)
                self.assertIn(qi.STOCK_WARNING, said)
                self.assertIn('slot b: md1img_b holds no modem image', said)
                self.assertIn('system_a holds no file system' if kind == 'overwritten' else
                              'system_a is in the middle of an Android update', said)

    def test_yes_installs_without_the_modem_software_and_asks_once(self):
        stock(self.store, system_ok=False)
        self.args.yes = True
        ui = QuietUi()
        job = self.job()
        self.assertTrue(qi.run_sessions(ui, job, qi.install_session, lambda ui, a: FakePhone(self.store, self.log)))
        self.assertIn(qi.STOCK_WARNING, '\n'.join(ui.text))
        self.assertTrue(job.state['stock_checked'])
        ui = QuietUi()
        qi.run_sessions(ui, self.job(), qi.install_session, lambda ui, a: FakePhone(self.store, self.log))
        self.assertNotIn(qi.STOCK_WARNING, '\n'.join(ui.text), 'checked once per phone')

    def test_an_intact_slot_passes_quietly(self):
        ui = QuietUi()
        qi.run_sessions(ui, self.job(), qi.install_session, lambda ui, a: FakePhone(self.store, self.log))
        self.assertEqual(ui.asked, [])
        self.assertIn('    found in one slot; Marathon keeps a copy on its first start', ui.text)

    def test_a_second_run_finds_everything_done(self):
        self.run_install()
        self.log.clear()
        rebooted, _, _ = self.run_install()
        self.assertTrue(rebooted)
        self.assertEqual(self.writes(), [])

    def test_a_lost_read_during_the_backup_resumes_it(self):
        phones = []

        def opener(ui, attempt):
            phones.append(FakePhone(self.store, self.log, lose_on_read=6 if attempt == 1 else None))
            return phones[-1]
        job = self.job()
        self.assertTrue(qi.run_sessions(QuietUi(), job, qi.install_session, opener))
        self.assertEqual(len(phones), 2)
        self.assertIs(job.state['multiwrite'], True, 'a lost read is not a write problem')
        self.check_installed()

    def test_restore_stock_puts_the_backup_back(self):
        self.run_install()
        self.log.clear()

        def opener(ui, attempt):
            return FakePhone(self.store, self.log)
        job = qi.Job(self.args)
        self.assertTrue(qi.run_sessions(QuietUi(), job, qi.restore_session, opener))
        self.assertEqual(self.store.read(LAYOUT['lk_a'][0], qi.LK_SIZE), stock_lk())
        self.assertEqual(self.store.read(LAYOUT['lk_b'][0], BLOCK * 2)[-BLOCK:], stock_lk()[BLOCK:2 * BLOCK])
        self.assertEqual(self.ud(0, qi.WIPE_HEAD), bytes(qi.WIPE_HEAD))
        self.assertEqual(self.writes(), ['userdata', 'lk_a', 'lk_b'])


class FakeDA:
    """The download agent's side of the XML write exchange, as documented by penumbra
    (docs/content/Mediatek/Common/DA/XML DA Protocol.md) and as mtkclient's boot_to() uses it.

    A packet that arrives where a command is due and is not one is recorded, and the
    fake then answers nothing, which is what the phone looked like after a write."""

    def __init__(self, wants_extra_ok=False):
        self.wants_extra_ok = wants_extra_ok
        self.state, self.inbox, self.out = 'cmd', bytearray(), []
        self.stray, self.flash, self.want = [], {}, None

    def send(self, payload):
        if isinstance(payload, str):
            payload = payload.encode() + b'\0'
        self.out += [struct.pack('<III', 0xFEEEEEEF, 1, len(payload)), payload]

    def xml(self, cmd, arg):
        self.send(f'<?xml version="1.0" encoding="utf-8"?><host><version>1.0</version><command>{cmd}</command>'
                  f'<arg>{arg}</arg></host>')

    def usbwrite(self, data):
        self.inbox += data
        while len(self.inbox) >= 12:
            n = struct.unpack_from('<I', self.inbox, 8)[0]
            if len(self.inbox) < 12 + n:
                break
            packet = bytes(self.inbox[12:12 + n])
            del self.inbox[:12 + n]
            self.take(packet)
        return True

    def usbread(self, resplen=None, maxtimeout=100, w_max_packet_size=None):
        if not self.out:
            return b''
        if resplen is None:
            return self.out.pop(0)
        data = self.out.pop(0)
        assert len(data) == resplen, (len(data), resplen)
        return data

    def take(self, p):
        text = p.rstrip(b'\0').decode('latin-1')
        s = self.state
        if s == 'dead':
            return
        if s == 'cmd':
            m = re.search(r'<command>CMD:WRITE-FLASH</command>.*<offset>(0x[0-9a-f]+)</offset>.*:(0x[0-9a-f]+)<',
                          text)
            if not m:
                self.stray.append(text)
                self.state = 'dead'
                return
            self.addr, self.want, self.got = int(m[1], 16), int(m[2], 16), bytearray()
            self.send('OK')
            self.xml('CMD:FILE-SYS-OPERATION', '<key>FILE-SIZE</key><file_path>MEM://0x0:0x0</file_path>')
            self.state = 'fs-ack'
        elif s == 'fs-ack' and text == 'OK':
            self.state = 'fs-size'
        elif s == 'fs-size' and text == f'OK@{hex(self.want)}':
            self.xml('CMD:DOWNLOAD-FILE', '<checksum>CHK_NO</checksum><info>x</info>'
                     f'<source_file>MEM://0x0:{hex(self.want)}</source_file><packet_length>0x1000</packet_length>')
            self.state = 'dl-ack'
        elif s == 'dl-ack' and text == 'OK':
            self.state = 'dl-size'
        elif s == 'dl-size' and text == f'OK@{hex(self.want)}':
            self.send('OK')
            self.state = 'status'
        elif s == 'status' and text == 'OK@0x0':
            self.send('OK')
            self.state = 'data'
        elif s == 'data':
            self.got += p
            self.send('OK')
            if len(self.got) < self.want:
                self.state = 'status'
            elif self.wants_extra_ok:
                self.state = 'extra'
            else:
                self.end()
        elif s == 'extra' and text == 'OK':
            self.end()
        elif s == 'end-ack' and text == 'OK':
            self.xml('CMD:START', '')
            self.state = 'start-ack'
        elif s == 'start-ack' and text == 'OK':
            self.state = 'cmd'
        else:
            raise AssertionError(f'unexpected {text[:40]!r} in state {s}')

    def end(self):
        self.flash[self.addr] = bytes(self.got)
        self.xml('CMD:END', '<result>OK</result>')
        self.state = 'end-ack'


def daxml(port):
    da = DAXML.__new__(DAXML)
    noop = lambda *a, **k: None  # noqa: E731
    da.error = da.info = da.debug = da.warning = noop
    da.usbwrite, da.usbread = port.usbwrite, port.usbread
    da.cmd = XMLCmd(None)
    da.config = SimpleNamespace(uartlog=[])
    da.mtk = SimpleNamespace(config=SimpleNamespace(guiprogress=None))
    da.daconfig = SimpleNamespace(storage=SimpleNamespace(get_storage=lambda t, n: [None, 'UFS-LUA2', n]))
    return da


@unittest.skipIf(DAXML is None, 'needs mtkclient')
class Protocol(unittest.TestCase):
    DATA = bytes(range(256)) * 40

    def test_mtkclient_writeflash_leaves_one_ok_too_many(self):
        port = FakeDA()
        da = daxml(port)
        self.assertTrue(DAXML.writeflash(da, 0x1000, len(self.DATA), '', wdata=self.DATA, parttype='user',
                                         display=False))
        self.assertEqual(port.flash[0x1000], self.DATA)
        self.assertEqual(port.stray, ['OK'], 'the "OK" after the last packet lands where a command is due')
        with self.assertRaises(qi.SessionLost):
            qi.da_write(da, 0x8000, len(self.DATA), [self.DATA], lambda n: None, None)

    def test_da_write_keeps_the_session_for_the_next_write(self):
        port = FakeDA()
        da = daxml(port)
        sizes = []
        self.assertEqual(qi.da_write(da, 0x1000, len(self.DATA), [self.DATA[:5000], self.DATA[5000:]],
                                     sizes.append, None), 'direct')
        self.assertEqual(sum(sizes), len(self.DATA))
        self.assertEqual(qi.da_write(da, 0x8000, 4096, [b'x' * 4096], lambda n: None, 'direct'), 'direct')
        self.assertEqual(port.flash, {0x1000: self.DATA, 0x8000: b'x' * 4096})
        self.assertEqual(port.stray, [])

    def test_da_write_gives_the_extra_ok_to_a_da_that_waits_for_it(self):
        port = FakeDA(wants_extra_ok=True)
        da = daxml(port)
        self.assertEqual(qi.da_write(da, 0x1000, len(self.DATA), [self.DATA], lambda n: None, None), 'extra-ok')
        self.assertEqual(qi.da_write(da, 0x8000, 4096, [b'y' * 4096], lambda n: None, 'extra-ok'), 'extra-ok')
        self.assertEqual(port.flash[0x8000], b'y' * 4096)
        self.assertEqual(port.stray, [])


if __name__ == '__main__':
    unittest.main()
