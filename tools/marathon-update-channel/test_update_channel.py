#!/usr/bin/env python3
"""marathon-update-channel points the image's transfers, the host's and a
component's, at the chosen feed."""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / 'marathon-update-channel'
FEED = 'https://github.com/patrickjquinn/marathon-updates/releases/download/stable'
TRANSFER = f'[Transfer]\nProtectVersion=%A\n\n[Source]\nType=url-file\nPath={FEED}/x/\n\n[Target]\nType=regular-file\n'


class UpdateChannel(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        for d, name in (('sysupdate.d', 'system'), ('sysupdate.device.d', 'device')):
            (self.root / 'usr/lib' / d).mkdir(parents=True)
            (self.root / 'usr/lib' / d / f'marathon-10-{name}.transfer').write_text(TRANSFER)

    def tearDown(self):
        self.tmp.cleanup()

    def run_script(self, *args, stdin=''):
        return subprocess.run(['sh', str(SCRIPT), *args], input=stdin, check=True, capture_output=True, text=True,
                              env=dict(os.environ, MARATHON_UPDATE_CHANNEL_TEST_ROOT=str(self.root)))

    def copies(self):
        return {p.relative_to(self.root / 'run').as_posix(): p.read_text()
                for p in (self.root / 'run').rglob('*.transfer')}

    def test_the_test_channel_copies_every_transfer_and_stable_drops_them(self):
        self.run_script('test')
        test = TRANSFER.replace('/download/stable/', '/download/test/')
        self.assertEqual(self.copies(), {'sysupdate.d/marathon-10-system.transfer': test,
                                         'sysupdate.device.d/marathon-10-device.transfer': test})
        self.assertEqual((self.root / 'etc/marathon/update-channel').read_text(), 'test\n')
        self.run_script('stable')
        self.assertEqual(self.copies(), {})

    def test_a_local_download_points_every_source_at_it(self):
        self.run_script('local', stdin='/var/cache/marathon-update\n')
        for name, text in self.copies().items():
            self.assertIn('Path=file:///var/cache/marathon-update/\n', text, name)
            self.assertNotIn(FEED, text, name)
        self.assertEqual(len(self.copies()), 2)


if __name__ == '__main__':
    unittest.main()
