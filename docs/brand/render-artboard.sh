#!/bin/sh
# Render artboard.html headless (no window), trim it, and write the full
# render to $1 (default artboard-full.png) and a 1200 px copy for git.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/artboard-full.png}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
env -u WAYLAND_DISPLAY -u DISPLAY chromium-browser --headless=new --disable-gpu \
	--hide-scrollbars --force-device-scale-factor=1 --user-data-dir="$tmp/profile" \
	--allow-file-access-from-files --virtual-time-budget=4000 \
	--window-size=2400,9000 --screenshot="$tmp/board.png" "file://$here/artboard.html" >/dev/null 2>&1
# Keep the board's margins: cut only the empty space below the last section.
bottom=$(magick "$tmp/board.png" -format '%@' info: | awk -F'[x+]' '{print $2 + $4 + 120}')
magick "$tmp/board.png" -crop "2400x$bottom+0+0" +repage "$out"
magick "$out" -resize 1200x -colors 256 -strip "PNG8:$here/artboard.png"
