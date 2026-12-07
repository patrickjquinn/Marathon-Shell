# MT6858 camera ISP (Jolla JP2601)

How the MT6858's camera ISP is built, what the stock software does with it,
and the plan for a mainline V4L2 driver plus a libcamera pipeline handler
and IPA that use it instead of the software ISP.

Status: steps 1 to 4 below run on the phone; the colours of the processed
output are still wrong in bright scenes (see "Where the work stands"). The
code: the kernel patches 0358-0361 of `linux-mt6858`, the raw pipe driver in
`packaging/packages/linux-mt6858/modules/camera/isp6s`, its node in the
camera overlay, and libcamera's 0045-0057.

## Sources

Everything below comes from these, never from guesswork:

- the stock device tree (`jp2601-live.dts`, dumped from the running stock
  kernel) and the stock vendor modules (`6.12.38-4k`: `camera_isp.ko`,
  `camera_dip_isp6s.ko`, `camera_mfb_isp6s.ko`, `imgsensor_isp6s.ko`);
- MediaTek's GPL vendor kernel modules for the same SoC
  (`kernel_device_modules`, as published in the Xiaomi "tanzanite" module
  tree): `drivers/misc/mediatek/cameraisp/{src,dip,mfb}/isp_6s`,
  `iommu/iommu_port.h`, `clk/mediatek/clk-mt6858-cg.c`;
- static analysis of the stock closed userspace
  (`/vendor/lib64/mt6858/` from the Sailfish factory image): exported and
  MiniDebugInfo symbols, string tables, and disassembly. The register
  addresses in this document are read from the constructors of the
  libraries' per-module classes and from the P1 command-queue module table
  (`mIspCQModuleInfo` in `libcamdrv_isp.so`). No vendor code is copied.

## What the SoC has

The MT6858 camera system is MediaTek's "ISP 6s" generation, the same one as
the MT6789 (Zinwa Q25). The camsys clock and IOMMU layout matches the MT8189
(Genio 720). It has:

| Block | What it does | Base | IRQ (SPI) | Power domain | larb |
|---|---|---|---|---|---|
| SENINF | CSI-2 receivers, muxes, cam-mux to the TGs | 0x1a004000 (+0x1000 per port) | - | CAM_MAIN | - |
| camsys_main | gates, CAM_MAIN bus | 0x1a000000 | - | CAM_MAIN | 13, 14 |
| CAM_A (P1 raw pipe A) | TG, raw processing, 3A statistics, YUV, DMA | 0x1a030000 (0x8000) | 136 | CAM_SUBA | 16 |
| CAM_A inner | the shadow ("inner") copy of CAM_A's registers | 0x1a038000 | - | CAM_SUBA | - |
| camsys_rawa | CAM_A clock gates | 0x1a04f000 | - | CAM_SUBA | - |
| CAM_B (P1 raw pipe B) | as CAM_A; pairs with it in twin mode | 0x1a050000 | 137 | CAM_SUBB | 17 |
| camsys_rawb | CAM_B clock gates | 0x1a06f000 | - | CAM_SUBB | - |
| CAM_C | in the register map, no IRQ, larb or domain: not usable | 0x1a070000 | - | - | - |
| CAMSV2..7 | raw dump engines (what the cameras use today) | 0x1a092000.. | 143.. | CAM_MAIN | 13 |
| PDA | phase-detect AF accelerator | 0x1a0b0000 | - | CAM_MAIN | 13 |
| imgsys1 | DIP clock gates | 0x15020000 | - | ISP_IMG1 | 9 |
| DIP (P2) | memory-to-memory raw/YUV processing | 0x15021000 (0xc000) | 345 | ISP_IMG1 | 9 |
| imgsys2 | MFB/MSS/WPE gates | 0x15820000 | - | ISP_IMG2 | 11 |
| MSF ("MFB") | multi-frame blending engine | 0x15810000 | 177 | ISP_IMG2 | 9/11 |
| MSS | multi-scale pyramid for MSF | 0x15812000 | 178 | ISP_IMG2 | 9/11 |
| WPE | warp engine | 0x15811000 | - | ISP_IMG2 | 11 |
| RSC, FDVT | motion vectors, face detection | 0x1b003000, ipesys | 582 | ISP_IPE | 20 |

