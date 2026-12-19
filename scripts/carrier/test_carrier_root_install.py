#!/usr/bin/env python3
"""marathon-carrier-root-install: the Q25's q25-root-install tests, run on the
carrier one with the Q25's carrier.conf, and its names on another carrier."""
import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SCRIPT = REPO / 'packaging/packages/marathon-carrier/marathon-carrier-root-install'
Q25_CONF = ('CARRIER_NAME=q25\nCARRIER_DTB=mediatek/mt8781-zinwa-q25.dtb\n'
            'CARRIER_CMDLINE=/usr/lib/kernel-cmdline.d/50-device-zinwa-q25.conf\n')

_conf_dir = tempfile.TemporaryDirectory()
_q25_conf = Path(_conf_dir.name) / 'carrier.conf'
_q25_conf.write_text(Q25_CONF)

_spec = importlib.util.spec_from_file_location('q25_root_install', REPO / 'scripts/q25/test_q25_root_install.py')
q25 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(q25)
q25.SCRIPT = SCRIPT


class _Subprocess:
    """subprocess for the Q25 tests: the script gets --conf ahead of the rest."""
    def __getattr__(self, name):
        return getattr(subprocess, name)

    @staticmethod
    def run(cmd, *args, **kwargs):
        if cmd[:2] == ['sh', str(SCRIPT)]:
            cmd = cmd[:2] + ['--conf', str(_q25_conf)] + cmd[2:]
        return subprocess.run(cmd, *args, **kwargs)


q25.subprocess = _Subprocess()
Q25RootInstall = q25.RootInstall
Q25Arm = q25.Arm


