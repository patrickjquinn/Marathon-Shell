# Fedora setup

What a Fedora host needs to build Marathon images and to run the shell
nested for development. Other distributions need the same tools under
their own names; `scripts/qemu/lib/check-host.sh` prints the install
command for each one it finds missing.

## Building images

Images build in rootless podman through `scripts/build-image.sh`
([BUILDING.md](BUILDING.md)). The host needs:

```sh
sudo dnf install -y git podman qemu-system-aarch64 edk2-aarch64 sshpass \
    mtools util-linux zstd
```

- **Disk:** the build cache (`~/.cache/marathon-build/`) and podman's
  storage take tens of GB. `scripts/qemu/lib/check-build-storage.sh` checks
  the space before a build starts.
- **mkosi** is cloned at a pinned commit by the build itself; don't install
  it from the distribution.
- **Phones:** each device's install guide lists what flashing needs, for
  example `fastboot` (`sudo dnf install android-tools`) for the Jolla and
  the MP01, or Python and the installer script for the Q25
  ([install/](install/)).

```sh
git clone https://github.com/patrickjquinn/Marathon-Shell.git
cd Marathon-Shell
./scripts/build-qemu-image.sh --boot
```

## Developing the shell

The shell, apps and Rust crates build with CMake and Cargo. The canonical
list of dependencies is the `makedepends` of
[packaging/packages/marathon-shell/APKBUILD](../packaging/packages/marathon-shell/APKBUILD);
on Fedora that is roughly:

```sh
sudo dnf install -y cmake ninja-build gcc-c++ cargo rust clang-devel \
    qt6-qtbase-devel qt6-qtbase-private-devel qt6-qtdeclarative-devel \
    qt6-qtwayland-devel qt6-qtmultimedia-devel qt6-qtsvg-devel \
    qt6-qtsensors-devel qt6-qtpositioning-devel qt6-qtwebsockets-devel \
    qt6-qtspeech-devel pam-devel hunspell-devel pipewire-devel \
    wayland-devel libdrm-devel libinput-devel systemd-devel dbus-devel
```

Then, from the repository root:

```sh
./scripts/build-all.sh install   # shell, then apps
./run.sh                         # build and run nested
```

Keel (`keel-silica`) and Pacific's WebKit view come from the Shipwright
tree; see the README's "Developing on a host" for `KEEL_QML`.
