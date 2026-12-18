#!/bin/sh
# Builds the FT9392 tools against a libfprint tree with
# packaging/packages/libfprint's patches applied:
#   ft93xx-capture  for the phone (needs gio-2.0; build it where the
#                   phone's libraries are, e.g. an Alpine aarch64 container)
#   linenames.so    for the phone, r21 kernels only
#   strip-bench     for the host
# Usage: build.sh LIBFPRINT_SRC OUTDIR [capture|linenames|bench]
set -e
src=$1
out=$2
what=${3:-capture bench}
here=$(cd "$(dirname "$0")" && pwd)
ft=$src/libfprint/drivers/focaltech_ft93xx
milan=$src/libfprint/drivers/goodixmilan
cc=${CC:-cc}
mkdir -p "$out"
for w in $what; do
	case $w in
	capture)
		# shellcheck disable=SC2046
		$cc -O2 -Wall -o "$out/ft93xx-capture" "$here/ft93xx-capture.c" \
			"$ft/ft93xx-sensor.c" "$ft/ft93xx-image.c" "$ft/ft93xx.c" \
			"$ft/ft93xx_wire.c" "$ft/ft93xx_registers.c" -I"$ft" \
			$(pkg-config --cflags --libs gio-2.0) -lm
		;;
	linenames)
		$cc -O2 -Wall -shared -fPIC -o "$out/linenames.so" "$here/linenames.c" -ldl
		;;
	bench)
		$cc -O2 -Wall -o "$out/strip-bench" "$here/strip-bench.c" \
			"$milan/milan-match.c" "$ft/ft93xx-image.c" -I"$milan" -I"$ft" \
			-lm -lpthread
		;;
	esac
done