class OtherCarrier(unittest.TestCase):
    def test_entries_and_token_follow_the_carrier_name(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            conf = root / 'carrier.conf'
            conf.write_text('CARRIER_NAME=jp2601\nCARRIER_DTB=mediatek/mt6858-jolla-jp2601.dtb\n'
                            'CARRIER_CMDLINE=/usr/lib/kernel-cmdline.d/50-device-jolla-jp2601.conf\n')
            esp, carrier = root / 'esp', root / 'carrier'
            (esp / 'loader/entries').mkdir(parents=True)
            (esp / 'loader/loader.conf').write_text('default marathon-jp2601-old.conf\n')
            (esp / 'loader/entries/marathon-jp2601-old.conf').write_text(
                'title Marathon\nlinux /linux.efi\noptions console=tty0 '
                'jp2601.rootfs_file=/var/lib/marathon/images/old.ext4\n')
            (carrier / 'var/lib/marathon/images').mkdir(parents=True)
            image = carrier / 'new-1.ext4'
            image.write_bytes(b'root')
            subprocess.run(['sh', str(SCRIPT), '--conf', str(conf), '--esp', str(esp), '--carrier', str(carrier),
                            '--no-remount', '--counted', 'install', str(image)], check=True, capture_output=True)
            new = (esp / 'loader/entries/marathon-jp2601-b-new-1+3.conf').read_text()
            self.assertIn('jp2601.rootfs_file=/var/lib/marathon/images/new-1.ext4', new)
            self.assertTrue(new.endswith('sort-key marathon-jp2601\nversion new-1\n'))
            self.assertTrue((esp / 'loader/entries/marathon-jp2601-a-fallback.conf').exists())
            self.assertIn('default marathon-jp2601-*', (esp / 'loader/loader.conf').read_text())

    def test_refuses_a_bad_carrier_name(self):
        with tempfile.TemporaryDirectory() as tmp:
            conf = Path(tmp) / 'carrier.conf'
            conf.write_text('CARRIER_NAME=../x\n')
            r = subprocess.run(['sh', str(SCRIPT), '--conf', str(conf), 'arm'], capture_output=True, text=True)
            self.assertNotEqual(r.returncode, 0)
            self.assertIn('CARRIER_NAME', r.stderr)


MP01_CONF = ('CARRIER_NAME=mp01\nCARRIER_DTB=mediatek/mp01.dtb\n'
             'CARRIER_CMDLINE=/usr/lib/kernel-cmdline.d/50-device-minimal-mp01.conf\n'
             'CARRIER_LAYER=minimal-mp01-device\n')
SYS = 'marathon-system_marathon_edge_'
DEV = 'minimal-mp01-device_marathon_edge_'
LEGACY = ('title Marathon\nlinux /mp01-boot/old/linux.efi\ninitrd /mp01-boot/old/initramfs\n'
          'options console=tty0 pmos_boot_uuid=F362 mp01.rootfs_file=/var/lib/marathon/images/old.ext4\n')
# A layer image's erofs mounts as its stand-in tree; umount takes several.
LAYER_MOUNT = ('#!/bin/sh\ncase "$1 $2" in\n'
               '"-t erofs") [ ! -e "$5.busy" ] || exit 32; rmdir "$6" && ln -s "$5.d" "$6" ;;\n'
               '"--bind --make-private") rmdir "$4" && ln -s "$3" "$4" ;;\n'
               '*) exit 1 ;;\nesac\n')
LAYER_UMOUNT = '#!/bin/sh\nfor m; do rm "$m"; done\n'


def layer_image(path, **fields):
    """An erofs of two blocks and its trailer, as marathon-layer writes them."""
    head = bytearray(8192)
    head[1060:1064] = (2).to_bytes(4, 'little')
    text = 'MARATHON-LAYER 1\n' + ''.join(f'{k}={v}\n' for k, v in fields.items())
    path.write_bytes(bytes(head) + text.encode().ljust(4096, b'\0'))


class LayerArm(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        top = Path(self.tmp.name)
        self.conf = top / 'carrier.conf'
        self.conf.write_text(MP01_CONF)
        self.esp, self.carrier, self.root, self.bin = top / 'esp', top / 'carrier', top / 'root', top / 'bin'
        self.entries = self.esp / 'loader/entries'
        self.entries.mkdir(parents=True)
        (self.esp / 'loader/loader.conf').write_text('default marathon-mp01-*\n')
        (self.entries / 'marathon-mp01-a-old.conf').write_text(LEGACY)
        self.images = self.carrier / 'var/lib/marathon/images'
        self.images.mkdir(parents=True)
        (self.images / 'old.ext4').write_bytes(b'running')
        self.bin.mkdir()
        for name, text in (('mount', LAYER_MOUNT), ('umount', LAYER_UMOUNT)):
            (self.bin / name).write_text(text)
            (self.bin / name).chmod(0o755)
        self.boot(LEGACY)
        for rel, text in (('etc/os-release', 'IMAGE_ID=minimal-mp01\nVARIANT_ID=marathon\nVERSION_ID=edge\n'
                                              'IMAGE_VERSION=26121801\n'),
                          ('etc/machine-id', 'a' * 32 + '\n'),
                          ('etc/shadow', 'root:$6$pw:1::::::\nmarathon:!:1::::::\n'),
                          ('var/lib/bluetooth/0A:91/info', 'paired\n')):
            (self.root / rel).parent.mkdir(parents=True, exist_ok=True)
            (self.root / rel).write_text(text)
        (self.root / 'var/lib/bluetooth').chmod(0o700)
        (self.root / 'run').mkdir()

    def tearDown(self):
        self.tmp.cleanup()

    def boot(self, entry):
        options = next(line for line in entry.splitlines() if line.startswith('options '))
        (self.root / 'proc').mkdir(parents=True, exist_ok=True)
        (self.root / 'proc/cmdline').write_text('initrd=\\initramfs ' + options.removeprefix('options ') + '\n')

    def system(self, version, level=1):
        path = self.images / f'{SYS}{version}.erofs'
        layer_image(path, KIND='system', VERSION=version, PLATFORM_LEVEL=level, HASH_OFFSET=12288,
                    ROOT_HASH='5' * 64)
        tree = Path(f'{path}.d')
        (tree / 'etc').mkdir(parents=True)
        (tree / 'etc/shadow').write_text('root:*:1::::::\nmarathon:!:1::::::\n')
        return tree

    def device(self, version, level=1, system_min=None, kernel=True):
        path = self.images / f'{DEV}{version}.erofs'
        layer_image(path, KIND='device', VERSION=version, PLATFORM_LEVEL=level,
                    SYSTEM_MIN=system_min or version, HASH_OFFSET=12288, ROOT_HASH='d' * 64)
        tree = Path(f'{path}.d')
        tree.mkdir()
        if kernel:
            for rel in ('boot/linux.efi', 'boot/initramfs', 'boot/dtbs/mediatek/mp01.dtb'):
                (tree / rel).parent.mkdir(parents=True, exist_ok=True)
                (tree / rel).write_bytes(b'k')
            (tree / 'usr/lib/kernel-cmdline.d').mkdir(parents=True)
            (tree / 'usr/lib/kernel-cmdline.d/50-device-minimal-mp01.conf').write_text('console=tty0 quiet\n')
        return tree

    def arm(self, check=True):
        cmd = ['sh', str(SCRIPT), '--conf', str(self.conf), '--esp', str(self.esp), '--carrier', str(self.carrier),
               '--root', str(self.root), '--no-remount', 'arm']
        env = dict(os.environ, PATH=f'{self.bin}:{os.environ["PATH"]}')
        return subprocess.run(cmd, check=check, capture_output=True, text=True, env=env)

    def test_arms_the_newest_pair_with_the_phones_state(self):
        self.system('26121902')
        self.device('26121901')
        self.device('26121801')
        self.arm()
        name = '26121902_26121901'
        entry = (self.entries / f'marathon-mp01-b-{name}+3.conf').read_text()
        self.assertEqual(entry, (
            f'title Marathon\nlinux /mp01-boot/{name}/linux.efi\ninitrd /mp01-boot/{name}/initramfs\n'
            f'devicetree /mp01-boot/{name}/mp01.dtb\noptions console=tty0 quiet pmos_boot_uuid=F362 '
            f'mp01.system=/var/lib/marathon/images/{SYS}26121902.erofs mp01.system_hash={"5" * 64}:12288 '
            f'mp01.device=/var/lib/marathon/images/{DEV}26121901.erofs mp01.device_hash={"d" * 64}:12288 '
            f'mp01.state=/var/lib/marathon/state/{name}\nsort-key marathon-mp01\nversion {name}\n'))
        self.assertIn('mp01.rootfs_file=/var/lib/marathon/images/old.ext4',
                      (self.entries / 'marathon-mp01-a-fallback.conf').read_text())
        self.assertTrue((self.esp / f'mp01-boot/{name}/linux.efi').is_file())
        upper = self.carrier / f'var/lib/marathon/state/{name}/upper'
        self.assertTrue((self.carrier / f'var/lib/marathon/state/{name}/work').is_dir())
        self.assertEqual((upper / 'etc/machine-id').read_text(), 'a' * 32 + '\n')
        self.assertEqual((upper / 'var/lib/bluetooth/0A:91/info').read_text(), 'paired\n')
        self.assertEqual((upper / 'var/lib/bluetooth').stat().st_mode & 0o777, 0o700)
        self.assertEqual((upper / 'etc/shadow').read_text(), 'root:$6$pw:1::::::\nmarathon:!:1::::::\n')
        self.assertFalse((upper / 'etc/os-release').exists())

    def test_a_system_no_device_layer_fits_is_not_armed(self):
        self.system('26121902', level=2)
        self.device('26121901', level=1)
        before = sorted(p.name for p in self.entries.iterdir())
        self.arm()
        self.assertEqual(sorted(p.name for p in self.entries.iterdir()), before)
        self.assertEqual((self.root / 'run/marathon-update-arm-failed').read_text(),
                         'version=26121902\nreason=device\n')

    def test_a_device_layer_built_for_a_newer_system_is_passed_over(self):
        self.system('26121902')
        self.device('26121903', system_min='26121903')
        self.device('26121801')
        self.arm()
        self.assertTrue((self.entries / 'marathon-mp01-b-26121902_26121801+3.conf').exists())

    def test_the_running_pair_is_not_armed_again_and_stale_state_goes(self):
        self.system('26121902')
        self.device('26121901')
        self.arm()
        name = '26121902_26121901'
        entry = (self.entries / f'marathon-mp01-b-{name}+3.conf').read_text()
        self.boot(entry)
        (self.carrier / 'var/lib/marathon/state/26121801_26121801/upper').mkdir(parents=True)
        self.system('26121903')
        self.arm()
        new = f'marathon-mp01-b-26121903_26121901+3.conf'
        self.assertTrue((self.entries / new).exists())
        self.assertIn(f'mp01.state=/var/lib/marathon/state/{name}',
                      (self.entries / 'marathon-mp01-a-fallback.conf').read_text())
        self.assertEqual(sorted(p.name for p in (self.carrier / 'var/lib/marathon/state').iterdir()),
                         [name, '26121903_26121901'])
        self.boot((self.entries / new).read_text())
        out = self.arm().stdout
        self.assertEqual(out, '')

    def test_a_device_update_reuses_the_running_system(self):
        tree = self.system('26121902')
        self.device('26121901')
        self.arm()
        self.boot((self.entries / 'marathon-mp01-b-26121902_26121901+3.conf').read_text())
        (self.root / '.marathon').mkdir()
        (self.root / '.marathon/system').symlink_to(tree)
        (self.images / f'{SYS}26121902.erofs.busy').touch()
        self.device('26121902')
        self.arm()
        self.assertTrue((self.entries / 'marathon-mp01-b-26121902_26121902+3.conf').is_file())

    def test_a_device_layer_without_a_kernel_is_not_armed(self):
        self.system('26121902')
        self.device('26121901', kernel=False)
        r = self.arm(check=False)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn('the device layer has none', r.stderr)
        self.assertFalse((self.carrier / 'var/lib/marathon/state/26121902_26121901').exists())
        self.assertEqual(sorted(p.name for p in self.entries.iterdir()), ['marathon-mp01-a-old.conf'])

    def test_a_bridge_arms_its_first_pair_and_the_root_before_it_goes(self):
        # The bridge root (old.ext4) boots; the root it replaced keeps the
        # entry it was flashed with.
        (self.images / 'before.ext4').write_bytes(b'before the bridge')
        (self.entries / 'marathon-mp01-mp01-before.conf').write_text(LEGACY.replace('old.ext4', 'before.ext4'))
        (self.images / 'home.luks').write_bytes(b'luks')
        self.system('26121902')
        self.device('26121902')
        self.arm()
        self.assertEqual(sorted(p.name for p in self.images.iterdir() if not p.name.endswith('.d')),
                         sorted(['home.luks', f'{DEV}26121902.erofs', 'old.ext4', f'{SYS}26121902.erofs']))
        self.assertIn('mp01.rootfs_file=/var/lib/marathon/images/old.ext4',
                      (self.entries / 'marathon-mp01-a-fallback.conf').read_text())
        self.assertEqual(sorted(p.name for p in self.entries.iterdir()),
                         ['marathon-mp01-a-fallback.conf', 'marathon-mp01-b-26121902_26121902+3.conf'])
        self.assertFalse((self.root / 'run/marathon-update-arm-failed').exists())

    def test_the_pair_after_the_first_drops_the_bridge_root(self):
        (self.entries / 'by-hand.conf').write_text(LEGACY.replace('old.ext4', 'by-hand.ext4'))
        (self.images / 'by-hand.ext4').write_bytes(b'flashed by hand')
        self.system('26121902')
        self.device('26121902')
        self.arm()
        first = self.entries / 'marathon-mp01-b-26121902_26121902+3.conf'
        blessed = self.entries / 'marathon-mp01-b-26121902_26121902.conf'
        first.rename(blessed)
        self.boot(blessed.read_text())
        self.system('26121903')
        out = self.arm().stdout
        self.assertIn('old.ext4 (no entry boots it)', out)
        self.assertFalse((self.images / 'old.ext4').exists())
        self.assertFalse((self.entries / 'marathon-mp01-a-old.conf').exists())
        self.assertTrue((self.images / 'by-hand.ext4').exists())
        self.assertEqual(sorted(p.name for p in self.entries.iterdir()),
                         ['by-hand.conf', 'marathon-mp01-a-fallback.conf', 'marathon-mp01-b-26121903_26121902+3.conf'])
        self.assertIn('mp01.system=', (self.entries / 'marathon-mp01-a-fallback.conf').read_text())

    def test_a_failed_first_pair_leaves_the_bridge_to_retry_at_the_next_update(self):
        # The bridge booted from the counted entry its update armed.
        (self.entries / 'marathon-mp01-a-old.conf').rename(self.entries / 'marathon-mp01-b-bridge.conf')
        self.system('26121902')
        self.device('26121902')
        self.arm()
        # Three tries failed: systemd-boot is back on the fallback, the bridge.
        (self.entries / 'marathon-mp01-b-26121902_26121902+3.conf').rename(
            self.entries / 'marathon-mp01-b-26121902_26121902+0-3.conf')
        self.boot((self.entries / 'marathon-mp01-a-fallback.conf').read_text())
        self.assertIn('was armed before', self.arm().stdout)
        self.assertTrue((self.images / 'old.ext4').exists())
        self.system('26121903')
        self.arm()
        self.assertTrue((self.entries / 'marathon-mp01-b-26121903_26121902+3.conf').exists())
        self.assertIn('mp01.rootfs_file=/var/lib/marathon/images/old.ext4',
                      (self.entries / 'marathon-mp01-a-fallback.conf').read_text())
        self.assertTrue((self.images / 'old.ext4').exists())


BRIDGE = REPO / 'packaging/packages/marathon-carrier/marathon-carrier-bridge'


class Bridge(unittest.TestCase):
    """A bridge release's root fetches its device layer; nothing else does."""

    def run_bridge(self, conf, cmdline):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'usr/share/marathon').mkdir(parents=True)
            (root / 'usr/share/marathon/carrier.conf').write_text(conf)
            (root / 'proc').mkdir()
            (root / 'proc/cmdline').write_text(cmdline + '\n')
            log = root / 'sysupdate.log'
            stub = root / 'sysupdate'
            stub.write_text(f'#!/bin/sh\necho "$*" >> {log}\n')
            stub.chmod(0o755)
            env = dict(os.environ, MARATHON_CARRIER_BRIDGE_ROOT=str(root), MARATHON_SYSUPDATE=str(stub))
            subprocess.run(['sh', str(BRIDGE)], check=True, env=env)
            return log.read_text() if log.exists() else ''

    def test_a_bridge_root_fetches_the_device_layer(self):
        self.assertEqual(self.run_bridge(MP01_CONF, LEGACY.split('options ')[1].strip()),
                         '--component=device update\n')

    def test_a_pair_leaves_it_to_settings(self):
        self.assertEqual(self.run_bridge(MP01_CONF, f'console=tty0 mp01.system={SYS}1.erofs mp01.state=/s'), '')

    def test_a_whole_image_root_has_no_device_layer(self):
        conf = MP01_CONF.replace('CARRIER_LAYER=minimal-mp01-device\n', '')
        self.assertEqual(self.run_bridge(conf, LEGACY.split('options ')[1].strip()), '')


if __name__ == '__main__':
    unittest.main()
