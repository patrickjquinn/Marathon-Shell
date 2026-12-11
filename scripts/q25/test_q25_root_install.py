#!/usr/bin/env python3
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[2] / 'packaging/packages/device-zinwa-q25-marathon/q25-root-install'
OPTIONS = ('options pd_ignore_unused console=tty0 pmos_boot_uuid=F362-E950 '
           'q25.rootfs_file=/var/lib/marathon/images/old.ext4 systemd.gpt_auto=0\n')
CURRENT = ('title Marathon Q25 everyday + modem (no bootcon)\nsort-key postmarketOS\n'
           'linux linux-q25-adc-test.efi\n\ninitrd /initramfs-q25-duranium-carrier\n'
           'devicetree /dtbs/mediatek/q25.dtb\n' + OPTIONS)
LOADER = 'default everyday.conf\ntimeout 5\n'


class RootInstall(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.esp, self.carrier = root / 'esp', root / 'carrier'
        (self.esp / 'loader/entries').mkdir(parents=True)
        (self.esp / 'loader/loader.conf').write_text(LOADER)
        (self.esp / 'loader/entries/everyday.conf').write_text(CURRENT)
        (self.carrier / 'var/lib/marathon/images').mkdir(parents=True)
        self.image = self.carrier / 'new-1.ext4'
        self.image.write_bytes(b'root')

    def tearDown(self):
        self.tmp.cleanup()

    def run_script(self, *args, check=True):
        cmd = ['sh', str(SCRIPT), '--esp', str(self.esp), '--carrier', str(self.carrier), '--no-remount', *args]
        return subprocess.run(cmd, check=check, capture_output=True, text=True)

    def tree(self):
        return {p.relative_to(self.tmp.name).as_posix(): p.read_bytes()
                for p in Path(self.tmp.name).rglob('*') if p.is_file()}

    def test_dry_run_changes_nothing(self):
        before = self.tree()
        out = self.run_script('--dry-run', 'install', str(self.image)).stdout
        self.assertIn('q25.rootfs_file=/var/lib/marathon/images/new-1.ext4', out)
        self.assertEqual(self.tree(), before)

    def test_plain_install_changes_only_the_root_token(self):
        self.run_script('install', str(self.image))
        entry = (self.esp / 'loader/entries/marathon-q25-new-1.conf').read_text()
        self.assertEqual(entry, CURRENT.replace('images/old.ext4', 'images/new-1.ext4'))
        self.assertEqual((self.esp / 'loader/loader.conf').read_text(), 'default marathon-q25-new-1.conf\ntimeout 5\n')
        self.assertEqual((self.esp / 'loader/loader.conf.before-new-1').read_text(), LOADER)
        self.assertEqual((self.esp / 'loader/entries/everyday.conf').read_text(), CURRENT)
        self.assertFalse(self.image.exists())
        self.assertEqual((self.carrier / 'var/lib/marathon/images/new-1.ext4').read_bytes(), b'root')

    def test_counted_install_adds_fallback_and_glob_default(self):
        self.run_script('--counted', 'install', str(self.image))
        entries = self.esp / 'loader/entries'
        new = (entries / 'marathon-q25-b-new-1+3.conf').read_text()
        self.assertTrue(new.endswith('sort-key marathon-q25\nversion new-1\n'))
        self.assertNotIn('postmarketOS', new)
        fallback = (entries / 'marathon-q25-a-fallback.conf').read_text()
        self.assertIn('images/old.ext4', fallback)
        self.assertTrue(fallback.endswith('sort-key marathon-q25\nversion 0\n'))
        self.assertEqual((self.esp / 'loader/loader.conf').read_text(), 'default marathon-q25-*\ntimeout 5\n')

    def test_refuses_existing_image_and_wrong_sha(self):
        (self.carrier / 'var/lib/marathon/images/new-1.ext4').write_bytes(b'other')
        self.assertNotEqual(self.run_script('install', str(self.image), check=False).returncode, 0)
        (self.carrier / 'var/lib/marathon/images/new-1.ext4').unlink()
        before = self.tree()
        self.assertNotEqual(self.run_script('install', str(self.image), '0' * 64, check=False).returncode, 0)
        self.assertEqual(self.tree(), before)

    def test_rollback_restores_loader_and_removes_entries(self):
        for mode in ([], ['--counted']):
            self.run_script(*mode, 'install', str(self.image))
            self.run_script('rollback', 'new-1')
            self.assertEqual((self.esp / 'loader/loader.conf').read_text(), LOADER)
            self.assertEqual(sorted(p.name for p in (self.esp / 'loader/entries').iterdir()), ['everyday.conf'])
            (self.esp / 'loader/loader.conf.before-new-1').unlink()
            (self.carrier / 'var/lib/marathon/images/new-1.ext4').rename(self.image)


OS_RELEASE = 'IMAGE_ID=zinwa-q25\nVARIANT_ID=marathon\nVERSION_ID=edge\nIMAGE_VERSION="26110101"\n'
STEM = 'zinwa-q25_marathon_edge_'
# The loop mount, as a link to the image's stand-in tree, and the private
# bind of the root, as a link to it; systemctl records what it was asked.
MOUNT = ('#!/bin/sh\ncase "$1 $2" in\n'
         '"-o loop") rmdir "$4" && ln -s "$3.d" "$4" ;;\n'
         '"--bind --make-private") rmdir "$4" && ln -s "$3" "$4" ;;\n'
         '*) exit 1 ;;\nesac\n')
UMOUNT = '#!/bin/sh\nrm "$1"\n'
SYSTEMCTL = '#!/bin/sh\necho "$@" >> "$(dirname "$0")/systemctl.log"\n'
# An ESP of {} KiB: what is free is what its files leave.
DF = ('#!/bin/sh\nused=$(du -sk "$2" | cut -f1)\n'
      'echo "Filesystem 1K-blocks Used Available Use% Mounted on"\n'
      'echo "esp {0} $used $(({0} - used)) 0% $2"\n')
DTB = 'boot/dtbs/mediatek/mt8781-zinwa-q25.dtb'
CMDLINE = 'usr/lib/kernel-cmdline.d/50-device-zinwa-q25.conf'


class Arm(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        top = Path(self.tmp.name)
        self.esp, self.carrier, self.root, self.bin = top / 'esp', top / 'carrier', top / 'root', top / 'bin'
        self.entries = self.esp / 'loader/entries'
        self.entries.mkdir(parents=True)
        (self.esp / 'loader/loader.conf').write_text(LOADER)
        (self.entries / 'everyday.conf').write_text(CURRENT)
        self.images = self.carrier / 'var/lib/marathon/images'
        self.images.mkdir(parents=True)
        (self.images / 'old.ext4').write_bytes(b'running')
        self.bin.mkdir()
        for name, text in (('mount', MOUNT), ('umount', UMOUNT), ('systemctl', SYSTEMCTL)):
            (self.bin / name).write_text(text)
            (self.bin / name).chmod(0o755)
        self.boot(OPTIONS)
        (self.root / 'etc').mkdir()
        (self.root / 'etc/os-release').write_text(OS_RELEASE)
        (self.root / 'run').mkdir()
        self.arm_failed = self.root / 'run/marathon-update-arm-failed'
        self.state = {
            'etc/machine-id': 'a' * 32 + '\n',
            'etc/NetworkManager/system-connections/Home wifi.nmconnection': '[connection]\nid=Home\n',
            'etc/q25-modem/modem.conf': 'IA_APN="data.example"\n',
            'var/lib/bluetooth/0A:91/info': 'paired\n',
            'var/lib/q25-modem/nv/upper/nvdata/md': 'nv\n',
        }
        for rel, text in self.state.items():
            (self.root / rel).parent.mkdir(parents=True, exist_ok=True)
            (self.root / rel).write_text(text)
        (self.root / 'etc/localtime').symlink_to('../usr/share/zoneinfo/Europe/Dublin')

    def tearDown(self):
        self.tmp.cleanup()

    def boot(self, options):
        (self.root / 'proc').mkdir(parents=True, exist_ok=True)
        (self.root / 'proc/cmdline').write_text('initrd=\\initramfs ' + options.removeprefix('options '))

    def image(self, version):
        """A sysupdate-installed root and the tree its loop mount shows."""
        path = self.images / f'{STEM}{version}.ext4'
        path.write_bytes(b'new')
        shipped = Path(f'{path}.d')
        (shipped / 'etc/q25-modem').mkdir(parents=True)
        (shipped / 'etc/machine-id').write_text('uninitialized\n')
        (shipped / 'etc/q25-modem/modem.conf').write_text('IA_APN=""\n')
        (shipped / 'etc/q25-modem/properties').write_text('defaults\n')
        return shipped

    def boot_files(self, shipped):
        """The root's own kernel, initramfs, DTB and command line: 1204 KiB."""
        for rel, kib in (('boot/linux.efi', 600), ('boot/initramfs', 600), (DTB, 4)):
            (shipped / rel).parent.mkdir(parents=True, exist_ok=True)
            (shipped / rel).write_bytes(b'k' * kib * 1024)
        (shipped / CMDLINE).parent.mkdir(parents=True)
        (shipped / CMDLINE).write_text('console=tty0 quiet\n')

    def esp_free(self, kib):
        """The ESP's size, set so that kib KiB of it are free now."""
        used = int(subprocess.run(['du', '-sk', str(self.esp)], check=True, capture_output=True,
                                  text=True).stdout.split()[0])
        (self.bin / 'df').write_text(DF.format(used + kib))
        (self.bin / 'df').chmod(0o755)

    def esp_file(self, rel, kib=1):
        (self.esp / rel).parent.mkdir(parents=True, exist_ok=True)
        (self.esp / rel).write_bytes(b'x' * kib * 1024)

    def arm(self, *args, check=True):
        cmd = ['sh', str(SCRIPT), '--esp', str(self.esp), '--carrier', str(self.carrier),
               '--root', str(self.root), '--no-remount', 'arm', *args]
        env = dict(os.environ, PATH=f'{self.bin}:{os.environ["PATH"]}')
        return subprocess.run(cmd, check=check, capture_output=True, text=True, env=env)

    def esp_tree(self):
        return {p.relative_to(self.esp).as_posix(): p.read_text() for p in self.esp.rglob('*') if p.is_file()}

    def test_carries_the_phone_state_and_boots_the_new_root_counted(self):
        shipped = self.image('26110201')
        self.arm()
        name = f'{STEM}26110201'
        new = (self.entries / f'marathon-q25-b-{name}+3.conf').read_text()
        self.assertIn(f'q25.rootfs_file=/var/lib/marathon/images/{name}.ext4 ', new)
        self.assertIn('devicetree /dtbs/mediatek/q25.dtb\n', new)
        self.assertTrue(new.endswith('sort-key marathon-q25\nversion 26110201\n'))
        fallback = (self.entries / 'marathon-q25-a-fallback.conf').read_text()
        self.assertIn('images/old.ext4', fallback)
        self.assertTrue(fallback.endswith('sort-key marathon-q25\nversion 0\n'))
        self.assertEqual((self.esp / 'loader/loader.conf').read_text(), 'default marathon-q25-*\ntimeout 5\n')
        self.assertEqual((self.esp / f'loader/loader.conf.before-{name}').read_text(), LOADER)
        self.assertEqual((self.entries / 'everyday.conf').read_text(), CURRENT)
        for rel, text in self.state.items():
            self.assertEqual((shipped / rel).read_text(), text, rel)
        self.assertEqual(os.readlink(shipped / 'etc/localtime'), '../usr/share/zoneinfo/Europe/Dublin')
        self.assertEqual((shipped / 'etc/q25-modem/properties').read_text(), 'defaults\n')
        self.assertFalse((self.bin / 'systemctl.log').exists())

    def test_the_remote_connection_password_moves_to_the_new_root(self):
        shipped = self.image('26110201')
        (self.root / 'etc/shadow').write_text('root:*:20400::::::\nuser:$6$salt$hash:20420:0:99999:7:::\n'
                                              'gone:$6$old$hash:20420::::::\n')
        (shipped / 'etc/shadow').write_text('root:*:20500::::::\nuser:!:20500::::::\nnew:!:20500::::::\n')
        (shipped / 'etc/shadow').chmod(0o640)
        self.arm()
        self.assertEqual((shipped / 'etc/shadow').read_text(),
                         'root:*:20500::::::\nuser:$6$salt$hash:20420:0:99999:7:::\nnew:!:20500::::::\n')
        self.assertEqual((shipped / 'etc/shadow').stat().st_mode & 0o777, 0o640)

    def test_the_remote_connection_settings_move_to_the_new_root(self):
        shipped = self.image('26110201')
        conf = 'etc/ssh/sshd_config.d/50-marathon-remote-connection.conf'
        (self.root / conf).parent.mkdir(parents=True, exist_ok=True)
        (self.root / conf).write_text('PasswordAuthentication yes\n')
        self.arm()
        self.assertEqual((shipped / conf).read_text(), 'PasswordAuthentication yes\n')

    def test_reboot_restarts_once_armed(self):
        self.image('26110201')
        self.arm('--reboot')
        self.assertEqual((self.bin / 'systemctl.log').read_text(), '--no-block reboot\n')
        self.arm('--reboot')
        self.assertEqual((self.bin / 'systemctl.log').read_text(), '--no-block reboot\n')

    def test_dry_run_changes_nothing(self):
        shipped = self.image('26110201')
        before = self.esp_tree()
        cmd = ['sh', str(SCRIPT), '--dry-run', '--esp', str(self.esp), '--carrier', str(self.carrier),
               '--root', str(self.root), '--no-remount', 'arm', '--reboot']
        out = subprocess.run(cmd, check=True, capture_output=True, text=True,
                             env=dict(os.environ, PATH=f'{self.bin}:{os.environ["PATH"]}')).stdout
        self.assertIn(f'images/{STEM}26110201.ext4', out)
        self.assertEqual(self.esp_tree(), before)
        self.assertEqual((shipped / 'etc/machine-id').read_text(), 'uninitialized\n')
        self.assertFalse((self.bin / 'systemctl.log').exists())
        self.assertFalse(self.arm_failed.exists())

    def test_nothing_newer_installed_changes_nothing(self):
        before = self.esp_tree()
        self.arm()
        (self.images / 'q25-duranium-20261201-abc.ext4').write_bytes(b'by hand')
        (self.images / f'.sysupdate.partial.{STEM}26120101.ext4').write_bytes(b'half')
        self.image('26110101')
        self.image('26103101')
        self.arm()
        self.assertEqual(self.esp_tree(), before)

    def test_a_version_that_was_tried_is_left_alone(self):
        self.image('26110201')
        (self.entries / f'marathon-q25-b-{STEM}26110201+0-3.conf').write_text(CURRENT)
        before = self.esp_tree()
        self.assertIn('was armed before', self.arm().stdout)
        self.assertEqual(self.esp_tree(), before)

    def test_from_the_fallback_the_next_update_replaces_the_failed_entry(self):
        # 26110201 used up its tries; the fallback, now booted, shares its
        # options with the plain everyday entry.
        self.image('26110201')
        self.arm()
        failed = self.entries / f'marathon-q25-b-{STEM}26110201+3.conf'
        failed.rename(failed.with_name(f'marathon-q25-b-{STEM}26110201+0-3.conf'))
        (self.images / f'{STEM}26110201.ext4').unlink()
        self.image('26110301')
        self.arm()
        entries = sorted(p.name for p in self.entries.iterdir())
        self.assertEqual(entries, ['everyday.conf', 'marathon-q25-a-fallback.conf',
                                   f'marathon-q25-b-{STEM}26110301+3.conf'])
        self.assertIn('images/old.ext4', (self.entries / 'marathon-q25-a-fallback.conf').read_text())

    def test_after_a_good_update_the_running_root_becomes_the_fallback(self):
        self.image('26110201')
        self.arm()
        name = f'{STEM}26110201'
        blessed = self.entries / f'marathon-q25-b-{name}.conf'
        (self.entries / f'marathon-q25-b-{name}+3.conf').rename(blessed)
        self.boot(next(line for line in blessed.read_text().splitlines() if line.startswith('options ')))
        (self.root / 'etc/os-release').write_text(OS_RELEASE.replace('26110101', '26110201'))
        self.image('26110301')
        self.arm()
        self.assertFalse(blessed.exists())
        fallback = (self.entries / 'marathon-q25-a-fallback.conf').read_text()
        self.assertIn(f'images/{name}.ext4', fallback)
        self.assertTrue(fallback.endswith('version 0\n'))
        self.assertTrue((self.entries / f'marathon-q25-b-{STEM}26110301+3.conf').exists())

    def test_sync_boot_unmounts_its_private_view_of_the_root(self):
        self.image('26110201')
        self.arm()
        name = f'{STEM}26110201'
        entry = (self.entries / f'marathon-q25-b-{name}+3.conf').read_text()
        self.boot(next(line for line in entry.splitlines() if line.startswith('options ')))
        cmd = ['sh', str(SCRIPT), '--esp', str(self.esp), '--carrier', str(self.carrier),
               '--root', str(self.root), '--no-remount', 'sync-boot']
        subprocess.run(cmd, check=True, capture_output=True, text=True,
                       env=dict(os.environ, PATH=f'{self.bin}:{os.environ["PATH"]}'))
        self.assertFalse((self.root / 'run/q25-root-self').is_symlink())

    def test_refuses_when_the_booted_entry_is_unknown(self):
        self.image('26110201')
        self.boot('options console=tty0 q25.rootfs_file=/elsewhere.ext4\n')
        before = self.esp_tree()
        result = self.arm(check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('cannot tell which entry booted', result.stderr)
        self.assertEqual(self.esp_tree(), before)
        self.assertEqual(self.arm_failed.read_text(), 'version=26110201\nreason=failed\n')

    def test_a_full_esp_drops_what_only_gone_roots_boot_and_then_arms(self):
        # Two roots sysupdate deleted: a failed trial and the fallback's.
        failed, fallback = f'{STEM}26100101', f'{STEM}26100201'
        self.esp_file(f'q25-boot/{failed}/linux.efi', 3000)
        (self.entries / f'marathon-q25-b-{failed}+0-3.conf').write_text(
            f'linux /q25-boot/{failed}/linux.efi\noptions q25.rootfs_file=/var/lib/marathon/images/{failed}.ext4\n')
        self.esp_file(f'q25-boot/{fallback}/linux.efi', 600)
        (self.entries / 'marathon-q25-a-fallback.conf').write_text(
            f'linux /q25-boot/{fallback}/linux.efi\noptions q25.rootfs_file=/var/lib/marathon/images/{fallback}.ext4\n')
        # Not ours: firmware, hand-placed kernels and a hand-made entry, even
        # one whose root is gone, and the boot files it names.
        theirs = ['EFI/BOOT/BOOTAA64.EFI', 'linux-q25-adc-test.efi', 'dev/linux.efi', 'q25-boot/dev/linux.efi']
        for rel in theirs:
            self.esp_file(rel)
        dev = 'linux /q25-boot/dev/linux.efi\noptions q25.rootfs_file=/var/lib/marathon/images/gone-dev.ext4\n'
        (self.entries / 'dev.conf').write_text(dev)
        shipped = self.image('26110201')
        self.boot_files(shipped)
        self.esp_free(1500)
        self.arm_failed.write_text('version=26110201\nreason=space\n')
        self.arm()
        name = f'{STEM}26110201'
        self.assertEqual(sorted(p.name for p in self.entries.iterdir()),
                         ['dev.conf', 'everyday.conf', 'marathon-q25-a-fallback.conf',
                          f'marathon-q25-b-{name}+3.conf'])
        self.assertEqual(sorted(p.name for p in (self.esp / 'q25-boot').iterdir()), ['dev', name])
        self.assertIn('images/old.ext4', (self.entries / 'marathon-q25-a-fallback.conf').read_text())
        self.assertIn(f'linux /q25-boot/{name}/linux.efi\n', (self.entries / f'marathon-q25-b-{name}+3.conf').read_text())
        self.assertEqual((self.entries / 'dev.conf').read_text(), dev)
        self.assertEqual((self.entries / 'everyday.conf').read_text(), CURRENT)
        for rel in theirs:
            self.assertTrue((self.esp / rel).is_file(), rel)
        self.assertFalse(self.arm_failed.exists())

    def test_an_update_that_cannot_fit_says_so_and_leaves_a_fallback_that_boots(self):
        # Running 26110201, blessed, from its own boot files; its fallback
        # boots old.ext4.
        self.boot_files(self.image('26110201'))
        self.arm()
        name = f'{STEM}26110201'
        running = self.entries / f'marathon-q25-b-{name}.conf'
        (self.entries / f'marathon-q25-b-{name}+3.conf').rename(running)
        self.boot(next(line for line in running.read_text().splitlines() if line.startswith('options ')))
        (self.root / 'etc/os-release').write_text(OS_RELEASE.replace('26110101', '26110201'))
        # Downloading 26110301 made sysupdate delete old.ext4.
        (self.images / 'old.ext4').unlink()
        self.boot_files(self.image('26110301'))
        self.esp_free(1000)
        before = {rel: text for rel, text in self.esp_tree().items() if rel.startswith(f'q25-boot/{name}/')}
        result = self.arm('--reboot', check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('KiB needed', result.stdout)
        self.assertEqual(self.arm_failed.read_text(), 'version=26110301\nreason=space\n')
        fallback = (self.entries / 'marathon-q25-a-fallback.conf').read_text()
        self.assertIn(f'q25.rootfs_file=/var/lib/marathon/images/{name}.ext4', fallback)
        self.assertIn(f'linux /q25-boot/{name}/linux.efi\n', fallback)
        self.assertTrue(fallback.endswith('version 0\n'))
        self.assertEqual(sorted(p.name for p in self.entries.iterdir()),
                         ['everyday.conf', 'marathon-q25-a-fallback.conf', running.name])
        self.assertEqual({rel: text for rel, text in self.esp_tree().items() if rel.startswith('q25-boot/')}, before)
        self.assertFalse((self.bin / 'systemctl.log').exists())


if __name__ == '__main__':
    unittest.main()
