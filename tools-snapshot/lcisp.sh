#!/bin/sh
# lcisp.sh LABEL [CAMS]: the bring-up libcamera build (/usr/lib/lc-isp) on the
# ISP graph: list cameras, then per camera 45 NV12 frames with metadata; the
# last frame is kept (cam overwrites a '#'-less file each frame).
L=$1; CAMS=${2:-1 2 3}
D=/root/isp/lc-$L
mkdir -p $D
export LD_LIBRARY_PATH=/usr/lib/lc-isp/lib LIBCAMERA_PIPELINES_MATCH_LIST=mtk-isp6s
export LIBCAMERA_LOG_LEVELS='*:WARN,MtkIsp6s:DEBUG,IPAMtkIsp6s:DEBUG,MtkIsp6sBlc:DEBUG,MtkIsp6sAgc:DEBUG,MtkIsp6sAwb:DEBUG,Agc:DEBUG,Awb:DEBUG'
C=/usr/lib/lc-isp/bin/cam
$C -l > $D/list.txt 2>&1
cat $D/list.txt | grep -v '^\['
for c in $CAMS; do
	timeout 60 $C -c $c -C45 -s role=viewfinder --metadata -F$D/c$c-last.nv12 > $D/c$c.log 2>&1
	echo "### cam $c rc $?: $(grep -c 'seq:' $D/c$c.log) frames | $(grep -E 'ExposureTime|AnalogueGain|ColourGains' $D/c$c.log | tail -3 | tr -s ' ' | tr '\n' ' ' | cut -c1-200)"
	grep -E 'ERROR|FATAL' $D/c$c.log | head -3
done
