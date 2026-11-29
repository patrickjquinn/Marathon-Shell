#!/bin/sh
# p1matrix.sh LABEL CAM NODE VARIANT...: run one short capture per variant.
# A variant is a comma-separated list of dbg_* parameters (or "-" for none).
# NODE is raw or yuv. Leaves every parameter back at -1 afterwards.
L=$1 C=$2 N=$3
shift 3
P=/sys/module/mtk_isp6s_p1/parameters
I=/root/isp/ispcap.py
D=/root/isp/m-$L
mkdir -p $D
lsmod | grep -q '^mtk_isp6s_p1 ' || insmod /root/isp/mtk-isp6s-p1.ko || exit 1
case $C in
imx214) S="imx214 7-0010"; SN=seninf-2 ;;
imx616) S="imx616 4-001a"; SN=seninf-0 ;;
imx766) S="imx766 8-0029"; SN=seninf-1 ;;
esac
set -- "$@"
read W H F <<EOF2
$(python3 $I getfmt "$S:0")
EOF2
case $F in 0x3007|0x3008) b=BYR2 ;; 0x300e|0x3010) b=GB16 ;; 0x300a|0x3011) b=GR16 ;; *) b=RG16 ;; esac
[ $N = yuv ] && b=NV12
python3 $I link "$S:0" $SN:0 1
python3 $I link $SN:1 1a092000.camsv2:0 0 2>/dev/null
for s in seninf-0 seninf-1 seninf-2; do python3 $I link $s:1 1a030000.cam1:0 0 2>/dev/null; done
python3 $I link $SN:1 1a030000.cam1:0 1
python3 $I fmt $SN:0 $F ${W}x$H > /dev/null
python3 $I fmt $SN:1 $F ${W}x$H > /dev/null
python3 $I fmt 1a030000.cam1:0 $F ${W}x$H > /dev/null
python3 $I sfmt "1a030000.cam1 yuv" NV12 ${W}x$H
python3 $I sfmt "1a030000.cam1 raw" $([ $N = yuv ] && echo RG16 || echo $b) ${W}x$H
for v in "$@"; do
	for p in en en2 en3 sel sel2 fmt fmt2 misc tg; do echo -1 > $P/dbg_$p; done
	[ "$v" = - ] || for kv in $(echo $v | tr , ' '); do echo ${kv#*=} > $P/${kv%%=*}; done
	t=$(echo $v | tr ',=' '_-')
	dmesg -C
	r=$(SAVE=${SAVE:-1} timeout 20 python3 $I cap "1a030000.cam1 $N" $b ${W}x$H ${FRAMES:-6} $D/$t 2>&1 | tail -4 | tr '\n' ' ')
	echo "== $v: $r" | tee -a $D/log
	dmesg | grep -E 'start:|stop:|irq [0-9]|int 0x|dbg |mid [0-9]|clk |reset|fault|iommu|smi|larb' | head -60 | tee -a $D/log
	sleep 1
done
for p in en en2 en3 sel sel2 fmt fmt2 misc tg; do echo -1 > $P/dbg_$p; done
