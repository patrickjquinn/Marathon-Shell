#!/bin/sh
# pt17.sh LABEL: params WB/BLC on a real scene (no test pattern), 3 frames saved each.
L=$1
cd /root/isp
sh tp.sh 0 > /dev/null
n=0
for v in none "wb=512,512,512,1024" "wb=1024,512,512,512" "blc=256,256,256,256" "wb=512,1024,1024,512"; do
	n=$((n + 1))
	[ $v = none ] || { python3 ispcap.py params "1a030000.cam1 params" 12 $v > /tmp/pp-$n 2>&1 & }
	sleep 1
	SAVE=3 FRAMES=3 sh p1matrix.sh $L-p$n imx214 yuv - > /tmp/o 2>&1
	wait
	echo "### params $n [$v]: $(grep -c '^frame' /tmp/o) | $(cat /tmp/pp-$n 2>/dev/null | tr '\n' ' ') | $(dmesg | grep -m1 'stop:' | sed 's/.*stop: //' | cut -c1-40)"
done
