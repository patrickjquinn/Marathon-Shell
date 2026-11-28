#!/bin/sh
# boot-test.sh LABEL: on an r28isp boot (jp2601_cam_dt blacklisted) bring up the
# camera graph with CAM_A and run the raw, YUV and stats captures. Logs to
# /root/isp/b-LABEL. Nothing is unloaded or removed.
L=$1
D=/root/isp/b-$L
mkdir -p $D
exec > $D/log 2>&1
P=/sys/module/mtk_isp6s_p1/parameters
I=/root/isp/ispcap.py
modprobe -a videobuf2-dma-contig videobuf2-v4l2 v4l2-async videodev mc
insmod /root/isp/mtk-isp6s-p1.ko
insmod /root/isp/isp_dt.ko fw=jp2601-camera-isp.dtbo
for i in $(seq 1 30); do [ $(ls /dev/video* 2>/dev/null | wc -l) -ge 5 ] && break; sleep 1; done
python3 $I graph > $D/graph.txt
cd /root/isp
echo "### raw"
SAVE=2 FRAMES=8 sh p1matrix.sh $L-raw imx214 raw -
while read -r r; do
	echo "$r" > $P/dbg_regs
	echo "### raw regs $r"
	SAVE=1 FRAMES=4 sh p1matrix.sh $L-rawr imx214 raw -
	echo > $P/dbg_regs
done < /root/isp/regs-variants.txt
echo "### yuv"
SAVE=2 FRAMES=6 sh p1matrix.sh $L-yuv imx214 yuv - dbg_sel=0x0028a090,dbg_fmt2=0x0c002000 dbg_sel=0x0028a090,dbg_fmt2=0x0c006000 dbg_fmt2=0x0c002000
echo "### stats"
sh aaotest.sh $L imx214 "" 1664 48
dmesg > $D/dmesg.txt
echo done
