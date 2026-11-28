#!/bin/sh
# boot-test.sh LABEL: on an r28isp boot (jp2601_cam_dt blacklisted) bring up the
# camera graph with CAM_A and run one raw capture per line of
# /root/isp/regs-variants.txt ("dbg_params|dbg_regs"), each twice. Logs to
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
n=0
while IFS='|' read -r v r; do
	for t in 1 2; do
		n=$((n + 1))
		echo "$r" > $P/dbg_regs
		for a in 1 2 3; do
			SAVE=1 FRAMES=3 sh p1matrix.sh $L-$n imx214 raw "${v:--}" > /tmp/o 2>&1
			grep -q STREAMON /tmp/o || break
		done
		echo "### $n [$v] [$r]: $(grep '^==' /tmp/o | sed 's/.*size [0-9]*//' | cut -c1-60) | $(dmesg | grep -E 'irq [3-6] ' | sed 's/.*status 0x//;s/ fbc / /' | tr '\n' ' ') | $(dmesg | grep -m1 'dbg imgo' | sed 's/.*lpix_tmp/lpix_tmp/' | cut -c1-70)"
	done
done < /root/isp/regs-variants.txt
echo > $P/dbg_regs
dmesg > $D/dmesg.txt
echo done
