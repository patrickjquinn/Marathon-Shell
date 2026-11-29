#!/bin/sh
# aa-bisect.sh LABEL: after p1matrix set the links, capture AAO + raw with a
# minimal 120x90 AA config and each candidate EN2 bit; one line per bit.
L=$1
P=/sys/module/mtk_isp6s_p1/parameters
R="0x0a00=1,0x0a04=0x00480008,0x0a08=0x00180022,0x0a0c=0x00180022,0x0a10=0x005a0078,0x0aec=0x0fff0fff,0x0af0=0xfff,0x0af4=0x200,0x0afc=0x200,0x0b04=0x00090200,0x0b90=1,0x0b94=1,0x0b98=0x40000"
cd /root/isp
for b in none 0 1 2 5 6 8 9 17 21 22 23 24 26 30; do
	if [ $b = none ]; then echo -1 > $P/dbg_en2; else echo $((0x2800 | (1 << b))) > $P/dbg_en2; fi
	for s in seninf-0 seninf-1 seninf-2; do python3 ispcap.py link $s:1 1a030000.cam1:0 0 2>/dev/null; done
	python3 ispcap.py link seninf-2:1 1a030000.cam1:0 1
	sh aaotest.sh $L-$b imx214 "$R" 3840 90 > /tmp/aa 2>&1
	nz=$(python3 -c "
import glob
fs=sorted(glob.glob('a-$L-$b/aao-*.bin'))
print(len(fs), [sum(1 for x in open(f,'rb').read() if x) for f in fs[:2]])" 2>&1)
	echo "### EN2 bit $b: meta $nz | $(grep -c '^frame' a-$L-$b/cap.log) raw | $(grep -m3 'irq [2-4] ' /tmp/aa | sed 's/.*status //' | tr '\n' ' ')"
done
echo -1 > $P/dbg_en2
