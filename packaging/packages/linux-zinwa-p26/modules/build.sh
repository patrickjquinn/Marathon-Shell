#!/bin/sh
# Build the P26 out-of-tree modem + audio modules against the linux-zinwa-p26
# tree.
#   build.sh KSRC KOBJ DONOR OUT
# KSRC/KOBJ: the kernel source and object trees (make -C KSRC O=KOBJ).
# DONOR: github.com/iasnezhkov/android_kernel_ikko_mindone at 9cd73c15
# (only mindone/modules is read).  OUT is created; OUT/modules holds the .ko.
# MT6789_SOUND: env, the linux-mediatek/linux checkout whose
# sound/soc/mediatek/mt6789/ holds the AFE sources (audio only).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
# The shared MT6789 module trees (audio, md1, the ECCCI patches, the camera)
# live in the Q25 aport; this one carries only what the P26 changes.
qs=$(cd "$here/../../linux-zinwa-q25/modules" && pwd)
ksrc=$1 kobj=$2 donor=$3/mindone/modules out=$4
mt6789=${MT6789_SOUND:?set MT6789_SOUND to the linux-mediatek checkout}/sound/soc/mediatek/mt6789
mkdir -p "$out"
out=$(cd "$out" && pwd)
mkdir -p "$out/src" "$out/obj"

printf '#!/bin/sh\nexec ld.lld --thinlto-jobs=1 "$@"\n' > "$out/ld"
chmod +x "$out/ld"

kmake() {
	src=$1 obj=$2
	shift 2
	mkdir -p "$obj"
	make -C "$ksrc" O="$kobj" M="$src" MO="$obj" ARCH=arm64 LLVM=1 \
		LD="$out/ld" W=1 -j"${JOBS:-2}" "$@" modules
}

# md1-owner: the power domain + modem image loader (DT mode), with the P26
# main (its modem path) over the Q25 tree.
rm -rf "$out/src/md1"
cp -r "$qs/md1" "$out/src/md1"
cp "$here/md1/q25-md1-main.c" "$out/src/md1/"
kmake "$out/src/md1" "$out/obj/md1"

# The MediaTek ECCCI stack (util_lib, ccmni, md_all, ccif, dpmaif).
rm -rf "$out/src/modem"
mkdir -p "$out/src/modem"
(cd "$donor" && tar cf - -T "$qs/modem/eccci-files.txt") | tar xf - -C "$out/src/modem"
for p in "$qs"/modem/*.patch "$here"/modem/*.patch; do
	(cd "$out/src/modem" && patch -p1 -s < "$p")
done
syms=""
for m in ccci_util_lib ccmni ccci_md_all ccci_ccif ccci_dpmaif; do
	kmake "$out/src/modem/$m" "$out/obj/modem/$m" KBUILD_EXTRA_SYMBOLS="$syms"
	syms="$syms $out/obj/modem/$m/Module.symvers"
done

# MT6789 audio: the Q25 tree (MT6358 codec + AFE common + MT6789 AFE +
# machine driver + accdet) built as one unit (audio/Kbuild).  The AFE .c/.h
# come from the linux-mediatek checkout (MT6789_SOUND); mt6358 and the
# mtk-afe-* common layer come from the kernel tree.  mt6789-mt6366.c is the
# generic card the Q25 tree replaces with q25-mt6366-card.c, so it goes.
rm -rf "$out/src/audio"
cp -r "$qs/audio" "$out/src/audio"
cp "$here/audio/q25/q25-mt6366-card.c" "$out/src/audio/q25/"
a=$out/src/audio
mkdir -p "$a/codecs" "$a/mediatek/common" "$a/mediatek/mt6789"
cp "$ksrc/sound/soc/codecs/mt6358.c" "$ksrc/sound/soc/codecs/mt6358.h" "$a/codecs/"
for f in mtk-afe-fe-dai.c mtk-afe-fe-dai.h mtk-afe-platform-driver.c mtk-afe-platform-driver.h \
	mtk-base-afe.h mtk-dai-adda-common.c mtk-dai-adda-common.h mtk-soc-card.h \
	mtk-soundcard-driver.c mtk-soundcard-driver.h mtk-dsp-sof-common.c mtk-dsp-sof-common.h; do
	cp "$ksrc/sound/soc/mediatek/common/$f" "$a/mediatek/common/"
done
cp "$mt6789"/*.c "$mt6789"/*.h "$a/mediatek/mt6789/"
rm "$a/mediatek/mt6789/mt6789-mt6366.c"
for p in "$a"/patches/0001-*.patch "$a"/patches/000[78]-*.patch; do
	(cd "$a/mediatek/mt6789" && patch -p5 -s < "$p")
done
for p in "$a"/patches/000[2-6]-*.patch; do
	(cd "$a/codecs" && patch -p4 -s < "$p")
done
kmake "$out/src/audio" "$out/obj/audio"

# MT6789 camera: the Q25's camera module tree (media/seninf, camsv, phy,
# videobuf2 from the kernel's drivers/media/common, and the WL2868C rail
# PMIC) built against this kernel.  The sources and their MT6789 patches
# live in the Q25 aport (same SoC, same kernel base), so they are taken
# from there; the P26 board DT describes the cameras directly.
rm -rf "$out/src/media"
mkdir -p "$out/src/media"
cp "$qs/media/Kbuild" "$out/src/media/"
cp -r "$ksrc/drivers/media/common/videobuf2" "$out/src/media/"
mkdir -p "$out/src/media/mediatek"
cp "$qs/camera/Kbuild" "$out/src/media/mediatek/"
cp -r "$qs/camera/seninf" "$qs/camera/camsv" "$qs/camera/phy" "$out/src/media/mediatek/"
cp "$ksrc/drivers/phy/mediatek/phy-mtk-io.h" "$out/src/media/mediatek/phy/"
for p in "$qs"/camera/0*.patch; do
	(cd "$out/src/media/mediatek" && patch -p1 -s < "$p")
done
kmake "$out/src/media" "$out/obj/media" \
	CONFIG_VIDEOBUF2_CORE=m CONFIG_VIDEOBUF2_V4L2=m CONFIG_VIDEOBUF2_MEMOPS=m \
	CONFIG_VIDEOBUF2_DMA_CONTIG=m \
	CONFIG_MTK_SENINF6S=m CONFIG_MTK_CAMSV6S=m CONFIG_PHY_MTK_MIPI_CSI_2_1=m
rm -rf "$out/src/cam-pmic"
cp -r "$qs/cam-pmic" "$out/src/cam-pmic"
kmake "$out/src/cam-pmic" "$out/obj/cam-pmic"

mkdir -p "$out/modules"
find "$out/obj" -name '*.ko' |
while read -r ko; do
	case "$(basename "$ko")" in
	q25-md1-owner.ko)
		cp "$ko" "$out/modules/" ;;
	*)
		llvm-strip --strip-debug -o "$out/modules/$(basename "$ko")" "$ko" ;;
	esac
done
