#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
: "${KEEL_QML:?set KEEL_QML to the qml dir of a Keel build}"
runner=${QMLTESTRUNNER:-$(qtpaths6 --query QT_INSTALL_BINS)/qmltestrunner}
# A dconf of the suite's own, with Silica's first-use hints off: a pull-down
# menu peeking out would move pages under the tests.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
printf '{"/desktop/sailfish/silica/hints_enabled": false}\n' >"$stage/dconf.json"
KEEL_DCONF_FILE=$stage/dconf.json QML_XHR_ALLOW_FILE_READ=1 QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen "$runner" -import "$KEEL_QML" \
	-import "$here/../../../marathon-silica" -import "$here/stubs" -input "$here" "$@"
