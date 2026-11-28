#!/bin/sh
# aaotest.sh LABEL CAM "dbg_regs" [AAO_X AAO_Y]: capture AAO (stats node) and a
# raw frame together, with extra register writes, after p1matrix set the links.
L=$1 C=$2 R=$3 X=${4:-1664} Y=${5:-48}
P=/sys/module/mtk_isp6s_p1/parameters
I=/root/isp/ispcap.py
D=/root/isp/a-$L
mkdir -p $D
case $C in
imx214) S="imx214 7-0010" ;;
imx616) S="imx616 4-001a" ;;
imx766) S="imx766 8-0029" ;;
esac
read W H F <<EOF2
$(python3 $I getfmt "$S:0")
EOF2
echo "$R" > $P/dbg_regs
echo $X > $P/dbg_aao_x
echo $Y > $P/dbg_aao_y
dmesg -C
timeout 25 python3 $I metacap "1a030000.cam1 stats" 4 $D/aao > $D/meta.log 2>&1 &
sleep 1
SAVE=2 timeout 20 python3 $I cap "1a030000.cam1 raw" RG16 ${W}x$H 6 $D/raw > $D/cap.log 2>&1
wait
echo "" > $P/dbg_regs
cat $D/meta.log $D/cap.log | tail -12
dmesg | grep -E 'start:|stop:|irq [0-9]|int 0x|fault' | head -12
ls -la $D
