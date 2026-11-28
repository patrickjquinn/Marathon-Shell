#!/bin/sh
# rawtest.sh LABEL [CAM] [modparams...]: on the phone, after the r28isp test boot.
# DRV=p1 (default) uses the P1 driver, DRV=bu the CAMSV-core bring-up module.
# Checks the raw pipe's DT/IOMMU state, loads the bring-up module, captures
# from CAM_A and from CAMSV2 for comparison. No unbind, rmmod or overlay removal.
set -u
L=$1; C=${2:-imx214}; shift 2 2>/dev/null || shift $#
D=/root/isp/run-$L
mkdir -p $D
log() { echo "$(cut -d' ' -f1 /proc/uptime) $*" | tee -a $D/log; }
log "kernel $(uname -v) cmdline $(cat /proc/cmdline | tr ' ' '\n' | grep -E 'firmware_class|isp' | tr '\n' ' ')"
for d in 1a00f000.larb 1a010000.larb 1a04f000.clock-controller 1a00c000.smi 1e802000.iommu 1a030000.cam1; do
	p=/sys/bus/platform/devices/$d
	log "$d: $( [ -e $p/driver ] && basename $(readlink $p/driver) || echo unbound ) $(cat $p/power/runtime_status 2>/dev/null)"
done
dmesg | grep -iE 'larb|iommu|camsys|cam-sub|scpsys|cam1|isp6s-raw' | tail -20 >> $D/log
DRV=${DRV:-p1}
if [ $DRV = p1 ]; then M=mtk_isp6s_p1; K=mtk-isp6s-p1.ko; V="1a030000.cam1 raw"
else M=mtk_isp6s_raw; K=mtk-isp6s-raw.ko; V="1a030000.cam1 video stream"; fi
lsmod | grep -q "^$M " || insmod /root/isp/$K "$@"
for p in "$@"; do echo "${p#*=}" > /sys/module/$M/parameters/${p%%=*}; done
sleep 2
I=/root/isp/ispcap.py
python3 $I graph > $D/graph.txt 2>&1
case $C in
imx214) S="imx214 7-0010"; N=seninf-2 ;;
imx616) S="imx616 4-001a"; N=seninf-0 ;;
imx766) S="imx766 8-0029"; N=seninf-1 ;;
*) echo "unknown camera $C"; exit 1 ;;
esac
set -- $(python3 $I getfmt "$S:0")
W=${WIDTH:-$1}; H=${HEIGHT:-$2}; F=$3
case $F in 0x3007|0x3008) d=BG ;; 0x300e|0x3010) d=GB ;; 0x300a|0x3011) d=BA ;; *) d=RG ;; esac
if [ $DRV = p1 ]; then case $d in BG) d=BYR2 ;; BA) d=GR16 ;; *) d=${d}16 ;; esac; else case $F in 0x3007|0x300e|0x300a|0x300f) d=${d}14 ;; *) d=${d}12 ;; esac; fi
FCC=${FCC:-$d}
log "sensor $S via $N $(sed -n "s/.*$S.*pads.*//p" $D/graph.txt)"
python3 $I link $N:1 1a092000.camsv2:0 0 >> $D/log 2>&1
python3 $I link $N:1 1a030000.cam1:0 1 >> $D/log 2>&1
python3 $I fmt "$S:0" $F ${W}x$H >> $D/log 2>&1
python3 $I fmt $N:0 $F ${W}x$H >> $D/log 2>&1
python3 $I fmt $N:1 $F ${W}x$H >> $D/log 2>&1
python3 $I fmt 1a030000.cam1:0 $F ${W}x$H >> $D/log 2>&1
dmesg -C
timeout 30 python3 $I cap "$V" $FCC ${W}x$H ${FRAMES:-8} $D/raw >> $D/log 2>&1
log "cam1 capture rc $?"
dmesg >> $D/dmesg.txt
grep -E 'power-on|configured|stop|seq|reset|fault|iommu' $D/dmesg.txt | head -40 >> $D/log
ls -la $D
