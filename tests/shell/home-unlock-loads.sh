#!/bin/sh
# The encrypted /home's PIN pad (--home-unlock) loads without the session's
# services: run it offscreen and fail on any QML error it logs.
bin=$1
qml=$2
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
mkdir -m 700 "$home/run"
out=$(HOME="$home" XDG_RUNTIME_DIR="$home/run" QML_IMPORT_PATH="$qml" QT_QPA_PLATFORM=offscreen \
	timeout 8 "$bin" --home-unlock -- cat < /dev/null 2>&1)
if printf '%s\n' "$out" | grep -E "No root QML objects|returns a null pointer|Unable to assign|TypeError|ReferenceError|is not a type"; then
	exit 1
fi
exit 0