There is no CCU on this SoC in practice: larb13 has CCU ports and
`lib3a.ccudrv.so` exists, but the stock image carries no CCU firmware and the
stock DT has no CCU node. 3A runs on the CPU.

Interrupt numbers are the stock DT's (`interrupts = <0 0x88 4>` is SPI 136).
The power-domain names are mainline's (`mediatek,mt6858-power.h`); CAM_SUBA
and CAM_SUBB already exist in the r24 scpsys driver, as do ISP_IMG1,
ISP_IMG2 and ISP_IPE. Mainline has no clock driver yet for camsys_rawa,
camsys_rawb, imgsys1, imgsys2 or ipesys; the vendor
`clk-mt6858-cg.c` lists their gates (each a single CG_CON/SET/CLR bank):

- camsys_rawa / rawb: LARBX (bit 0), CAM (bit 1), CAMTG (bit 2);
- imgsys1: LARB9, LARB10, DIP;
- imgsys2: LARB9 (= larb11 in the larb numbering), MFB (MSF), WPE, MSS.

### DMA ports (MM IOMMU)

From the vendor `iommu_port.h`, `mm_port_mt6858`:

- larb16 (CAM_A), larb17 (CAM_B), 17 ports each: IMGO, RRZO, CQI, BPCI,
  YUVO, UFDI_R2, RAWI_R2, RAWI_R3, AAO, AFO, FLKO, LCESO, CRZO, LTMSO, RSSO,
  AAHO, LSCI (ports 0-16, in that order).
- larb9 (imgsys1) and larb11 (imgsys2), 26 ports each: IMGI, IMGBI, DMGI,
  DEPI, LCE, SMTI, SMTO_D2, SMTO, CRZO, IMG3O, VIPI, SMTI_D5, TIMGO,
  UFBC_W0/R0, WPE_RDMA1/RDMA0/WDMA, MFB_RDMA0..5, MFB_WDMA0..1.
- larb13: MRAW, CAMSV_1..6, CCUI/CCUO, PDA.

All of them go through the MM IOMMU at 0x1e802000, which mainline already
drives for larb13 (patches 0282-0287).

## The secure world

Linux runs at EL1 under GenieZone. What that means for the ISP:

- **hyp-MMU shadowing.** GenieZone shadows the MM IOMMU page table
  ("type 2"); every map and unmap needs the TYPE2_INV SMC. That is patch
  0287 and it covers every MM IOMMU user, so CAM_A/B and DIP inherit it.
- **larb ownership.** For the display, GenieZone (`disp-sec-aidctl`) owns
  the OVL larb ports, so they could not be moved behind the IOMMU. Nothing
  like that exists for the camera: there is no camera or imgsys secure node
  in the stock DT, the vendor kernel enables the camera larbs' MMU from the
  normal world (`ISP_LARB_MMU_CTL`), and larb13 already works from Linux.
  The secure path the stock userspace has (`SecMgrImp`, `ISP_SET_SEC_DAPC_REG`,
  `m_SecOn`) is only for secure-camera sessions (face unlock), which we never
  start. Still to prove on the phone, at the first CAM_A power-up: write
  larb16's port MMU enables and read them back, then check that a test
  frame lands in an IOMMU-mapped buffer (the same check that found the
  hyp-MMU issue on CAMSV).
- The camsys bus protection (CAM_MAIN, CAM_SUBA/SUBB `CAM_SUBx` bits) is the
  normal infra protection, handled by scpsys (0289).

## Inside the P1 raw pipe

CAM_A is one 0x8000-byte register file. Writes go to the outer copy and
take effect at the next frame start (double buffering; the inner copy at
+0x8000 shows what the hardware is using). The stock software never writes
it directly during streaming: it builds a register image in memory and the
CQ (command queue, CQI DMA) loads it at each frame start.

Top-level layout:

