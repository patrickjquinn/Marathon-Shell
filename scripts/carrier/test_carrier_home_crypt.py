#!/usr/bin/env python3
"""Where the encrypted /home's container is looked for, by the root's kind."""
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

PACKAGES = Path(__file__).resolve().parents[2] / 'packaging/packages'
SCRIPTS = {
    'mp01': PACKAGES / 'marathon-carrier/marathon-carrier-home-crypt',
    'q25': PACKAGES / 'device-zinwa-q25-marathon/q25-home-crypt',
}


class HomeContainer(unittest.TestCase):
    def container(self, name, source, images=True):
        """The script's own lookup, on a carrier in a temporary directory."""
        lookup = re.search(r'^dev=\$\(findmnt.*?^container=[^\n]*$', SCRIPTS[name].read_text(), re.M | re.S)[0]
        with tempfile.TemporaryDirectory() as tmp:
            rel = f'.{name}-carrier/root/var/lib/marathon/images'
            if images:
                (Path(tmp) / rel).mkdir(parents=True)
            findmnt = Path(tmp) / 'findmnt'
            findmnt.write_text(f'#!/bin/sh\necho {source}\n')
            findmnt.chmod(0o755)
            script = f'carrier={name}\n' + lookup.replace('dir=/.', f'dir={tmp}/.') + '\necho "$container"\n'
            out = subprocess.run(['sh', '-c', script], check=True, capture_output=True, text=True,
                                 env={'PATH': f"{tmp}:{os.environ['PATH']}"}).stdout.strip()
            return out.replace(f'{tmp}/', '/')

    def test_layer_pair(self):
        for name in SCRIPTS:
            with self.subTest(name):
                self.assertEqual(self.container(name, 'overlay'),
                                 f'/.{name}-carrier/root/var/lib/marathon/images/home.luks')

    def test_not_a_carrier(self):
        for name in SCRIPTS:
            with self.subTest(name):
                self.assertEqual(self.container(name, '/dev/sda2'), '')
                self.assertEqual(self.container(name, 'overlay', images=False), '')


if __name__ == '__main__':
    unittest.main()
