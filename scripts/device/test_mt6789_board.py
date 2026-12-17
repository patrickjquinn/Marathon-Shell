#!/usr/bin/env python3
"""mt6789-board, run against a fake root: the DT's compatible picks the
board from mt6789-boards, only that board's files are linked, and a board
the table does not list gets none."""
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
PLATFORM = REPO / 'packaging/packages/mt6789-platform'
SCRIPT = PLATFORM / 'mt6789-board'
SHELL = shutil.which('dash') or 'sh'
BOARDS = '/usr/share/marathon/devices'
Q25 = b'zinwa,q25\0mediatek,mt8781\0mediatek,mt6789\0'
MP01 = b'minimal,mp01\0mediatek,mt6789\0'


class Board(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / 'usr/share/marathon').mkdir(parents=True)
        shutil.copy(PLATFORM / 'mt6789-boards', self.root / 'usr/share/marathon/mt6789-boards')
        for board, unit in (('zinwa-q25', 'q25'), ('minimal-mp01', 'mp01')):
            d = self.root / BOARDS.lstrip('/') / board
            self.put(d / 'device-profile.conf', f'DEVICE_ID={board}\n')
            self.put(d / f'systemd/greetd.service.d/50-{unit}-session.conf', '[Service]\n')
            self.put(d / f'udev/61-{unit}-sensors.rules', '# rule\n')
            self.put(d / f'modprobe.d/{unit}-audio.conf', 'options x y=1\n')
            self.put(d / f'modules-load.d/{unit}-haptic.conf', 'x\n')
            self.put(d / 'tmpfiles.d/marathon-deckard.conf', 'C /x\n')
        (self.root / BOARDS.lstrip('/') / 'zinwa-q25/systemd/systemd-backlight@kbd.service').symlink_to('/dev/null')
        self.generated = self.root / 'run/systemd/generator'
        self.generated.mkdir(parents=True)

    @staticmethod
    def put(path, text):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def dt(self, compatible):
        (self.root / 'proc/device-tree').mkdir(parents=True, exist_ok=True)
        (self.root / 'proc/device-tree/compatible').write_bytes(compatible)

    def run_board(self, *args):
        return subprocess.run([SHELL, str(SCRIPT), *args], capture_output=True, text=True,
                              env=dict(os.environ, MT6789_BOARD_ROOT=str(self.root)))

    def links(self, under):
        base = self.root / under
        return {str(p.relative_to(base)): os.readlink(p) for p in base.rglob('*') if p.is_symlink()}

    def test_q25(self):
        self.dt(Q25)
        self.assertEqual(self.run_board('id').stdout, 'zinwa-q25\n')
        self.assertEqual(self.run_board(str(self.generated)).returncode, 0)
        self.assertEqual(self.links('run/systemd/generator'), {
            'greetd.service.d/50-q25-session.conf': f'{BOARDS}/zinwa-q25/systemd/greetd.service.d/50-q25-session.conf',
            'systemd-backlight@kbd.service': '/dev/null',
        })
        result = self.run_board('link')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(os.readlink(self.root / 'run/marathon/device'), f'{BOARDS}/zinwa-q25')
        self.assertEqual(self.links('run/udev'), {'rules.d/61-q25-sensors.rules': f'{BOARDS}/zinwa-q25/udev/61-q25-sensors.rules'})
        self.assertEqual(self.links('run/modprobe.d'), {'q25-audio.conf': f'{BOARDS}/zinwa-q25/modprobe.d/q25-audio.conf'})
        self.assertEqual(self.links('run/modules-load.d'),
                         {'q25-haptic.conf': f'{BOARDS}/zinwa-q25/modules-load.d/q25-haptic.conf'})
        self.assertEqual(self.links('run/tmpfiles.d'),
                         {'marathon-deckard.conf': f'{BOARDS}/zinwa-q25/tmpfiles.d/marathon-deckard.conf'})

    def test_mp01_gets_none_of_the_q25s_files(self):
        self.dt(MP01)
        self.run_board(str(self.generated))
        self.assertEqual(self.run_board('link').returncode, 0)
        self.assertEqual(os.readlink(self.root / 'run/marathon/device'), f'{BOARDS}/minimal-mp01')
        linked = {**self.links('run/systemd/generator'), **self.links('run/udev'),
                  **self.links('run/modprobe.d'), **self.links('run/modules-load.d'), **self.links('run/tmpfiles.d')}
        self.assertEqual(len(linked), 5)
        self.assertTrue(all(target.startswith(f'{BOARDS}/minimal-mp01/') for target in linked.values()), linked)

    def test_a_link_again_replaces_the_last(self):
        self.dt(Q25)
        self.run_board('link')
        self.dt(MP01)
        self.assertEqual(self.run_board('link').returncode, 0)
        self.assertEqual(os.readlink(self.root / 'run/marathon/device'), f'{BOARDS}/minimal-mp01')

    def test_unlisted_board_gets_nothing(self):
        # The SoC's own compatible picks no board.
        self.dt(b'gigaset,gx4\0mediatek,mt6789\0')
        self.assertEqual(self.run_board('id').stdout, '')
        generator = self.run_board(str(self.generated))
        self.assertEqual(generator.returncode, 0)
        self.assertIn('no board', generator.stderr)
        self.assertEqual(list(self.generated.iterdir()), [])
        link = self.run_board('link')
        self.assertEqual(link.returncode, 1)
        self.assertFalse((self.root / 'run/marathon/device').exists())

    def test_no_device_tree(self):
        self.assertEqual(self.run_board('link').returncode, 1)

    def test_usage(self):
        self.assertEqual(self.run_board().returncode, 2)


if __name__ == '__main__':
    unittest.main()