| Offset | Block |
|---|---|
| 0x0000-0x01ff | CAMCTL: module enables (EN 0x04, EN2 0x08, EN3 0x0c, DMA_EN 0x14, DMA2_EN 0x18), path selects (SEL 0x40, SEL2 0x44), formats (FMT_SEL 0x48, FMT2_SEL 0x4c), START 0x74, interrupt enables and status (0x100-0x158) |
| 0x0200-0x033c | CQ: CQ_EN, 25 CQ threads (CTL + BASEADDR) |
| 0x0400-0x1eff | processing modules (below) |
| 0x0e00-0x0eaf | FBC: per-DMA frame buffer counters |
| 0x1f00- | TG: sensor timing and grab window (same layout as the CAMSV TG at 0x130) |
| 0x2000-0x3fff | statistics and LUT memories (LSC, LTM, GGM tables) |
| 0x4000-0x4fff | DMA engines: per port BASE_ADDR, OFST, DRS, XSIZE, YSIZE, STRIDE, CON, CON2, CON3 (IMGO 0x4820, RRZO 0x4900, AAO 0x44a0, AAHO 0x4430, AFO 0x4510, FLKO 0x4580, LTMSO 0x45f0, LCESHO 0x46d0, PDO 0x4260, TSFSO 0x43c0, LSCI 0x4390, …) |
| 0x6000-0x7fff | LTM curve tables |

Processing modules, roughly in pipeline order. The address is the module's
first register; "n" is the number of registers. Names and offsets come from
the register dump table in `libcamdrv_twin.so` (about 600 named registers
per pipe), the per-module classes in `libcam.isptuning.so` and the CQ
module table.

| Module | What it is | Offset | n |
|---|---|---|---|
| BPC_R1 | bad pixel and crosstalk correction | 0x03c0 | 52 |
| OBC_R1 | optical black (pedestal) subtraction, WB pre-gain | 0x04c0 | 28 |
| DGN_R1 | digital gain | 0x0580 | 5 |
| LSC_R1 | lens shading (table read by LSCI) | 0x05c0 | 11 |
| WB_R1 | white balance gains | 0x0600 | 3 |
| LTM_R1 | local tone mapping | 0x0640 | 47 |
| LCES_R1 | local contrast statistics | 0x0820 | 10 |
| LTMS_R1 | local tone map statistics | 0x0960 | 10 |
| AA_R1 (AWB part) | AWB statistics windows | 0x0a00 | 57 |
| AA_R1 (AE part) | AE statistics and histograms | 0x0ae4 | 42 |
| FLK_R1 | flicker statistics | 0x0c40 | 13 |
| PAK_R1, DBN_R1, BIN_R1 | packer, binning | 0x0cc0, 0x0d40, 0x0d80 | |
| ZFUS_R1, HLR_R1 | zigzag-HDR fusion, highlight recovery | 0x1000, 0x1080 | 7, 19 |
| RRZ_R1 | raw resizer (RRZO path, ≤ 4224 wide) | 0x1100 | 14 |
| AF_R1 | AF statistics | 0x1380 | 64 |
| FRZ_R1 | resizer for the statistics path | 0x1680 | 18 |
| SLK_R1 | lens shading by radial slope | 0x17c0 | 12 |
| DM_R1 | demosaic | 0x1800 | 26 |
| CCM_R1 | colour correction matrix, added to the identity (13-bit signed, Q6) | 0x1880 | 9 |
| GGM_R1 | gamma: 192-entry LUT at 0x18c0, control at 0x1bc0 | 0x18c0 | 194 |
| G2C_R1 | RGB to YUV (11-bit, Q9) | 0x1c00 | 6 |
| C42_R1, CRSP_R1 | 4:4:4 to 4:2:2, chroma resampling | 0x1c40, 0x1c80 | |
| FUS_R1 | HDR frame fusion | 0x1e80 | 26 |
| CRZ_R1 | YUV crop and resize for CRZO (≤ 640 wide, no upscaling) | 0x28c0 | 14 |
| CCM/GGM/G2C/C42 _R2, _R3 | two more YUV branches (CRZO_R2, RSS) | 0x2d40, 0x3a00 | |

