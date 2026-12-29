/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * MediaTek ISP 6s P1 raw pipe (CAM_A, CAM_B) register layout, MT6858 and
 * MT6789. Offsets are from the pipe's base; every register's inner (active)
 * copy sits RAW_INNER above it.
 */
#ifndef __MTK_ISP6S_RAW_REGS_H__
#define __MTK_ISP6S_RAW_REGS_H__

#include <linux/bits.h>

#define RAW_INNER			0x8000

/* CAMCTL */
#define CAMCTL_EN			0x0004
#define CAMCTL_EN2			0x0008
#define CAMCTL_EN3			0x000c
#define CAMCTL_DMA_EN			0x0014
#define CAMCTL_DMA2_EN			0x0018
#define CAMCTL_SEL			0x0040
#define CAMCTL_SEL2			0x0044
#define CAMCTL_FMT_SEL			0x0048
#define CAMCTL_FMT2_SEL			0x004c
#define CAMCTL_FMT3_SEL			0x0050
#define CAMCTL_MISC			0x0054
#define CAMCTL_DB_EN0			0x0020
#define CAMCTL_DB_EN1			0x0024
#define CAMCTL_DB_EN2			0x0028
#define CAMCTL_DCM_DIS0			0x0030
#define CAMCTL_DCM_DIS1			0x0034
#define CAMCTL_DONE_SEL2		0x005c
#define CAMCTL_FBC_GROUP		0x0060	/* per-port FBC_EN, as CAMCTL_DMA_EN bits */
#define CAMCTL_FBC_RCNT_INC		0x0064
#define CAMCTL_SW_CTL			0x007c
#define CAMCTL_INT_EN			0x0100
#define CAMCTL_INT_STATUS		0x0104
#define CAMCTL_INT_STATUSX		0x0108	/* read without clearing */
#define CAMCTL_INT2_EN			0x0110
#define CAMCTL_INT2_STATUS		0x0114
#define CAMCTL_INT3_STATUS		0x0124
#define CAMCTL_INT4_STATUS		0x0134
#define CAMCTL_INT5_STATUSX		0x0148	/* per-DMA warnings */
#define CAMCTL_RAW_DCM_DIS		0x00b0

#define CAMCTL_EN_TG			BIT(0)
#define CAMCTL_EN_SEP			BIT(1)
#define CAMCTL_EN_CRP_R3		BIT(19)
#define CAMCTL_EN_TOP			BIT(20)	/* always set by stock CAM_TOP_CTRL */
#define CAMCTL_EN_DYUV			(BIT(24) | BIT(25))
#define CAMCTL_EN_AA			BIT(17)
#define CAMCTL_EN3_MRG_R3		BIT(17)
#define CAMCTL_EN_BPC			BIT(2)
#define CAMCTL_EN_OBC			BIT(3)
#define CAMCTL_EN_DGN			BIT(5)
#define CAMCTL_EN_LSC			BIT(6)
#define CAMCTL_EN_WB			BIT(7)
#define CAMCTL_EN2_HLR			BIT(7)
#define CAMCTL_EN2_DM			BIT(19)
#define CAMCTL_EN2_SLK			BIT(20)
#define CAMCTL_EN2_QBN_R1		BIT(18)
#define CAMCTL_EN2_CRP_R6		BIT(27)
#define CAMCTL_EN3_CCM			BIT(5)
#define CAMCTL_EN3_GGM			BIT(6)
#define CAMCTL_EN3_G2C			BIT(7)
/* the rest of the YUVO path, as stock CAM_DYUV_PIPE and friends enable it */
#define CAMCTL_EN3_CRSP			BIT(0)
#define CAMCTL_EN3_DYUV			BIT(1)
#define CAMCTL_EN3_TOP			GENMASK(4, 2)
#define CAMCTL_EN3_C42			BIT(8)
#define CAMCTL_EN3_CRP_R4		BIT(13)
#define CAMCTL_EN3_MRG_R13		BIT(19)

/* CAMCTL_DMA_EN and CAMCTL_FBC_RCNT_INC bits */
#define RAW_DMA_IMGO			BIT(0)
#define RAW_DMA_RRZO			BIT(2)
#define RAW_DMA_YUVO			BIT(4)
#define RAW_DMA_YUVBO			BIT(5)
#define RAW_DMA_AAO			BIT(8)
#define RAW_DMA_AAHO			BIT(9)
#define RAW_DMA_AFO			BIT(10)
#define RAW_DMA_FLKO			BIT(12)
#define RAW_DMA_CRZO			BIT(19)
#define RAW_DMA_CRZBO			BIT(20)
/* CAMCTL_DMA2_EN bits */
#define RAW_DMA2_LSCI			BIT(3)

