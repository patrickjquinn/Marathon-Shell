#!/usr/bin/env python3
"""marathon-carrier-boot-check against fake sysfs, procfs and DT trees."""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SCRIPT = REPO / 'packaging/packages/marathon-carrier/marathon-carrier-boot-check'
Q25_COPY = REPO / 'packaging/packages/device-zinwa-q25-marathon/q25-boot-check'


class BootCheck(unittest.TestCase):
    def setUp(self):
        self._dir = tempfile.TemporaryDirectory()
        self.root = Path(self._dir.name)
        self.write('proc/uptime', '100.00 50.00\n')
        self.klog = self.root / 'klog'
        self.klog.write_text('')

    def tearDown(self):
        self._dir.cleanup()

    def write(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def link(self, rel, target):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.symlink_to(target)

    def card(self, n, driver):
        self.link(f'sys/class/drm/card{n}/device/driver', f'../../../bus/platform/drivers/{driver}')

    def connector(self, name, status='connected', enabled='enabled'):
        self.write(f'sys/class/drm/{name}/status', status + '\n')
        self.write(f'sys/class/drm/{name}/enabled', enabled + '\n')

    def dt_panel(self, path='soc/dsi@14014000/panel@0', parent_status='okay\0'):
        self.write(f'sys/firmware/devicetree/base/{path}/compatible', 'visionox,vtdr6126\0')
        self.write(f'sys/firmware/devicetree/base/{path.rsplit("/", 1)[0]}/status', parent_status)

    def shell(self, pid=1234, uid=1000, ready=True):
        self.link(f'proc/{pid}/exe', '/usr/bin/marathon-shell-bin')
        self.write(f'proc/{pid}/status', f'Name:\tmarathon-shell-\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\n')
        if ready:
            self.write(f'run/user/{uid}/marathon-shell-ready', '')

    def run_check(self):
        env = dict(os.environ, BOOT_CHECK_ROOT=str(self.root), BOOT_CHECK_SETTLE='1',
                   BOOT_CHECK_TIMEOUT='3', BOOT_CHECK_KLOG=f'cat {self.klog}')
        return subprocess.run(['sh', str(SCRIPT)], env=env, capture_output=True, text=True, timeout=30)

    def assertGood(self):
        r = self.run_check()
        self.assertEqual(r.returncode, 0, r.stderr)

    def assertBad(self, why):
        r = self.run_check()
        self.assertNotEqual(r.returncode, 0, r.stdout)
        self.assertIn(why, r.stderr)

    def test_panel_on_its_own_driver(self):
        self.dt_panel()
        self.card(0, 'mediatek-drm')
        self.connector('card0-DSI-1')
        self.shell()
        self.assertGood()

    def test_panel_in_dt_but_only_simpledrm(self):
        self.dt_panel()
        self.card(0, 'simple-framebuffer')
        self.connector('card0-Unknown-1')
        self.shell()
        self.assertBad('on the panel driver')

    def test_simpledrm_when_the_dt_has_no_panel(self):
        self.card(0, 'simple-framebuffer')
        self.connector('card0-Unknown-1')
        self.shell()
        self.assertGood()

    def test_simpledrm_when_the_dt_panel_is_disabled(self):
        self.dt_panel(parent_status='disabled\0')
        self.card(0, 'simple-framebuffer')
        self.connector('card0-Unknown-1')
        self.shell()
        self.assertGood()

    def test_no_connector(self):
        self.dt_panel()
        self.card(0, 'mediatek-drm')
        self.shell()
        self.assertBad('no connected, enabled display')

    def test_no_drm_at_all(self):
        self.shell()
        self.assertBad('no connected, enabled display')

    def test_connector_disconnected(self):
        self.dt_panel()
        self.card(0, 'mediatek-drm')
        self.connector('card0-DSI-1', status='disconnected', enabled='disabled')
        self.shell()
        self.assertBad('no connected, enabled display')

    def test_connector_never_enabled(self):
        self.dt_panel()
        self.card(0, 'mediatek-drm')
        self.connector('card0-DSI-1', enabled='disabled')
        self.shell()
        self.assertBad('no connected, enabled display')

    def test_eink_panel(self):
        # The MP01: the Z10 e-paper panel on mediatek-drm's DSI, beside
        # Panfrost's render-only card.
        self.write('sys/firmware/devicetree/base/soc/dsi@14014000/panel@0/compatible', 'minimal,z10-eink\0')
        self.card(0, 'panfrost')
        self.card(1, 'mediatek-drm')
        self.connector('card1-DSI-1')
        self.shell()
        self.assertGood()

    def test_virtio_gpu_without_a_dt(self):
        self.card(0, 'virtio_gpu')
        self.connector('card0-Virtual-1')
        self.shell()
        self.assertGood()

    def test_no_shell(self):
        self.dt_panel()
        self.card(0, 'mediatek-drm')
        self.connector('card0-DSI-1')
        self.assertBad('no shell has drawn a frame')

    def test_shell_before_its_first_frame(self):
        self.dt_panel()
        self.card(0, 'mediatek-drm')
        self.connector('card0-DSI-1')
        self.shell(ready=False)
        self.assertBad('no shell has drawn a frame')

    def test_flip_done_timed_out(self):
        self.dt_panel()
        self.card(0, 'mediatek-drm')
        self.connector('card0-DSI-1')
        self.shell()
        self.klog.write_text('[CRTC:62:crtc-0] flip_done timed out\n')
        self.assertBad('page flip timed out')

    def test_too_early_in_boot(self):
        self.dt_panel()
        self.card(0, 'mediatek-drm')
        self.connector('card0-DSI-1')
        self.shell()
        self.write('proc/uptime', '20.00 10.00\n')
        self.assertBad('past 60s of uptime')

    def test_q25_ships_the_same_check(self):
        self.assertEqual(Q25_COPY.read_bytes(), SCRIPT.read_bytes())


if __name__ == '__main__':
    unittest.main()
