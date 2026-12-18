#!/bin/sh
# Builds Marathon Flash and installs it with the desktop entry and icons a
# Wayland compositor finds through its app id, marathon-flash. Into ~/.local
# by default; PREFIX and DESTDIR as usual. Arguments go to cargo install.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
icons="$here/../../docs/brand/assets/app"
root="${DESTDIR:-}${PREFIX:-$HOME/.local}"

cargo install --path "$here" --root "$root" --locked --no-track "$@"
install -Dm644 "$here/marathon-flash.desktop" "$root/share/applications/marathon-flash.desktop"
install -Dm644 "$icons/marathon-flash-icon.svg" "$root/share/icons/hicolor/scalable/apps/marathon-flash.svg"
for size in 32 48 128 256 512; do
    install -Dm644 "$icons/marathon-flash-icon-$size.png" \
        "$root/share/icons/hicolor/${size}x$size/apps/marathon-flash.png"
done
