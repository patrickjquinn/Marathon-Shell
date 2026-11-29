#!/bin/sh
# tp.sh N: set the IMX214 test pattern (0 off, 1 colour bars)
for s in /sys/class/video4linux/v4l-subdev*; do grep -q imx214 $s/name && d=/dev/$(basename $s); done
python3 - "$d" "$1" <<'PY'
import fcntl, struct, os, sys
fd = os.open(sys.argv[1], os.O_RDWR)
fcntl.ioctl(fd, 0xc008561c, bytearray(struct.pack('<Ii', 0x009f0903, int(sys.argv[2]))))
print('tp', sys.argv[1], sys.argv[2])
PY
