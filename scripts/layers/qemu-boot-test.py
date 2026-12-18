#!/usr/bin/env python3
"""Boot the carrier hook in QEMU on Alpine's linux-virt: a system image and
a device layer on an ext4 carrier become the root through dm-verity and
overlayfs, as on a phone; a corrupted image and a wrong hash do not.

  scripts/layers/qemu-boot-test.py [--podman CMD]

Needs qemu-system-aarch64, podman (the kernel and an initramfs come from
alpine:edge), mke2fs, and what marathon-layer needs. Not part of ctest:
CI's container has no KVM.
"""

import argparse
import random
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
HOOK = REPO / "packaging/carrier/mkinitfs/hooks-cleanup/50-marathon-carrier.sh"
LAYER = REPO / "scripts/layers/marathon-layer"
IMAGES = "/var/lib/marathon/images"
STATE = "/var/lib/marathon/state/26121902_26121901"
SYSTEM = "marathon-system_marathon_edge_26121902.erofs"
DEVICE = "minimal-mp01-device_marathon_edge_26121901.erofs"

# The kernel, and an initramfs of busybox, veritysetup, losetup, kmod and
# the modules the hook loads.
INITRAMFS = r"""
apk add -q linux-virt busybox-static cryptsetup losetup kmod >/dev/null
K=$(ls /lib/modules); R=/out/initramfs
cp /boot/vmlinuz-virt /out/
mkdir -p $R/bin $R/sbin $R/lib $R/dev $R/proc $R/sys $R/run $R/sysroot $R/usr/share/marathon
cp /bin/busybox.static $R/bin/busybox
for a in $(busybox.static --list); do ln -sf busybox $R/bin/$a; done
rm $R/bin/losetup $R/bin/modprobe
cp /sbin/veritysetup "$(command -v losetup)" "$(command -v kmod)" $R/sbin/
ln -s kmod $R/sbin/modprobe
for b in $R/sbin/*; do ldd $b 2>/dev/null | awk '/=>/ { print $3 }'; done | sort -u | xargs -I{} cp -L {} $R/lib/
cp -L /lib/ld-musl-aarch64.so.1 $R/lib/
for m in erofs overlay dm-verity loop ext4 virtio_blk virtio_pci; do modprobe -S $K --show-depends $m; done |
    awk '/^insmod/ { print $2 }' | sort -u | while read f; do mkdir -p $R${f%/*}; cp $f $R$f; done
cp /lib/modules/$K/modules.* $R/lib/modules/$K/
"""

INIT = f"""#!/bin/sh
export PATH=/sbin:/bin
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev
for m in virtio_pci virtio_blk ext4 loop; do modprobe $m; done
mount -t ext4 /dev/vda /sysroot
sh /hook.sh
echo "RESULT hook=$?"
echo "RESULT root=$(awk '$2 == "/sysroot" {{ print $3 }}' /proc/mounts)"
echo "RESULT marker=$(cat /sysroot/etc/marker) system=$(cat /sysroot/usr/share/only-system)"
echo "RESULT blob=$(md5sum < /sysroot/usr/share/blob | cut -d' ' -f1)"
echo written > /sysroot/etc/new
echo "RESULT upper=$(cat /sysroot/.mp01-carrier/root{STATE}/upper/etc/new)"
echo "RESULT layers=$(grep -c ' /sysroot/.marathon/' /proc/mounts)"
poweroff -f
"""


def run(*cmd, **kw):
    return subprocess.run([str(c) for c in cmd], check=True, capture_output=True, text=True, **kw).stdout


def boot(work, carrier, cmdline):
    out = subprocess.run(["qemu-system-aarch64", "-M", "virt", "-cpu", "host", "-accel", "kvm", "-m", "512",
                          "-kernel", work / "out/vmlinuz-virt", "-initrd", work / "initramfs.gz",
                          "-drive", f"file={carrier},if=virtio,format=raw", "-append", cmdline,
                          "-nographic", "-no-reboot"], capture_output=True, text=True, timeout=180).stdout
    return dict(w.split("=", 1) for line in out.splitlines() if line.startswith("RESULT ") for w in line.split()[1:])


