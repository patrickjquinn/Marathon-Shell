<!--
SPDX-FileCopyrightText: 2026 Patrick Quinn
SPDX-License-Identifier: GPL-3.0-only
-->

# marathon-flash-gui

Marathon Flash's desktop app, on the `marathon-flash` crate. It is its own cargo workspace, so GPUI stays out of `crates/`'s build.

## Build

It needs the development packages for xkbcommon (with its X11 part), xcb, FreeType, Fontconfig and Wayland. On Fedora, that is `libxkbcommon-x11-devel` and its dependencies.

```sh
cargo run --release
```

`MARATHON_FLASH_DA` names the MediaTek download agent to use.

## Install

```sh
./install.sh
```

This builds the app and installs it into `~/.local`, with:

- `share/applications/marathon-flash.desktop`
- the hicolor icons from `docs/brand/assets/app/`: the SVG, and PNGs at 32, 48, 128, 256 and 512 px

On Wayland, the compositor takes the window's icon from the desktop file that matches its app id, `marathon-flash`. Without the install, the window has no icon there. On X11, the window carries its own icon.

`PREFIX` and `DESTDIR` work as usual. Any arguments go to `cargo install`:

```sh
PREFIX=/usr DESTDIR="$pkgdir" ./install.sh
```