/* SEL: CRP_R3 (IMGO crop) source in [13:12], front-end source in [11:9] */
#define SEL_CRP_R3_SRC			GENMASK(13, 12)
#define SEL_FRONT_SRC			GENMASK(11, 9)
#define SEL_FRONT_SEP_R1		6
#define SEL_CRP_R3_MRG_R3		2
/* the rest of SEL as stock sets it for a pure-raw IMGO path */
#define SEL_RAW_BASE			0x00070190
/* FMT2_SEL for the same path; the reset value 0x0c000000 stalls IMGO */
#define FMT2_SEL_RAW			0xfc000014
/* YUVO's format in [17:13]: 3 is 2-plane 4:2:0, G2C row 1 first */
#define FMT2_SEL_YUVO_FMT		GENMASK(17, 13)
#define YUVO_FMT_420_2P			3

/*
 * FMT_SEL: Bayer pixel ID in [1:0], IMGO's format in [8:4], the TG's input
 * format in [14:12], the TG's pixels per cycle - 1 in [19:18]
 */
#define FMT_SEL_PIX_ID			GENMASK(1, 0)
#define FMT_SEL_TG_FMT			GENMASK(14, 12)
#define FMT_SEL_TG_PIX_MODE		GENMASK(19, 18)
#define TG_FMT_RAW8			0
#define TG_FMT_RAW10			1
#define TG_FMT_RAW12			2
#define PIX_ID_B			0
#define PIX_ID_GB			1
#define PIX_ID_GR			2
#define PIX_ID_R			3
#define FMT_SEL_IMGO_SHIFT		4
#define FMT_SEL_IMGO_MASK		GENMASK(8, 4)
#define IMGO_FMT_PACK10			9
#define IMGO_FMT_PACK12			10
#define IMGO_FMT_UNPAK10		13	/* 16 bits a sample */
#define IMGO_FMT_UNPAK12		14

#define SW_CTL_RST_TRIG			BIT(0)
#define SW_CTL_RST_ST			BIT(1)
#define SW_CTL_SW_RST			BIT(2)

#define INT_VS				BIT(0)
#define INT_TG_ERR			BIT(4)
#define INT_TG_GBERR			BIT(5)
#define INT_SOF				BIT(6)
#define INT_CQ_CODE_ERR			BIT(10)
#define INT_HW_PASS1_DON		BIT(14)
#define INT_SW_PASS1_DON		BIT(16)
#define INT_DMA_ERR			BIT(23)

#define CQ_EN				0x0200

/* FBC: two registers per output, CTL1 at the port's offset */
#define FBC_IMGO			0x0e00
#define FBC_RRZO			0x0e08
#define FBC_AFO				0x0e30
#define FBC_AAO				0x0e38
#define FBC_FLKO			0x0e50
#define FBC_YUVO			0x0e68
#define FBC_YUVBO			0x0e70
#define FBC_CRZO			0x0e80
#define FBC_AAHO			0x0ea8
#define FBC_CTL1			0x0
#define FBC_CTL2			0x4
#define FBC_CTL1_EN			BIT(15)
#define FBC_CTL1_MODE			BIT(11)
#define FBC_CTL2_FBC_CNT		GENMASK(24, 16)

/* Processing modules */
#define SEP_CTL				0x0380
#define SEP_CROP			0x0384
#define SEP_VSIZE			0x0388
/* CTL[15:0] of the separators and mergers, from the stock capability table */
#define SEP_R1_CAP			0x208
#define MRG_R3_CAP			0x8
#define CRP_R3_X_POS			0x0c80
#define CRP_R3_Y_POS			0x0c84
#define CRP_R6_X_POS			0x2640
#define CRP_R6_Y_POS			0x2644
/*
 * LSC: lens shading, 16 x 16 blocks sized in Bayer quads. Its table, read by
 * LSCI, has 12 coefficients of 16 bits for each of 4 channels in each block.
 */