def carrier_image(work, name, corrupt=False):
    tree = work / f"{name}.d"
    shutil.copytree(work / "carrier", tree)
    if corrupt:
        with open(tree / IMAGES.lstrip("/") / SYSTEM, "r+b") as f:
            f.seek(1_500_000 // 4096 * 4096)
            f.write(b"\xff" * 4)
    image = work / f"{name}.img"
    run("truncate", "-s", "64M", image)
    run("mke2fs", "-q", "-t", "ext4", "-d", tree, image)
    return image


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--podman", default="podman", help="podman command, e.g. 'podman --root DIR'")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        (work / "out").mkdir()
        subprocess.run([*shlex.split(args.podman), "run", "--rm", "--security-opt", "label=disable",
                        "-v", f"{work / 'out'}:/out", "docker.io/library/alpine:edge", "sh", "-euc", INITRAMFS],
                       check=True)
        initramfs = work / "out/initramfs"
        shutil.copy(HOOK, initramfs / "hook.sh")
        (initramfs / "usr/share/marathon/carrier.conf").write_text("CARRIER_NAME=mp01\n")
        (initramfs / "init").write_text(INIT)
        (initramfs / "init").chmod(0o755)
        cpio = subprocess.run(f"cd {shlex.quote(str(initramfs))} && find . | cpio -o -H newc --quiet | gzip -1",
                              shell=True, check=True, capture_output=True).stdout
        (work / "initramfs.gz").write_bytes(cpio)

        trees = {"system": {"etc/marker": b"system\n", "usr/share/only-system": b"from-system\n",
                            "usr/share/blob": random.Random(1).randbytes(3_000_000)},
                 "device": {"etc/marker": b"device\n", "boot/linux.efi": b"kernel"}}
        hashes = {}
        for kind, ident, version, name in (("system", "marathon-system", "26121902", SYSTEM),
                                           ("device", "minimal-mp01", "26121901", DEVICE)):
            for rel, data in trees[kind].items():
                (work / kind / rel).parent.mkdir(parents=True, exist_ok=True)
                (work / kind / rel).write_bytes(data)
            image = work / "carrier" / IMAGES.lstrip("/") / name
            image.parent.mkdir(parents=True, exist_ok=True)
            run(sys.executable, LAYER, "make", "--tree", work / kind, "--kind", kind, "--id", ident,
                "--version", version, "--out", image)
            info = dict(line.split("=", 1) for line in run(sys.executable, LAYER, "info", image).split())
            hashes[kind] = f"{info['ROOT_HASH']}:{info['HASH_OFFSET']}"
        cmdline = (f"console=ttyAMA0 quiet mp01.system={IMAGES}/{SYSTEM} mp01.system_hash={hashes['system']} "
                   f"mp01.device={IMAGES}/{DEVICE} mp01.device_hash={hashes['device']} mp01.state={STATE}")
        blob = run("md5sum", work / "system/usr/share/blob").split()[0]

        checks = []
        good = boot(work, carrier_image(work, "good"), cmdline)
        checks.append(("pair boots as an overlay", good.get("hook") == "0" and good.get("root") == "overlay"))
        checks.append(("device layer over the system", good.get("marker") == "device"
                       and good.get("system") == "from-system"))
        checks.append(("system data reads back through verity", good.get("blob") == blob))
        checks.append(("writes land in the pair's upper", good.get("upper") == "written"))
        checks.append(("layers kept at /.marathon", good.get("layers") == "2"))
        bad = boot(work, carrier_image(work, "corrupt", corrupt=True), cmdline)
        checks.append(("corrupted system data is not read", bad.get("blob") != blob))
        wrong = boot(work, carrier_image(work, "wrong"), cmdline.replace(hashes["system"], "0" * 64 + hashes["system"][64:]))
        checks.append(("wrong root hash refuses the pair", wrong.get("hook") == "1"))
        for name, ok in checks:
            print(f"{'PASS' if ok else 'FAIL'}: {name}")
        sys.exit(0 if all(ok for _, ok in checks) else 1)


if __name__ == "__main__":
    main()