So P1 alone can produce demosaiced, colour-corrected, gamma-encoded YUV
(YUVO at the TG size, CRZO resized) plus raw (IMGO pure or processed, RRZO
resized) and the AE/AWB/AF/flicker statistics, in one pass, at sensor rate.

Statistics: AAO carries the AE/AWB window grid, 26 bytes per window (28
or 32 with the optional fields), one line per window row, so a W×H grid is
W·26 bytes wide and H lines high; AAHO carries the histograms (23 040 bytes
in the stock six-histogram mode); AFO the AF windows. The AWB block's
registers start at 0x0a04 (enable, then window origin, size, pitch and count
as 14-bit H/V pairs at 0x0a08-0x0a14, then thresholds and post-gains); the AE
block follows from 0x0aec.

The DIP (P2) has its own copy of most of these (OBC 0x2104, DGN 0x2300,
WB 0x2380, HLR 0x23c0, DM 0x25c0, SLK 0x2640, LDNR 0x2680, G2C 0x2d40,
CCM 0x3044, C2G 0x5084, LCE 0x5a08, DCE 0x6000, EE (sharpening) 0x6204,
CNR (chroma noise) 0x63c4, NR3D 0x7004, YNR, …) and processes from memory,
in tiles. Its module set, from the stock tile driver's field names: OBC, BPC,
LSC, WB, HLR, DGN, LTM, DM, LDNR (raw noise reduction), FLC, CCM, GGM, G2C,
C42, CRSP, YNR and CNR (luma and chroma noise reduction), EE (sharpening),
COLOR, LCE and DCE (local and dynamic contrast), NR3D (temporal noise
reduction), MIX, SRZ/CRZ (resizers), PLNW, UFBC (compression), with IMGI,
IMGBI, IMGCI, VIPI, DMGI, DEPI, LCEI inputs and IMG3O, CRZO, TIMGO, SMTO
outputs. Its line buffers are narrower than a full-resolution frame, so
each frame is split into vertical stripes whose registers come from a tile
descriptor (TDRI) that the DIP reads by DMA. On the stock system the tile
descriptors come from MediaTek's tile driver inside `libdpframework.so`.

MSF blends up to six inputs (MFB_RDMA0..5) into two outputs, fed by MSS
pyramids; the motion estimation for multi-frame noise reduction runs on the
CPU (`libcamalgo.mfnr.so`) and on RSC.

## What the stock kernel does and what the closed userspace does

The stock kernel drivers are thin: `camera_isp.c` (12 k lines) offers
register read/write ioctls, an mmap of the register file, IRQ wait/clear,
frame-buffer counters, ION import, clocks and QoS. It programs no
processing module. `camera_dip.c` and `camera_mfb.c` are the same for P2 and
MSF, with GCE (CMDQ mailbox) submission.

Everything else is userspace:

| Library | Role |
|---|---|
| `libcamdrv_isp.so` | opens /dev/camera-isp, register access, CQ descriptor tables (`mIspCQModuleInfo`: 439 register groups) |
| `libimageio_plat_drv.so` | P1 path setup: TG, top control, path selects, every DMA port, buffer control, twin split, CQ management |
| `libcamdrv_twin.so` | splits a wide frame across CAM_A and CAM_B |
| `libcam.isptuning.so` | per-frame tuning: one `ISP_MGR_<module>` per block, composes register values from NVRAM and 3A output |
| `<sensor>_mipi_raw_tuning.so` | NVRAM tuning tables per sensor, per scenario (register images: `imx766mipiraw_DM_0072`, …) |
| `libcam.hal3a.v3*.so`, `lib3a.{ae,awb,af}.core.so` | 3A algorithms on AAO/AAHO/AFO statistics |
| `libdip_drv.so`, `libdip_postproc.so`, `libdpframework.so` | DIP and MDP: tile calculation, register images, GCE |
| `libmtkcam_mfb.so`, `libmfllcore.so`, `libcamalgo.mfnr.so` | MSF/MSS setup and multi-frame noise reduction |