#define LSC_CTL1			0x05c0
#define LSC_CTL2			0x05c4	/* blocks across - 1 in [17:13], width */
#define LSC_CTL3			0x05c8	/* blocks down - 1 in [17:13], height */
#define LSC_LBLOCK			0x05cc	/* the last block's width and height */
#define LSC_RATIO_0			0x05d0	/* strength by corner, 32 is whole */
#define LSC_GAIN_TH			0x05dc
#define LSC_RATIO_1			0x05e0
#define LSC_UPB_B_GB			0x05e4
#define LSC_UPB_GR_R			0x05e8
#define LSC_CTL1_BASE			0x30400000
#define LSC_NUM				GENMASK(17, 13)
#define LSC_RATIO_FULL			0x20202020
#define LSC_ROW_BYTES			(16 * 4 * 12 * 2)
/* AA: AWB and AE statistics, written out by AAO */
#define AA_AWB_STAT_EN			0x0a00
#define AA_AWB_WIN_ORG			0x0a04
#define AA_AWB_WIN_SIZE			0x0a08
#define AA_AWB_WIN_PIT			0x0a0c
#define AA_AWB_WIN_NUM			0x0a10
#define AA_AWB_PIXEL_CNT0		0x0a54
#define AA_AWB_PIXEL_CNT1		0x0a58
#define AA_AWB_PIXEL_CNT2		0x0a5c
#define AA_AE_SE_STAT_EN		0x0b80
#define AA_AE_STAT_EN			0x0b90
#define AA_WIN_H			120
#define AA_WIN_V			90
#define AA_BLOCK_BYTES			32
#define MRG_R3_CTL			0x2740
#define MRG_R3_CROP			0x2744
#define MRG_R3_VSIZE			0x2748
#define OBC_CTL				0x04c0
#define OBC_DBS				0x04c4
#define OBC_GRAY_BLD_0			0x04c8
#define OBC_GRAY_BLD_1			0x04cc
#define OBC_WBG_RB			0x0504
#define OBC_WBG_G			0x0508
#define OBC_WBIG_RB			0x050c
#define OBC_WBIG_G			0x0510
#define OBC_OBG_RB			0x0514
#define OBC_OBG_G			0x0518
#define OBC_OFFSET_R			0x051c
#define OBC_OFFSET_GR			0x0520
#define OBC_OFFSET_GB			0x0524
#define OBC_OFFSET_B			0x0528
#define OBC_OFFSET_MASK			GENMASK(21, 0)
#define DGN_BASE			0x0580
#define WB_GAIN_1			0x0600
#define WB_GAIN_2			0x0604
#define WB_HLC				0x0608
#define RRZ_CTL				0x1100
#define RRZ_IN_IMG			0x1104
#define RRZ_OUT_IMG			0x1108
#define RRZ_HORI_STEP			0x110c
#define RRZ_VERT_STEP			0x1110
#define DM_BASE				0x1800
#define DM_TILE_EDGE			0x1838
#define CCM_CNV_1			0x1880
#define CCM_COEF_MASK			GENMASK(12, 0)	/* signed Q6, added to the identity */
#define CCM_CTRL			0x1898
#define CCM_CFC_CTRL1			0x189c
#define CCM_CFC_CTRL2			0x18a0
#define GGM_LUT				0x18c0
#define GGM_LUT_NUM			192
#define GGM_CTRL			0x1bc0
#define G2C_CONV_0A			0x1c00
#define C42_CON1			0x1c40
#define C42_CON2			0x1c44
#define CRSP_CTRL			0x1c80
#define CRSP_OUT_IMG			0x1c84
#define CRSP_STEP_OFST			0x1c88
#define CRSP_CROP_X			0x1c8c
#define CRSP_CROP_Y			0x1c90
#define CRP_R4_X_POS			0x2b80
#define CRP_R4_Y_POS			0x2b84
#define MRG_R13_CTL			0x2bc0
#define MRG_R13_CROP			0x2bc4
#define MRG_R13_VSIZE			0x2bc8
#define MRG_R14_CTL			0x2c00
#define MRG_R14_CROP			0x2c04
#define MRG_R14_VSIZE			0x2c08
#define MRG_R13_CAP			0x10
#define C42_R2_CON1			0x2d80
#define C42_R2_CON2			0x2d84
#define C42_R3_CON1			0x3e00
#define C42_R3_CON2			0x3e04

/* TG */
#define TG_SEN_MODE			0x1f00
#define TG_VF_CON			0x1f04
#define TG_SEN_GRAB_PXL			0x1f08
#define TG_SEN_GRAB_LIN			0x1f0c
#define TG_PATH_CFG			0x1f10
#define TG_INTER_ST			0x1f3c
#define TG_DCIF_CTL			0x1f68

#define TG_SEN_MODE_CMOS_EN		BIT(0)
#define TG_SEN_MODE_DBL_DATA_BUS	BIT(1)
#define TG_SEN_MODE_TIME_STP_EN		BIT(16)
#define TG_VF_CON_VFDATA_EN		BIT(0)

/* DMA: every output port is a 0x70 block */
#define DMA_SOFT_RSTSTAT		0x4000
#define DMA_FRAME_HEADER_EN1		0x40bc
#define DMA_IMGO			0x4820
#define DMA_RRZO			0x4900
#define DMA_YUVO			0x49e0
#define DMA_YUVBO			0x4a50
#define DMA_CRZO			0x4b30
#define DMA_CRZBO			0x4ba0
#define DMA_AAHO			0x4430
#define DMA_AAO				0x44a0
#define DMA_LSCI			0x4390
#define DMA_AFO				0x4510
#define DMA_FLKO			0x4580
#define DMA_BASE_ADDR			0x00
#define DMA_OFST_ADDR			0x04
#define DMA_DRS				0x08
#define DMA_XSIZE			0x0c
#define DMA_YSIZE			0x10
#define DMA_STRIDE			0x14
#define DMA_CON				0x18
#define DMA_CON2			0x1c
#define DMA_CON3			0x20
#define DMA_CROP			0x24

#define DMA_ERR_IMGO			0x4068
#define DMA_ERR_YUVO			0x4078
#define DMA_ERR_AAO			0x4048
#define DMA_ERR_LSCI			0x403c

#endif /* __MTK_ISP6S_RAW_REGS_H__ */
