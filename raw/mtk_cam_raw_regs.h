/* SPDX-License-Identifier: GPL-2.0 */
/*
 * MediaTek ISP 6s P1 raw pipe (CAM_A/CAM_B) registers, as used by the
 * MT6858 and MT6789. Offsets are from the pipe's base; the inner (active)
 * copy of every register sits 0x8000 above it.
 */
#ifndef __MTK_CAM_RAW_REGS_H__
#define __MTK_CAM_RAW_REGS_H__

#define RAW_INNER_OFFSET		0x8000

#define RAW_CTL_EN			0x0004
#define RAW_CTL_EN2			0x0008
#define RAW_CTL_EN3			0x000c
#define RAW_CTL_EN4			0x0010
#define RAW_CTL_DMA_EN			0x0014
#define RAW_CTL_DMA2_EN			0x0018
#define RAW_CTL_SEL			0x0040
#define RAW_CTL_SEL2			0x0044
#define RAW_CTL_FMT_SEL			0x0048
#define RAW_CTL_FMT2_SEL		0x004c
#define RAW_CTL_MISC			0x0054
#define RAW_CTL_DONE_SEL		0x0058
#define RAW_CTL_DONE_SEL2		0x005c
#define RAW_CTL_FBC_RCNT_INC		0x0064
#define RAW_CTL_START			0x0074
#define RAW_CTL_START_ST		0x0078
#define RAW_CTL_SW_CTL			0x007c
#define RAW_CTL_SW_PASS1_DONE		0x0080
#define RAW_CTL_TWIN_STATUS		0x00a8
#define RAW_CTL_INT_EN			0x0100
#define RAW_CTL_INT_STATUS		0x0104
#define RAW_CTL_INT2_EN			0x0110
#define RAW_CTL_INT2_STATUS		0x0114
#define RAW_CTL_INT3_EN			0x0120
#define RAW_CTL_INT3_STATUS		0x0124
#define RAW_CTL_INT4_EN			0x0130
#define RAW_CTL_INT4_STATUS		0x0134
#define RAW_CTL_INT5_EN			0x0140
#define RAW_CTL_INT5_STATUS		0x0144

#define RAW_CQ_EN			0x0200

#define RAW_FBC_IMGO_CTL1		0x0e00
#define RAW_FBC_IMGO_CTL2		0x0e04

#define RAW_TG_SEN_MODE			0x1f00
#define RAW_TG_VF_CON			0x1f04
#define RAW_TG_SEN_GRAB_PXL		0x1f08
#define RAW_TG_SEN_GRAB_LIN		0x1f0c
#define RAW_TG_PATH_CFG			0x1f10
#define RAW_TG_INTER_ST			0x1f3c

#define RAW_DMA_SOFT_RSTSTAT		0x4000
#define RAW_DMA_IMGO_ERR_STAT		0x4068
#define RAW_DMA_FRAME_HEADER_EN1	0x40bc

/* Every output DMA port is a 0x70-byte block. */
#define RAW_DMA_IMGO			0x4820
#define RAW_DMA_BASE_ADDR		0x00
#define RAW_DMA_OFST_ADDR		0x04
#define RAW_DMA_DRS			0x08
#define RAW_DMA_XSIZE			0x0c
#define RAW_DMA_YSIZE			0x10
#define RAW_DMA_STRIDE			0x14
#define RAW_DMA_CON			0x18
#define RAW_DMA_CON2			0x1c
#define RAW_DMA_CON3			0x20
#define RAW_DMA_CROP			0x24

#define RAW_DMA_EN_IMGO			BIT(0)

#define RAW_SW_CTL_RST_TRIG		BIT(0)
#define RAW_SW_CTL_RST_ST		BIT(1)
#define RAW_SW_CTL_SW_RST		BIT(2)

#define RAW_TG_SEN_MODE_CMOS_EN		BIT(0)
#define RAW_TG_SEN_MODE_DBL_DATA_BUS	BIT(1)
#define RAW_TG_SEN_MODE_TIME_STP_EN	BIT(16)
#define RAW_TG_VF_CON_VFDATA_EN		BIT(0)

#define RAW_FBC_EN			BIT(15)
#define RAW_FBC_MODE			BIT(11)

#define RAW_INT_VS			BIT(0)
#define RAW_INT_TG_ERR			BIT(4)
#define RAW_INT_TG_GBERR		BIT(5)
#define RAW_INT_SOF			BIT(6)
#define RAW_INT_HW_PASS1_DON		BIT(14)
#define RAW_INT_SW_PASS1_DON		BIT(16)
#define RAW_INT_DMA_ERR			BIT(23)

#endif /* __MTK_CAM_RAW_REGS_H__ */