For a mainline driver this means the kernel has to take over what
`libimageio_plat_drv` and the tile driver do (path setup, DMA, buffer
control, tiling), and the parameter buffer carries what `libcam.isptuning`
writes (module coefficients), computed by a libcamera IPA instead of
MediaTek's 3A.

## Design

### Kernel: `mtk-isp6s-cam` (P1)

A V4L2 media-controller driver in
`drivers/media/platform/mediatek/isp/isp_6s/cam/`, next to the existing
seninf and camsv drivers, in the same style as rkisp1 and mali-c55.

Media graph, per raw pipe:

```
imx766 ─► seninf (csi port) ─► seninf cam-mux 0 ─► mtk-isp6s-raw-a [subdev]
                                                     ├─► "raw-a yuv"     video capture (YUVO, NV12/NV21/YUYV, TG size)
                                                     ├─► "raw-a preview" video capture (CRZO, NV12, scaled)
                                                     ├─► "raw-a raw"     video capture (IMGO, packed Bayer 10/12-bit)
                                                     ├─► "raw-a stats"   meta capture  (AAO + AAHO + AFO + FLKO)
                                                     └─◄ "raw-a params"  meta output   (per-frame coefficients)
```

- The raw subdev has a sink pad (Bayer media bus format from seninf) and
  source pads for each output. Crop on the sink pad is the TG grab window;
  compose on the preview pad is the CRZ scale.
- cam-mux 0 feeds CAM_A and cam-mux 1 feeds CAM_B (`convertTgEnum2CamMux`
  in the stock sensor HAL; cam-mux N ≥ 2 feeds CAMSV N, which is what the
  cameras use today). The seninf driver already routes a cam-mux to a
  remote pad; it gains CAM_A/CAM_B endpoints.
- Buffers: vb2 dma-contig through the MM IOMMU (larb16/17). FBC counts
  queued buffers per port; the driver writes the next buffer's address in
  the frame-start interrupt, which the double buffering latches at the
  following frame start.
- Parameters: the extensible ISP parameter format (`v4l2-isp`, as used by
  rkisp1 and mali-c55): a header plus a list of typed blocks (BLC/OBC, WB
  gains, DGN, LSC table, demosaic, CCM + offsets, gamma LUT, G2C, AE window
  and histogram, AWB windows and thresholds, AF windows). Blocks absent
  from a buffer keep their previous values. The driver applies a params
  buffer at the frame start of the frame it is tagged for (request
  sequence), writing the outer registers directly. The CQ is not needed
  for correctness because the module registers are double-buffered;
  it can replace direct writes later to shorten the interrupt work.
- Statistics: one meta capture buffer per frame with a fixed header
  (frame sequence, which blocks are valid) followed by AAO (per-window
  R/G/B sums and counts for AWB, luminance for AE), AAHO (histograms), AFO
  (per-window focus values) and FLKO. The DMA writes them straight into the
  vb2 buffer at fixed offsets, so no copying.
- Clocks and power: CAM_SUBA (CAM_SUBB) domain, camsys_rawa (rawb) LARBX,
  CAM, CAMTG gates, plus CAM_MAIN's CAM, CAMTG and CAM2MM_GALS. Needs a new
  clock driver for camsys_rawa/rawb, the MT6858 twin of the posted MT8189
  cam clock driver.
- Twin mode (CAM_A + CAM_B on one sensor, each taking half the width) is
  required for full-width IMX766 output (8192 px); a single pipe covers the
  binned 4096-wide mode. Twin comes after single-pipe works.

### Kernel: `mtk-isp6s-dip` (P2) and `mtk-isp6s-msf`

- DIP: a mem2mem device (raw or YUV in, YUV out on IMG3O/CRZO) with the same
  parameter-block format for its own modules (OBC, LSC, WB, DM, CCM,
  gamma, YNR, CNR, EE, LCE). The driver computes the tile split itself: the
  tile geometry is pure arithmetic over each enabled module's horizontal
  support (overlap) and the line-buffer width, and doing it in the kernel
  keeps the uAPI to "frame + parameters" like every other mainline ISP.
  Submission by direct register writes per tile first, GCE later.
