#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
runner=${QMLTESTRUNNER:-$(qtpaths6 --query QT_INSTALL_BINS)/qmltestrunner}
# A dconf of the suite's own; the first-use hints are under test here.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
# Every touch report as it comes, as in the shell (main.cpp).
KEEL_DCONF_FILE=$stage/dconf.json QML_NO_TOUCH_COMPRESSION=1 QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen "$runner" \
	-import "$here/../../marathon-silica" -import "$here/stubs" ${KEEL_QML:+-import "$KEEL_QML"} -input "$here"
