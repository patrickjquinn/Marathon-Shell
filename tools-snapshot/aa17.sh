#!/bin/sh
# aa17.sh LABEL: AAO from the driver's own AA setup (EN b17 AA, EN2 b18|b27
# QBN_R1/CRP_R6, CRP_R6 crop, 120x90 windows of 32x24), then leave-one-out
# variants through dbg_*. One line per variant; files in a-LABEL-NAME.
L=$1
P=/sys/module/mtk_isp6s_p1/parameters
echo "0xc4a0,0xc4ac,0xc4b0,0xc4b4,0xc4b8,0x4048,0x0148,0x0e38,0x0e3c,0x8e38,0x8004,0x8008,0x8a00,0x8a10,0x8b90,0xa640" > $P/dbg_peek
cd /root/isp
run() { # name en en2 regs
	echo $2 > $P/dbg_en; echo $3 > $P/dbg_en2
	for s in seninf-0 seninf-1 seninf-2; do python3 ispcap.py link $s:1 1a030000.cam1:0 0 2>/dev/null; done
	python3 ispcap.py link seninf-2:1 1a030000.cam1:0 1
	sh aaotest.sh $L-$1 imx214 "$4" > /tmp/aa 2>&1
	dmesg > a-$L-$1/dmesg.txt
	nz=$(python3 -c "
import glob
fs=sorted(glob.glob('a-$L-$1/aao-*.bin'))
print(len(fs), [sum(1 for x in open(f,'rb').read() if x) for f in fs[:3]])" 2>&1)
	echo "### $1: meta $nz | $(grep -c '^frame' a-$L-$1/cap.log) raw | $(grep -m4 'irq [2-5] ' /tmp/aa | sed 's/.*status //' | tr '\n' ' ') | $(grep -m1 peek a-$L-$1/dmesg.txt | sed 's/.*peek//')"
}
run mod -1 -1 ""
sh tp.sh 1 > /dev/null 2>&1; run mod2 -1 -1 ""; sh tp.sh 0 > /dev/null 2>&1
run noaa 0x00180003 -1 ""
run noqbn -1 0x08002800 ""
run nocrp6 -1 0x00042800 "0x2640=0,0x2644=0"
echo -1 > $P/dbg_en; echo -1 > $P/dbg_en2; echo > $P/dbg_peek; echo > $P/dbg_regs
# params node: WB/BLC on the YUV colour bars (needs v4l2-isp loaded)
modprobe v4l2-isp 2>/dev/null
n=0
for v in none "wb=512,512,512,1024" "wb=1024,512,512,512" "blc=256,256,256,256"; do
	n=$((n + 1))
	[ $v = none ] || { python3 ispcap.py params "1a030000.cam1 params" 14 $v > /tmp/pp-$n 2>&1 & }
	sleep 1
	for a in 1 2 3; do
		sh tp.sh 1 > /dev/null
		SAVE=1 FRAMES=3 sh p1matrix.sh $L-p$n imx214 yuv - > /tmp/o 2>&1
		grep -q STREAMON /tmp/o || break
	done
	wait
	echo "### params $n [$v]: $(grep '^==' /tmp/o | cut -c1-120) | $(cat /tmp/pp-$n 2>/dev/null | tr '\n' ' ')"
done
sh tp.sh 0 > /dev/null