- MSF: a mem2mem device with N input queues (reference + aligned
  frames, their MSS pyramids, the motion/weight maps) and one output, for
  multi-frame low-light and HDR stills. Alignment (motion vectors) comes
  from the CPU or RSC in libcamera.

### libcamera: `mtkisp6s` pipeline handler and IPA

- Pipeline handler modelled on rkisp1: discovers sensor → seninf → raw
  subdev, configures the TG crop and output formats, queues params/stats
  per request, maps the roles to outputs (viewfinder → CRZO, video and
  still → YUVO, raw → IMGO). Full-resolution stills run P1 raw (IMGO) →
  DIP; with MSF for the night and HDR modes.
- IPA `mtkisp6s` on libipa: AGC on the AE histogram and window means
  (exposure, analogue gain, digital gain via DGN), AWB (grey-world first,
  then the same Bayesian AWB as rkisp1) on the AAO window sums, black level
  (OBC), LSC (tables from tuning), CCM interpolated by colour temperature,
  gamma, demosaic and noise strengths from the tuning file. The sensor
  helpers (IMX766, IMX616, IMX214) and the per-sensor tuning values
  (black level, CCMs, LSC) come from the software-ISP work, so the IPA reads
  the same tuning numbers.

### Order of work and how each step is checked

1. CAM_A clocks, larb16 and a minimal raw subdev: TG grabbing from cam-mux 0
   into IMGO with every module bypassed. Check: the frame matches a CAMSV
   capture of the same sensor mode byte for byte.
2. Turn on OBC, WB, DM, CCM, GGM, G2C, CRZ with fixed defaults and capture
   YUVO/CRZO. Check: a test-pattern frame (SENINF TPG) and a real scene
   saved and inspected, plus register dumps of the inner copy.
3. AA (AAO/AAHO) and AF (AFO) statistics. Check: window sums against sums
   computed on the CPU from a simultaneous IMGO raw frame.
4. libcamera handler + IPA in the Camera app. Check: viewfinder fps and
   CPU use against the software ISP, AE/AWB convergence on scene changes.
5. DIP stills, then MSF. Check: saved JPEGs before and after, looked at.
6. Upstream-ready patches: bindings, clock driver, the three drivers, the
   libcamera handler and IPA, each building and tested on the phone.

### Where the work stands (2026-12-05)

On r26- and r27-based kernels with 0358-0361 and the raw pipe driver
(boots 16-20, 2026-11-29):

- Step 1: IMGO writes unpacked raw frames from all three sensors at
  sensor rate. The DMA error of the first boots went once IMGO's path was
  programmed as the stock userspace does it (`SEL`, `FMT2_SEL`, the
  MRG_R3 merge of the two-pixel stream).
- Step 2: YUVO gives NV12 at the TG size, about 16 fps at 4096x2304 on
  the IMX214, with the stock demosaic and gamma, an identity CCM and BT.601
  G2C. Its chroma is two's complement (it is made for the DIP): the
  libcamera handler flips each chroma byte's sign bit.
- Step 3: AAO gives 120x90 windows of 32 bytes (R, G, B means and sums,
  AE luminance), taken after OBC and before WB; the means are exactly four
  times the 10-bit raw window means. AA needs EN bit 17, EN2 QBN_R1 and
  CRP_R6, which the stock pipe checker names. AFO and AAHO are not set up.
- Step 4: the libcamera handler and IPA stream all three cameras, NV12
  and raw together; AGC and grey-world AWB converge on the IMX214 within
  about 20 frames. Not yet run through the Camera app.

On r45 and later the VCP firmware runs the multimedia DVFS and sets
CAM_SEL from the camera's MMDVFS vote (user 10, OPP 0 = 624 MHz). With no
vote it sat at the floor, mmpll_d5_d2 (about 275 MHz; the bring-up kernels
had no VCP driver and ran univpll_d6, about 416 MHz). The TG then overran
(INT_TG_ERR, then DMA_ERR on YUVO/AAO) on every frame wider than a binned
mode, and the Camera app fell back to the software ISP. 0364 exports
`mtk_vcp_mmdvfs_vote()`, the overlay gives cam1 `mediatek,vcp`, and the
driver votes after CAM_A powers up and withdraws before it powers down. A
vote cast with the camera powered off hung the phone (watchdog reset).
With the vote: IMX766 4096x3072 raw 26 fps and NV12 28 fps, IMX214
4208x3120 NV12 23 fps, IMX616 3280x2464 NV12 28 fps, no TG or DMA errors,
and the Camera app streams NV12 from the hardware path.

