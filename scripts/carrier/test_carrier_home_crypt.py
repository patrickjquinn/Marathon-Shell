#!/usr/bin/env python3
"""Where the encrypted /home's container is looked for, by the root's kind."""
import contextlib
import os
import re
import signal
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


class Unattended(unittest.TestCase):
    """What unlock() does when nobody types the PIN, or somebody does."""

    def unlock(self, name, pin=False, dev=False, cmdline='', keyboard=False, behind=False):
        script = SCRIPTS[name].read_text()
        script = script[:script.index('# On the phone, so each one gets its own volume key.')]
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            (tmp / 'images').mkdir()
            (tmp / 'cmdline').write_text(f'quiet {cmdline}\n')
            (tmp / 'conf').write_text('CARRIER_NAME=mp01\n' + 'CARRIER_BOOT_BEHIND_PIN=1\n' * behind)
            (tmp / 'preview.env').touch()
            (tmp / 'card0-DSI-1').mkdir()
            (tmp / 'card0-DSI-1/status').write_text('connected\n')
            if dev:
                (tmp / 'dev').touch()
            wait = f'sleep .3; touch {tmp}/open' if pin else 'exec sleep 60'
            sshd = tmp / 'no-sshd'
            sshd.write_text(f'#!/bin/sh\ntouch {tmp}/sshd-ran\n')
            sshd.chmod(0o755)
            for cmd, body in {
                'findmnt': 'echo overlay',
                'cryptsetup': f'[ "$1" = status ] && [ -e {tmp}/open ]',
                'udevadm': 'exit 0',
                'shell': f'{wait}; echo open; exec sleep 60',
                'plymouth': f'case $1 in --ping) exit 0 ;; ask-for-password) {wait} ;; esac',
            }.items():
                (tmp / cmd).write_text(f'#!/bin/sh\n{body}\n')
                (tmp / cmd).chmod(0o755)
            for old, new in {
                '/usr/share/factory/etc/ssh/sshd_config.d/99-marathon-dev.conf': f'{tmp}/dev',
                '/usr/share/marathon/carrier.conf': f'{tmp}/conf',
                '/etc/q25/keyboard-layout-preview.env': f'{tmp}/preview.env',
                '/usr/bin/marathon-shell-bin': f'{tmp}/shell',
                '/sys/class/drm/': f'{tmp}/',
                '/proc/cmdline': f'{tmp}/cmdline',
                '/dev/kmsg': '/dev/null',
                '/usr/sbin/sshd': f'{tmp}/no-sshd',
                '/run/': f'{tmp}/run/',
                'sleep 180': 'sleep 1',
                'sleep 0.5': 'sleep 0.01',
            }.items():
                script = script.replace(old, new)
            script = re.sub(r'dir=/\.\S+', f'dir={tmp}/images', script)
            script += f'\nhas_keyboard() {{ {"true" if keyboard else "false"}; }}\nhas_touchscreen() {{ true; }}\nunlock\necho "$?${{pin_typed:-}}"\n'
            out = tmp / 'out'
            with out.open('w') as f:
                run = subprocess.Popen(['sh', '-c', script], stdout=f, stderr=subprocess.DEVNULL,
                                       start_new_session=True, env={'PATH': f"{tmp}:{os.environ['PATH']}"})
            try:
                run.wait(4)
            except subprocess.TimeoutExpired:
                pass
            with contextlib.suppress(ProcessLookupError):
                os.killpg(run.pid, signal.SIGKILL)
            run.wait()
            self.sshd_ran = (tmp / 'sshd-ran').exists()
            out = out.read_text().strip()
            return {'01': 'open', '1': 'goes on'}.get(out, 'waits' if not out else out)

    def test_public_image_waits(self):
        for name in SCRIPTS:
            for keyboard in (False, True):
                with self.subTest(name, keyboard=keyboard):
                    self.assertEqual(self.unlock(name, keyboard=keyboard), 'waits')

    def test_developer_image_and_marked_start_go_on(self):
        for name in SCRIPTS:
            for keyboard in (False, True):
                for how in ({'dev': True}, {'cmdline': 'marathon.unattended=1'}):
                    with self.subTest(name, keyboard=keyboard, **how):
                        self.assertEqual(self.unlock(name, keyboard=keyboard, **how), 'goes on')

    def test_a_typed_pin_opens(self):
        for name in SCRIPTS:
            for keyboard in (False, True):
                with self.subTest(name, keyboard=keyboard):
                    self.assertEqual(self.unlock(name, pin=True, dev=True, keyboard=keyboard), 'open')

    def test_behind_the_pin_too(self):
        self.assertEqual(self.unlock('mp01', behind=True), 'waits')
        self.assertEqual(self.unlock('mp01', dev=True, behind=True), 'goes on')

    def test_a_developer_image_logs_in_over_usb_unless_its_own_sshd_is_up(self):
        self.unlock('mp01', dev=True)
        self.assertTrue(self.sshd_ran)
        self.unlock('mp01')
        self.assertFalse(self.sshd_ran)
        for how in ({'behind': True}, {'cmdline': 'marathon.carrier.early=1'}):
            self.unlock('mp01', dev=True, **how)
            self.assertFalse(self.sshd_ran)


if __name__ == '__main__':
    unittest.main()
