#!/bin/sh
# isp27.sh LABEL: on an r27isp boot, bring up the ISP graph with the join
# module, then run the bring-up libcamera (lcisp.sh) on all three cameras.
L=$1
cd /root/isp
XDG_RUNTIME_DIR=/run/user/1000 runuser -u user -- systemctl --user stop deckard-camera.service
modprobe -a videobuf2-dma-contig videobuf2-v4l2 v4l2-async videodev mc v4l2-isp
lsmod | grep -q '^mtk_isp6s_p1' || insmod /root/isp/mtk-isp6s-p1-join.ko
lsmod | grep -q '^isp_dt' || insmod /root/isp/isp_dt.ko fw=jp2601-camera-isp.dtbo
for i in $(seq 1 30); do [ $(ls /dev/video* 2>/dev/null | wc -l) -ge 5 ] && break; sleep 1; done
ls /dev/video*
sh tp.sh 0 > /dev/null 2>&1
sh lcisp.sh $L "1 2 3"