Still wrong or untested:

- The colours: fixed, see below. The pink/green and cyan/magenta wrap
  came from CCM_R1's default, a gain of 9, not from WB_R1.
- The IMX766 IPA run aborted on the old gain model; libcamera's 0039
  replaces it.
- The IMX616 pins at 16x and 66 ms indoors.
- The viewfinder takes NV12 from a binned mode (libcamera 0058) and the
  app converts it on the CPU; CRZO (a scaled YUV output up to 640 wide)
  would avoid that. Its
  configuration (`FMT_SEL` bit 27, DMA_EN bits 19-20, its FBC) is known
  from the stock code; the scaler ratio comes per frame and is not.

CCM_R1 and GGM_R1, measured with the IMX214's solid-colour test pattern
(10-bit levels per channel, NV12 means over a patch):

- CCM_R1 computes `out = in + C x in / 64`: each coefficient is 13-bit
  signed Q6 and the identity is all zeros. With all zeros, R, G and B
  levels 512, 256, 128 come out at 129, 64, 32; a diagonal of -32 halves
  the output; an off-diagonal of 32 adds half of that input. The stock
  default the driver had taken (0x200 on the diagonal) is therefore a gain
  of 9: every value above a ninth of full scale overflowed into the
  wrapped, hue-cycling highlights. Gains of up to 1.94 on a 1023 input now
  clip cleanly at 255.
- GGM_CTRL bit 0 makes the gamma linear. The stock value the driver had
  (0x000f07ff) set it, so the LUT was never used; with it clear the LUT's
  curve applies (64 -> 50, 256 -> 145, 512 -> 196, 1023 -> 255 without
  black level).
- With OBC at a 12-bit black level of 256 (the 10-bit 64 pedestal) black
  comes out at 0 and white at 255.

The pipe also dropped frames, irregularly, once the phone was idle for
about a second: CPU idle's mcusys-off state (2100 us exit latency) and
deeper stall CAM_A's DMA. A busy CPU, or those states disabled, gave
30 fps without a gap; the driver now holds a CPU latency request of
1000 us while it streams. Binned modes (IMX766 2048x1536, IMX214
2104x1560) then run NV12 at 30 fps, full size IMX766 at 29 and IMX214 at
23.

In the Camera app (libcamera r10 with 0058-0060, linux-mt6858 r51):

- The viewfinder runs the sensors' binned modes (IMX766 2048x1536, IMX214
  2104x1560) at 30 fps, 90 frame starts and 90 frames done in 3 s, with
  the app at 2-4% CPU; it got 10 of 30 before. The capture buffers were
  write-combined, so the handler's chroma flip and the app's conversion
  read DRAM directly; the queues now allow cacheable buffers.
- The handler reports the orientation the sensor's flips give, as the
  simple pipeline handler does, so the viewfinder stands the right way
  up, and the same way as the software ISP's.
- NV12 buffers from libcamera's allocator have two planes; the handler
  looked for the chroma in the first, never flipped it, and every frame
  came out green.
- libcamera r11 (0061) applies the stock tuning's colour matrices,
  interpolated by colour temperature, on CCM_R1, and the AWB gains on
  WB_R1. WB_R1 clips at full scale (R and B gains of 2 on a 1023 white
  give 255, 255, 255), so a clipped highlight stays white through the
  matrix; folded into the matrix instead, the same white came out
  magenta. In the dim room the viewfinder's saturation is the software
  ISP's (0.13 against 0.12 on a blurred frame).
- The AGC's digital gain (0062) goes on WB_R1 too, which comes after
  AAO's sampling: all of its gains scale alike, as far as the largest
  goes, capped at 3. Without it a dim room at 33 ms and 64x analogue gain
  came out about four times darker than through the software ISP; with
  it the viewfinder's mean is 31 against the software ISP's 30.
