# Pipeline patches

Marathon's divergence from upstream postmarketOS duranium, as a `git am`
series. `bootstrap.sh` clones duranium at the pinned commit (`394290c6`),
applies every `*.patch` here in order, and checks out a pinned mkosi
beside it. `scripts/build-image.sh` runs it on every build; an already
patched tree is left alone if its log contains the newest patch's subject.

The tree it produces (`~/.cache/marathon-build/duranium/` by default) is
generated. To change duranium, add the next numbered patch here.

There are 64 patches. **There is no 0011**: it vendored a loose
`StoreApp.qml` copy and was removed by 0019.

| # | Subject | What it is for |
|---|---------|----------------|
| 0001 | add marathon-mail-oauth to base image + extend verify-mail.sh | Ships the mail OAuth/Secret Service helper the QMF credential plugins need; QMF dev package in the shell build so Mail is not compiled out. |
| 0002 | feat(mail-oauth): source oauth-clients.env from shell src tree | Bakes Google/Microsoft OAuth client IDs into the helper when the gitignored env file exists. |
| 0003 | feat(base): avahi + nss-mdns + hostname=marathon for SSH discovery | `marathon.local` over mDNS. |
| 0004 | fix(ssh): sshd actually starts on real hardware + pubkey auth baked in | sshd enabled and configured through `/usr/share/factory`, since `/etc` is fresh on first boot. |
| 0005 | build(marathon-shell): pull qt6-qtwebchannel-dev for Maps build | WebChannel for the Maps app. |
| 0006 | fix(base): drop nss-mdns; Alpine edge removed the package mid-2026 | Keeps the build resolving; avahi still advertises the host. |
| 0007 | fix(base): synthesize /boot/loader/entries/*.conf when pmOS leaves it empty | finalize needs a loader entry to find kernel, initrd, cmdline and DTB. |
| 0008 | chore(pipeline): r180 image bringup snapshot | Pi 5 / CM5 bring-up: single ext4 root partition, `pmOS_boot`/`pmOS_root` labels, pinned `linux-rpi`, PAM overrides, factory shell config. |
| 0009 | fix(mkosi.finalize): r180 cmdline + drop usercfg.txt writes | Pi cmdline (splash, `cgroup_enable=memory`); device aports own `usercfg.txt`. |
| 0010 | feat(pipeline): layer-2 device overlay injection + generic device-APK builder | Lets the HackberryPi overlay layer on top of the Pi 5 overlay. |
| 0012 | feat(librem5): pipeline detection — Bootloader=uki, kernel pin, /etc stash | Librem 5 joins the raw-kernel + mkinitfs boot path. |
| 0013 | feat(build-image): auto-sync Marathon-Image device aports into pmaports | Copies Marathon's device aports into pmaports so the mkosi sandbox can read them. |
| 0014 | feat(librem5): boot composer (vmlinuz + initramfs + DTBs from UKI) | Lays out `/boot` for the Librem 5's `boot.scr`. |
| 0015 | fix(librem5): move boot composer into if-EXISTING-ENTRY branch + bump boot part to 512 MiB | The composer never ran; the boot partition was too small. |
| 0016 | fix(tools): use systemd-ukify, not the dropped ukify package | Fedora tools tree builds again. |
| 0017 | fix(initrd): mask NetworkManager-config-initrd.service | The unit cannot succeed on Alpine and failed every boot. |
| 0018 | feat(pipeline): local apk trust, Plymouth in the initrd, L5 boot script | Marathon's locally signed apks, the Marathon splash from the initramfs, the L5 `marathon-boot.cmd`. |
| 0019 | fix(store): stop shadowing the compiled Store with a loose QML copy | Store loads its compiled module like the other apps; removes 0011. |
| 0020 | fix(base): drop postmarketos-base-nofde | Package set resolvable again. |
| 0021 | fix(store): run the store handler outside the app sandbox, report progress | Store installs land in the real home and report progress and failures. |
| 0022 | feat(pinephone): boot the original PinePhone through U-Boot like the Librem 5 | PinePhone image: MBR, U-Boot at 8 KiB, shared boot composer. |
| 0023 | fix(finalize): name the device in the U-Boot boot script step | Log and image names say which device. |
| 0024 | fix(store): let the store handler cancel an install or update | One transient unit per job. |
| 0025 | fix(store): drop the bash store handler | The Rust `marathon-store-handler` from the shell package replaces it. |
| 0026 | fix(user-units): keep Marathon's per-user services out of root's session | `ConditionUser=!root` on per-user units. |
| 0027 | fix(factory): stop seeding dev-tool and CM5-only settings | Home grid filter and scale factor back to defaults on every device. |
| 0028 | feat(browser): open web links in Pacific | Pacific as the default HTTP(S) handler. |
| 0029 | fix(cm5): actually layer the HackberryPi overlay | The device name check never matched. |
| 0030 | fix(finalize): run mkinitfs from /usr/bin, never ship a kmods-only initrd | Pi 5 / CM5 and PinePhone got an initramfs with no `/init`. |
| 0031 | fix(finalize): plain-cpio initramfs on the Pi from zstd too | mkinitfs 2.12 writes zstd. |
| 0032 | fix(pi): boot partition laid out as Raspberry Pi OS does | FAT32, MBR type 0x0c, correct hidden sectors; HackberryPi mounts root. |
| 0033 | fix(pi): grow the root partition to fill the card | `pmos.force-partition-resize` on the Pi cmdline. |
| 0034 | fix(factory): drop the HackberryPi's 110 % interface size | `FORCE_DPI` in the device profile gives the right scale. |
| 0035 | feat(qemu): A/B /usr layout for systemd-sysupdate | `MARATHON_IMAGE_LAYOUT=ab` restores duranium's erofs + verity `/usr` slots on QEMU, for OTA updates with rollback (docs/OTA.md). |
| 0036 | fix(ota): trust only Marathon's sysupdate feed | Drops postmarketos-duranium's transfers and pmOS's signing key; Marathon's come from build-image.sh. |
| 0037 | feat(pi): A/B GPT layout for systemd-sysupdate | `MARATHON_IMAGE_LAYOUT=ab` on raspberry-pi5: GPT, `autoboot.txt` partition, two FAT boot and two ext4 root slots, shared data partition (docs/OTA.md). |
| 0038 | fix(finalize): A/B Pi slots name their own root and boot partition | Each boot slot's `cmdline.txt` names its root and boot partition by GPT label; `panic=10`, no `pmos.force-partition-resize`. |
| 0039 | fix(build): A/B builds reach mkosi's configure script | `build-image.py` passes `MARATHON_IMAGE_LAYOUT` with `--environment` (PassEnvironment never saw it, so A/B builds got the single-root layout) and refuses an A/B Pi image without an autoboot partition. |
| 0040 | fix(pi): show the Marathon splash despite the UART console | Adds `plymouth.ignore-serial-consoles` to both Pi cmdline copies: with `console=ttyAMA10` Plymouth forced its text-only details splash on every display. |
| 0041 | fix(pi): turn PSI on, Android's lmkd needs it | Adds `psi=1` to both Pi cmdline copies: linux-rpi defaults PSI off, so `/proc/pressure` was missing, Waydroid's lmkd exited and Android's init aborted; the shell's PSI policy had nothing to read. |
| 0042 | feat(hackberrypi): ship stock Waydroid | The HackberryPi image installs `waydroid` and `waydroid-systemd` (Deckard M0, docs/testing/DECKARD_M0_HACKBERRYPI.md). |
| 0043 | fix(hackberrypi): Waydroid keeps its network and hides its full-UI launcher | Waydroid's LXC config gets `cgroup:rw`: with read-only cgroups Android couldn't kill old app processes after a framework restart, so the stale NetworkStack left it with no route. `Waydroid.desktop` gets `NoDisplay=true`, since full UI closes every per-app window. |
| 0044 | feat(hackberrypi): ship Deckard's system bridge | The HackberryPi image installs `deckard` next to Waydroid: deckardd (Android notifications in the Hub, media sessions as MPRIS players, Android kept as quiet as Marathon's audio profile) and the Android-side overlay files, built from Marathon-Deckard by `scripts/qemu/lib/build-deckard-apk.sh`. |
| 0045 | feat(hackberrypi): Android gets a memory budget | Waydroid's LXC config gets Deckard's `deckard-container-limits` start-host hook: the container's `memory.high` at 30 % of RAM and `memory.max` at 40 %, so Android is reclaimed first and an Android out-of-memory stays inside the container. |
| 0046 | feat(hackberrypi): Android's shared storage is the user's folders | Waydroid's LXC config gets Deckard's `deckard-shared-folders` mount hook: the user's Documents, Downloads, Pictures, Music, Videos and ~/DCIM are bound over Android's shared storage folders in the container's mount namespace. |
| 0047 | feat(pi5): the Pi kernel is linux-rpi-marathon, with utilization clamping | `mkosi-configure.py` installs `linux-rpi-marathon` (Alpine v3.23's 6.12.85 plus `CONFIG_UCLAMP_TASK`/`_GROUP`) in place of the pinned `linux-rpi=6.12.85-r0`, so the shell's `cpu.uclamp.min` boost for the app in front works. |
| 0048 | feat(base): mail is marathon-maild, QMF leaves the image | The base image no longer installs `qmf-libs`, `qmf-messageserver` or `marathon-mail-oauth`: Mail is marathon-maild, in the marathon-shell package. 0001 and 0002's mail pieces are inert since. |
| 0049 | feat(hackberrypi): Deckard owns Android, Waydroid leaves the image | The HackberryPi image installs `deckard` and `deckard-images` in place of `waydroid` and `waydroid-systemd`: Android's images ship in `/usr/share/deckard/images`, and nothing downloads them on the device. The base postinst's Waydroid block (0043, 0045, 0046) goes, since Deckard's own LXC template has `cgroup:rw` and both hooks. |
| 0050 | feat(ssh): remote login only in developer images, by key | No root password or baked key in images for other people; `MARATHON_DEV_SSH_KEY` gives the builder key-only access. |
| 0051 | fix(resolved): no LLMNR | Shared networks cannot answer lookups through LLMNR; mDNS stays. |
| 0052 | fix(base): preserve migrated user settings and authorized keys | See below. |
| 0053 | feat(zinwa-q25): build the Q25 root as one ext4 partition | `zinwa-q25` is not bootable and lays out `mkosi.repart.root-only`, a 5 GiB ext4 root the phone's carrier boots as a file (`q25.rootfs_file=`); `/etc` stays populated; the base adds `deckard` and `deckard-images`; `build-image.py` syncs every `device-*` aport, so `device-zinwa-q25`'s deviceinfo resolves. Built by `scripts/build-zinwa-q25-image.sh`. |
| 0054 | fix(build): developer images get their SSH key | `build-image.py` passes `MARATHON_DEV_SSH_KEY` with `--environment`, as 0039 does for the layout; through `PassEnvironment` alone it never reached the postinst, so 0050's key and sshd were missing. |
| 0055 | feat(zinwa-q25): make the Q25 initramfs in the root's /boot | `mkosi.finalize` runs mkinitfs in the Q25 root, as for the Pi and the Librem 5, so `/boot/initramfs` matches the root's kernel modules and device packages; `scripts/q25/q25-userdata-image.sh` copies it to the phone's ESP. |
| 0056 | fix(finalize): no root password outside QEMU | `mkosi.finalize` sets root's password field to `*` on every device but QEMU, whose serial harness logs in with 0001's known `marathon` hash; `*` keeps developer images' key login, which sshd without UsePAM refuses for a `!` account. |
| 0057 | feat(hackberrypi): its own image id, so its own update feed | `build-image.py` names the image after `MARATHON_IMAGE_DEVICE` when set, and `mkosi.finalize` writes it as `IMAGE_ID`; `scripts/build-image.sh` sets `hackberrypi-cm5` for a Pi 5 build with the HackberryPi overlay, so a plain Pi 5 and a HackberryPi never share an update feed. |
| 0058 | fix(zinwa-q25): an 8 GiB root, so the release fits | `mkosi.repart.root-only/11-root.conf` ships the Q25 root at 8 GiB instead of 5: the release no longer fit (mkfs.ext4 ran out of room copying it in). The phone grows the image file at first boot (`q25-root-grow`). |
| 0059 | fix(finalize): name the OS Marathon in os-release | `mkosi.finalize` sets `NAME` and `PRETTY_NAME` to Marathon OS: `postmarketos-release` now calls the OS Nura, and Settings showed that as the system name. `ID` stays. |
| 0060 | feat(carrier): a userdata carrier root from the device manifest | `mkosi-configure.py` and `mkosi.finalize` key 0053's root-only layout, 0053's kept `/etc` and 0055's mkinitfs on `/usr/share/marathon/carrier.conf`, which `build-image.sh` writes into `mkosi.extra` from the manifest's `boot.carrier` with the shared initramfs hook (`packaging/carrier/`), instead of on `zinwa-q25`. The Q25 configures as before; the Minimal Phone MP01 builds the same way. |
| 0061 | fix(finalize): keep a synthesized entry's DTB where it already is | When 0007 synthesizes a loader entry, its `devicetree` line already names `/dtbs/<deviceinfo_dtb>.dtb`, where the kernel package put it; the UKI step's move of `/boot/<basename>.dtb` then failed the build. The MP01, the first carrier device with a `deviceinfo_dtb`, hit it. |
| 0062 | fix(build): pass the developer SSH key through an environment file | mkosi splits `--environment` values on spaces, so `MARATHON_DEV_SSH_KEY` reached the image as `ssh-ed25519` alone; `build-image.py` hands the variables it forwards to mkosi in an environment file, read a line at a time, and removes it after mkosi. |
| 0063 | fix(base): merge /usr/sbin into /usr/bin, as postmarketOS now does | The base `mkosi.postinst` runs pmOS's `merge-usr --bins`: postmarketOS packages (systemd 262.2-r3 among them) ship `/usr/sbin`'s files in `/usr/bin` only, but mkosi makes `/usr/sbin` a directory, so `/sbin/udevd` was missing, mkinitfs made no initramfs, and `/sbin/init` was busybox's. |
| 0064 | fix(build): developer SSH key reaches the base image's postinst | 0062's environment file never reached the subimages: mkosi's `PassEnvironment` forwards only `Environment=` entries, so the base postinst had no key, disabled sshd and wrote no `authorized_keys`. `build-image.py` passes `--environment=MARATHON_DEV_SSH_KEY` (and the layout) by bare name: mkosi reads the value from its own environment, so the key's spaces are never split. |
| 0065 | fix(build): the U-Boot disk rebuild works without SUDO_ASKPASS; openSUSE tools tree | `build-image.py` called `sudo -A` for the Librem 5 / PinePhone disk rebuild, which needs `SUDO_ASKPASS`; without it sudo now asks on the terminal, and with neither a terminal nor cached credentials the build stops saying what to set. `mkosi.conf.d/30-tools-opensuse.conf` adds apk-tools, libcryptsetup12 and cryptsetup to an openSUSE tools tree (#272, from Tumbleweed). |
| 0066 | fix(dev-tools): the developer tools leave libvirt out | `mkosi.images/dev-tools` lists `postmarketos-duranium-sysext-dev-tools`' depends without libvirt: Alpine edge's `libvirt-common-drivers` needs `libnetcf.so.1`, which edge deleted, so no image could install the dev-tools tree (#517). Revert once edge's libvirt no longer needs it. |
| 0067 | fix(pmaports): clone pmaports from gitlab.nura.eco | `scripts/pmaports.py` clones from gitlab.nura.eco, where gitlab.postmarketos.org now redirects. `mkosi/0002` likewise makes mkosi's postmarketOS default mirror `mirror.nura.eco/postmarketos` (`mirror.postmarketos.org/postmarketos/master` redirects to `main` there, over plain http), and `bootstrap.sh` clones duranium from gitlab.nura.eco. |

`scripts/check-patch-numbers.sh` lists duplicate numbers and gaps.

## mkosi patches

`mkosi/*.patch` are upstream mkosi fixes that `bootstrap.sh` applies on top
of the pinned mkosi commit (`dc801b00`). Drop one when the pin moves past it.

| # | Subject | What it is for |
|---|---------|----------------|
| 0001 | postmarketos: install postmarketos-base-core | Upstream 6b6c198e. mkosi made `/usr/sbin` a directory before installing; `postmarketos-base-core` 80 ships it as a symlink to `bin`, so apk failed with "failed to commit usr/sbin: Is a directory". mkosi now installs base-core first and makes no directories of its own, so 0063's merge no longer has anything to do. |

0068 seeds the factory `Marathon Shell.conf` of Zinwa P26 images with
`system/language=zh` and `keys/assistPress=language` (Chinese catalogs,
app-name `nameI18n` and the WowType IME are baked into the image; the P26
keyboard has no digits for the OOBE language picker). Other devices keep the
English default.

0052 preserves migrated home configuration and authorized keys. Regression checks
run the generated seeder and real tmpfiles against existing/fresh homes:

```sh
python3 scripts/qemu/test_userconfig_seed.py --postinst "$MARATHON_BUILD_DIR/duranium/mkosi.images/base/mkosi.postinst" -v
```
