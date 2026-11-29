#!/bin/sh
# vtest.sh LABEL VARIANTS: boot-test.sh's capture loop on the already loaded module.
L=$1
D=/root/isp/b-$L
mkdir -p $D
exec > $D/log 2>&1
P=/sys/module/mtk_isp6s_p1/parameters
cd /root/isp
n=0
while IFS='|' read -r v r; do
	n=$((n + 1))
	echo "$r" > $P/dbg_regs
	for a in 1 2 3 4; do
		[ -n "$TP" ] && sh tp.sh $TP > /dev/null
		SAVE=1 FRAMES=3 sh p1matrix.sh $L-$n imx214 ${NODE:-raw} "${v:--}" > /tmp/o 2>&1
		grep -q STREAMON /tmp/o || break
	done
	echo "### $n [$v] [$r]: $(grep '^==' /tmp/o | sed 's/.*size [0-9]*//' | cut -c1-60) | $(dmesg | grep -E 'irq [3-6] ' | sed 's/.*status 0x//;s/ fbc / /' | tr '\n' ' ') | $(grep -m1 'mid 1' /tmp/o | sed 's/.*mid/mid/' | cut -c1-200)"
done < $2
echo > $P/dbg_regs
echo done