- P1 has no noise reduction beyond BPC (the module map above): LDNR,
  YNR, CNR and NR3D are DIP modules. The viewfinder's luma noise in the
  dim room was 2.5 times the software ISP's because the app halved the
  NV12 frame by picking one pixel of each 2x2 block; it now filters with
  a [1 3 3 1] kernel each way, which brings it to 8.3 against 7.4 (chroma
  13.7/9.4 against 15.7/11.2), at 30 fps. In NEON the filter costs
  1.65 ms a frame; the app takes 14.6% of one core, against 18.1% for
  the old pick.

Autofocus (libcamera r14, 0068-0070): AFO is not set up, and AAO's windows
carry only means, so the handler measures the focus on the YUVO luma it
already maps for the chroma flip: squared differences of neighbouring
samples on every fourth line, in 8x8 zones, about 1.1 ms a frame at
2048x1536. The statistics wait for that frame, and the IPA runs libipa's
contrast detection scan on it (continuous, or AfTrigger over AfWindows)
with the software ISP's lens maps. The lens opens on acquire and closes
on release, as the simple pipeline's does. Checked in a dark room only:
both VCMs (dw9719 8-000c, dw9714 7-000c) sweep, a trigger rescans, a
frame darker than 8/255 measures no contrast, so the scan fails to
infinity, and both suspend once the camera is released. Convergence on a
lit scene, and whether the frame by which the statistics lag a lens
move shifts the peak, are still to be checked.

Reading `/dev/mem` on camsys from userspace is not safe: one read raced the
pipe's runtime suspend and reset the phone. Register state therefore comes
only from dumps inside the driver while it holds power.

Module enables recovered from the stock module classes:

| Register | Bit | Module |
| --- | --- | --- |
| EN | 0 | TG |
| EN | 1 | SEP_R1 |
| EN | 2 | BPC |
| EN | 4 | FUS |
| EN | 9 | MRG_R7 |
| EN | 11 | MRG_R5 |
| EN | 12 | LCES |
| EN | 19 | CRP_R3 (the IMGO crop) |
| EN | 26 | SEP_R2 |
| EN | 27 | SEP_R3 |
| EN2 | 3 | CRP_R5 |
| EN2 | 10 | QBIN_R5 |
| EN2 | 14 | RSS |
| EN2 | 15 | LMV |
| EN2 | 16 | CRP_R1 |
| EN2 | 19 | DM |
| EN3 | 13 | CRP_R4 |
| EN3 | 17 | MRG_R3 |
| EN3 | 19 | MRG_R13 |

Path selects:

- SEL[13:12] picks CRP_R3's source: 0 takes the front-end select in
  SEL[11:9] (6 = SEP_R1), 2 takes MRG_R3.
- FMT_SEL[11:10] is the front end's pixels per cycle, minus one.

## Open questions

- What else clips after WB_R1 (HLR is a candidate).
  in the stock pipe (HLR is a candidate).
- Where the AF statistics block sits (its manager class builds its
  register list at run time).
- The histogram (AAHO) layout.
- DIP's line-buffer width, which sets the tile width.

## References

- MediaTek ISP P1 driver for MT8183 (Jungo Lin, 2019, not merged):
  <https://lore.kernel.org/linux-media/20190510015755.51495-10-jungo.lin@mediatek.com/>
- MediaTek ISP7.x camsys for MT8188 (v2, 2025):
  <https://lists.infradead.org/pipermail/linux-mediatek/2025-July/095297.html>
- MediaTek ISP 3.0 seninf and camsv for MT8365 (BayLibre), the base of the
  current seninf/camsv drivers:
  <https://lists.infradead.org/pipermail/linux-arm-kernel/2024-July/940908.html>
- MT8189 cam clock support:
  <https://lists.infradead.org/pipermail/linux-mediatek/2025-December/102116.html>
- V4L2 generic ISP parameters:
  <https://lkml.iu.edu/hypermail/linux/kernel/2510.1/06097.html>
