// SPDX-License-Identifier: GPL-2.0-only
/*
 * MediaTek ISP 6s P1 raw pipe: hardware programming and interrupts.
 */

#include <linux/bitfield.h>
#include <linux/interrupt.h>
#include <linux/iopoll.h>
#include <linux/media-bus-format.h>
#include <linux/pm_runtime.h>
#include <linux/slab.h>
#include <media/v4l2-event.h>

#include "mtk_isp6s_params.h"
#include "mtk_isp6s_raw.h"
#include "mtk_isp6s_raw_regs.h"

/* DMA FIFO thresholds and priorities, as the stock driver sets them */

/* Bring-up overrides; -1 keeps the driver's value. Not for merging. */
static int dbg_en = -1, dbg_en2 = -1, dbg_en3 = -1, dbg_sel = -1, dbg_sel2 = -1;
static int dbg_fmt = -1, dbg_fmt2 = -1, dbg_misc = -1, dbg_tg = -1;
module_param(dbg_en, int, 0644);
module_param(dbg_en2, int, 0644);
module_param(dbg_en3, int, 0644);
module_param(dbg_sel, int, 0644);
module_param(dbg_sel2, int, 0644);
module_param(dbg_fmt, int, 0644);
module_param(dbg_fmt2, int, 0644);
module_param(dbg_misc, int, 0644);
module_param(dbg_tg, int, 0644);
#define DBG_SYS_BASE	0x1a000000
#define DBG_SYS_SIZE	0x80000
#define DBG(v, def)	((v) >= 0 ? (u32)(v) : (def))
static char *dbg_regs = "";
module_param(dbg_regs, charp, 0644);

/* "off=val,off=val": raw writes after the configuration, for bring-up. */
static void mtk_raw_dbg_regs(struct mtk_raw *raw)
{
	char *buf, *p, *tok;
	u32 off, val;

	buf = kstrdup(dbg_regs, GFP_KERNEL);
	if (!buf)
		return;
	for (p = buf; (tok = strsep(&p, ",")); ) {
		char *eq = strchr(tok, '=');

		if (!eq)
			continue;
		*eq = 0;
		if (kstrtou32(tok, 0, &off) || kstrtou32(eq + 1, 0, &val) ||
		    off >= RAW_INNER || off & 3)
			continue;
		raw_write(raw, off, val);
	}
	kfree(buf);
}

#define RAW_INT_MASK	(INT_TG_ERR | INT_TG_GBERR | INT_SOF | INT_SW_PASS1_DON | \
			 INT_DMA_ERR)

/*
 * Starting points for the YUV path, as the stock tuning code writes them for
 * the lowest ISO with the shading link (SLK) off: demosaic and gamma from the
 * stock tuning data, an identity colour matrix and BT.601 RGB to YUV.
 * DM_INTP_CRS bit 30 bypasses the demosaic; stock sets it only with DM off.
 */
static const struct {
	u16 reg;
	u32 val;
} mtk_raw_yuv_tuning[] = {
	{ 0x1800, 0x0002e0a6 }, { 0x1804, 0x1430a63f }, { 0x1808, 0x01600600 },
	{ 0x180c, 0x07fefb30 }, { 0x1810, 0x0361124f }, { 0x1814, 0x00383020 },
	{ 0x1818, 0x08421000 }, { 0x181c, 0x41028000 }, { 0x1820, 0x1e1e1e90 },
	{ 0x1824, 0x559c6800 }, { 0x1828, 0x3c84448c }, { 0x182c, 0x004b9486 },
	{ 0x1830, 0x00323264 }, { 0x1834, 0x00000000 }, { DM_TILE_EDGE, 0xf },
	{ 0x183c, 0x00002626 }, { 0x1840, 0x0000000f }, { 0x1844, 0x00000410 },
	{ 0x1848, 0x00000018 }, { 0x1854, 0x00000053 }, { 0x1858, 0x00000210 },
	{ 0x185c, 0x00000000 }, { 0x1860, 0x00007894 }, { 0x1864, 0x000000c0 },
	/* CCM: 13-bit signed Q9 pairs */
	{ CCM_CNV_1, 0x200 }, { CCM_CNV_1 + 0x4, 0 }, { CCM_CNV_1 + 0x8, 0x200 << 16 },
	{ CCM_CNV_1 + 0xc, 0 }, { CCM_CNV_1 + 0x10, 0 }, { CCM_CNV_1 + 0x14, 0x200 },
	{ CCM_CTRL, 0x40 }, { CCM_CFC_CTRL1, 0x0fdf0020 }, { CCM_CFC_CTRL2, 0x1ce729ce },
	{ GGM_CTRL, 0x000f07ff },
};

static const u32 mtk_raw_ggm_default[GGM_LUT_NUM] = {
	0x00000000, 0x00401004, 0x00802008, 0x00c0300c, 0x01004010, 0x01405014,
	0x01806018, 0x01c0701c, 0x02008020, 0x02609826, 0x02c0b02c, 0x0320c832,
	0x0380e038, 0x03e0f83e, 0x04411044, 0x04a1284a, 0x05014050, 0x05816058,
	0x06018060, 0x0681a068, 0x0701c070, 0x0781e078, 0x08020080, 0x08822088,
	0x09024090, 0x09625896, 0x09c2709c, 0x0a4290a4, 0x0ac2b0ac, 0x0b22c8b2,
	0x0b82e0b8, 0x0c0300c0, 0x0c8320c8, 0x0ce338ce, 0x0d4350d4, 0x0dc370dc,
	0x0e4390e4, 0x0ea3a8ea, 0x0f03c0f0, 0x0f63d8f6, 0x0fc3f0fc, 0x10240902,
	0x10842108, 0x10c4310c, 0x11044110, 0x11645916, 0x11c4711c, 0x12248922,
	0x1284a128, 0x12c4b12c, 0x1304c130, 0x1364d936, 0x13c4f13c, 0x14050140,
	0x14451144, 0x14852148, 0x14c5314c, 0x15054150, 0x15455154, 0x15a5695a,
	0x16058160, 0x16459164, 0x1685a168, 0x16c5b16c, 0x1705c170, 0x1785e178,
	0x18060180, 0x18862188, 0x19064190, 0x19866198, 0x1a0681a0, 0x1a86a1a8,
	0x1b06c1b0, 0x1b86e1b8, 0x1c0701c0, 0x1c4711c4, 0x1cc731cc, 0x1d4751d4,
	0x1dc771dc, 0x1e0781e0, 0x1e87a1e8, 0x1f07c1f0, 0x1f87e1f8, 0x20080200,
	0x20882208, 0x20c8320c, 0x21485214, 0x21886218, 0x21c8721c, 0x22489224,
	0x2288a228, 0x22c8b22c, 0x2308c230, 0x2348d234, 0x23c8f23c, 0x24090240,
	0x24491244, 0x24c9324c, 0x25495254, 0x26098260, 0x2689a268, 0x2709c270,
	0x2789e278, 0x280a0280, 0x288a2288, 0x290a4290, 0x298a6298, 0x2a0a82a0,
	0x2a8aa2a8, 0x2acab2ac, 0x2b4ad2b4, 0x2b8ae2b8, 0x2c0b02c0, 0x2c4b12c4,
	0x2c8b22c8, 0x2d0b42d0, 0x2d4b52d4, 0x2d8b62d8, 0x2dcb72dc, 0x2e4b92e4,
	0x2e8ba2e8, 0x2ecbb2ec, 0x2f4bd2f4, 0x2f8be2f8, 0x300c0300, 0x304c1304,
	0x308c2308, 0x30cc330c, 0x310c4310, 0x314c5314, 0x318c6318, 0x31cc731c,
	0x320c8320, 0x324c9324, 0x328ca328, 0x330cc330, 0x334cd334, 0x338ce338,
	0x340d0340, 0x344d1344, 0x348d2348, 0x34cd334c, 0x350d4350, 0x354d5354,
	0x358d6358, 0x35cd735c, 0x360d8360, 0x364d9364, 0x368da368, 0x36cdb36c,
	0x370dc370, 0x374dd374, 0x378de378, 0x37cdf37c, 0x380e0380, 0x384e1384,
	0x388e2388, 0x38ce338c, 0x38ce338c, 0x390e4390, 0x394e5394, 0x398e6398,
	0x398e6398, 0x39ce739c, 0x3a0e83a0, 0x3a4e93a4, 0x3a8ea3a8, 0x3aceb3ac,
	0x3b0ec3b0, 0x3b4ed3b4, 0x3b8ee3b8, 0x3bcef3bc, 0x3c0f03c0, 0x3c4f13c4,
	0x3c4f13c4, 0x3c8f23c8, 0x3ccf33cc, 0x3d0f43d0, 0x3d0f43d0, 0x3d4f53d4,
	0x3d8f63d8, 0x3dcf73dc, 0x3e0f83e0, 0x3e4f93e4, 0x3e8fa3e8, 0x3e8fa3e8,
	0x3ecfb3ec, 0x3ecfb3ec, 0x3f0fc3f0, 0x3f4fd3f4, 0x3f8fe3f8, 0x3fcff3fc,
};

/*
 * G2C rows: 11-bit signed Q9, BT.601 full range. The U and V offsets
 * (CONV_1B/2B [25:16]) stay 0: YUVO's chroma is two's complement and
 * saturates at +-127, so an offset of 128 cannot be applied here.
 */
#define G2C_ROW(r, g, b)	{ (((g) & 0x7ff) << 16) | ((r) & 0x7ff), (b) & 0x7ff }

static const u32 mtk_raw_g2c[3][2] = {
	G2C_ROW(153, 301, 58), G2C_ROW(-86, -170, 256), G2C_ROW(256, -214, -42),
};

static void mtk_raw_setup_yuv_modules(struct mtk_raw *raw, bool nv21)
{
	unsigned int i, row;

	for (i = 0; i < ARRAY_SIZE(mtk_raw_yuv_tuning); i++)
		raw_write(raw, mtk_raw_yuv_tuning[i].reg, mtk_raw_yuv_tuning[i].val);
	/* The gamma LUT is SRAM that the double buffer never copies: write it live */
	for (i = 0; i < GGM_LUT_NUM; i++)
		raw_write(raw, RAW_INNER + GGM_LUT + 4 * i, mtk_raw_ggm_default[i]);

	/* YUVO writes row 1 first: swap the chroma rows for NV21 */
	for (i = 0; i < 3; i++) {
		row = !nv21 || !i ? i : 3 - i;
		raw_write(raw, G2C_CONV_0A + 8 * i, mtk_raw_g2c[row][0]);
		raw_write(raw, G2C_CONV_0A + 8 * i + 4, mtk_raw_g2c[row][1]);
	}
}

struct mtk_raw_dma_port {
	u32 dma;
	u32 base;
	u32 fbc;
	/* FIFO size and ultra/urgent thresholds: CON, CON2, CON3, DRS */
	u32 con, con2, con3, drs;
};

static const struct mtk_raw_dma_port raw_ports[] = {
	{ RAW_DMA_IMGO, DMA_IMGO, FBC_IMGO, 0x80000600, 0x0099004c, 0, 0x81330099 },
	{ RAW_DMA_YUVO, DMA_YUVO, FBC_YUVO, 0x80000280, 0x00400020, 0, 0x80800040 },
	{ RAW_DMA_YUVBO, DMA_YUVBO, FBC_YUVBO, 0x80000140, 0x00200010, 0, 0x80400020 },
	{ RAW_DMA_AAO, DMA_AAO, FBC_AAO, 0x80000100, 0x0190000c, 0, 0x80330019 },
};

static const struct mtk_raw_dma_port *raw_port(u32 dma)
{
	unsigned int i;

	for (i = 0; i < ARRAY_SIZE(raw_ports); i++)
		if (raw_ports[i].dma == dma)
			return &raw_ports[i];

	return NULL;
}

int mtk_raw_reset(struct mtk_raw *raw)
{
	u32 val;
	int ret;

	raw_write(raw, CAMCTL_SW_CTL, 0);
	raw_write(raw, CAMCTL_SW_CTL, SW_CTL_RST_TRIG);
	ret = readl_poll_timeout_atomic(raw->regs + CAMCTL_SW_CTL, val,
					val & SW_CTL_RST_ST, 10, 100000);
	raw_write(raw, CAMCTL_SW_CTL, SW_CTL_SW_RST);
	raw_write(raw, CAMCTL_SW_CTL, 0);
	if (ret)
		dev_err(raw->dev, "reset timed out, DMA_SOFT_RSTSTAT 0x%x\n",
			raw_read(raw, DMA_SOFT_RSTSTAT));

	return ret;
}

void mtk_raw_dump(struct mtk_raw *raw, const char *when)
{
	void __iomem *in = raw->regs + RAW_INNER;

	dev_info(raw->dev,
		 "%s: EN %08x/%08x/%08x DMA %08x SEL %08x/%08x FMT %08x/%08x MISC %08x TG %08x/%08x %08x/%08x INTER %08x\n",
		 when, readl(in + CAMCTL_EN), readl(in + CAMCTL_EN2), readl(in + CAMCTL_EN3),
		 readl(in + CAMCTL_DMA_EN), readl(in + CAMCTL_SEL), readl(in + CAMCTL_SEL2),
		 readl(in + CAMCTL_FMT_SEL), readl(in + CAMCTL_FMT2_SEL), readl(in + CAMCTL_MISC),
		 readl(in + TG_SEN_MODE), readl(in + TG_VF_CON), readl(in + TG_SEN_GRAB_PXL),
		 readl(in + TG_SEN_GRAB_LIN), raw_read(raw, TG_INTER_ST));
	dev_info(raw->dev,
		 "%s: IMGO %08x x%x y%x s%x err %08x fbc %08x/%08x YUVO %08x err %08x fbc %08x/%08x rst %08x int3 %08x int4 %08x\n",
		 when, readl(in + DMA_IMGO + DMA_BASE_ADDR), readl(in + DMA_IMGO + DMA_XSIZE),
		 readl(in + DMA_IMGO + DMA_YSIZE), readl(in + DMA_IMGO + DMA_STRIDE),
		 raw_read(raw, DMA_ERR_IMGO), raw_read(raw, FBC_IMGO), raw_read(raw, FBC_IMGO + 4),
		 readl(in + DMA_YUVO + DMA_BASE_ADDR), raw_read(raw, DMA_ERR_YUVO),
		 raw_read(raw, FBC_YUVO), raw_read(raw, FBC_YUVO + 4),
		 raw_read(raw, DMA_SOFT_RSTSTAT), raw_read(raw, CAMCTL_INT3_STATUS),
		 raw_read(raw, CAMCTL_INT4_STATUS));
}

static void mtk_raw_dma_setup(struct mtk_raw *raw, u32 dma, u32 xsize, u32 ysize,
			      u32 stride)
{
	const struct mtk_raw_dma_port *p = raw_port(dma);

	raw_write(raw, p->base + DMA_XSIZE, xsize - 1);
	raw_write(raw, p->base + DMA_YSIZE, ysize - 1);
	raw_write(raw, p->base + DMA_STRIDE, stride);
	raw_write(raw, p->base + DMA_OFST_ADDR, 0);
	raw_write(raw, p->base + DMA_CROP, 0);
	raw_write(raw, p->base + DMA_CON, p->con);
	raw_write(raw, p->base + DMA_CON2, p->con2);
	raw_write(raw, p->base + DMA_CON3, p->con3);
	raw_write(raw, p->base + DMA_DRS, p->drs);
	raw_write(raw, p->fbc + FBC_CTL1, 0);
	raw_write(raw, p->fbc + FBC_CTL1, FBC_CTL1_EN | FBC_CTL1_MODE);
}

/*
 * Black level: OBC adds the (negative) offset and scales the remaining range
 * back to 12 bits (OBG, Q9). Its own white balance pair (WBG/WBIG) stays at
 * 1.0 as WB applies the gains. DBS and GRAY_BLD are the stock tuning values,
 * the same for every sensor on the phone.
 */
static void mtk_raw_params_write(struct mtk_raw *raw)
{
	const struct mtk_raw_params *p = &raw->params;
	u32 obg[4], en = 0;
	unsigned int i;

	if (p->enabled & BIT(MTK_ISP6S_PARAMS_BLC)) {
		for (i = 0; i < 4; i++) {
			u32 range = 4095 - p->blc[i];

			obg[i] = (512 * 4095 + range / 2) / range;
			raw_write(raw, OBC_OFFSET_R + 4 * i, -(s32)p->blc[i] & OBC_OFFSET_MASK);
		}
		raw_write(raw, OBC_DBS, 0x110);
		raw_write(raw, OBC_GRAY_BLD_0, 0x64);
		raw_write(raw, OBC_GRAY_BLD_1, 0x2ab10d00);
		raw_write(raw, OBC_WBG_RB, 0x200 << 16 | 0x200);
		raw_write(raw, OBC_WBG_G, 0x200);
		raw_write(raw, OBC_WBIG_RB, 0x200 << 16 | 0x200);
		raw_write(raw, OBC_WBIG_G, 0x200);
		raw_write(raw, OBC_OBG_RB, obg[3] << 16 | obg[0]);
		raw_write(raw, OBC_OBG_G, obg[2] << 16 | obg[1]);
		en |= CAMCTL_EN_OBC;
	}
	if (p->enabled & BIT(MTK_ISP6S_PARAMS_WB)) {
		raw_write(raw, WB_GAIN_1, p->wb[2] << 16 | p->wb[3]);
		raw_write(raw, WB_GAIN_2, p->wb[0] << 16 | p->wb[1]);
		en |= CAMCTL_EN_WB;
	}
	raw_update(raw, CAMCTL_EN, CAMCTL_EN_OBC | CAMCTL_EN_WB, en);
}

/*
 * Take the next params buffer, if any, into the pipe: its blocks replace the
 * current settings from frame @frame on, the sequence the buffer returns with.
 * Called with raw->lock held.
 */
static void mtk_raw_params_next(struct mtk_raw *raw, u32 frame)
{
	struct mtk_raw_video *node = &raw->nodes[MTK_RAW_NODE_PARAMS];
	struct mtk_raw_buffer *buf;

	if (!node->streaming)
		return;
	buf = list_first_entry_or_null(&node->queued, struct mtk_raw_buffer, list);
	if (!buf)
		return;
	list_del(&buf->list);

	if (buf->params.enabled & BIT(MTK_ISP6S_PARAMS_BLC))
		memcpy(raw->params.blc, buf->params.blc, sizeof(raw->params.blc));
	if (buf->params.enabled & BIT(MTK_ISP6S_PARAMS_WB))
		memcpy(raw->params.wb, buf->params.wb, sizeof(raw->params.wb));
	raw->params.enabled = (raw->params.enabled & ~buf->params_set) | buf->params.enabled;
	mtk_raw_params_write(raw);

	buf->vb.sequence = frame;
	buf->vb.vb2_buf.timestamp = ktime_get_ns();
	vb2_buffer_done(&buf->vb.vb2_buf, VB2_BUF_STATE_DONE);
}

/* Hand the node's next buffer to the hardware; called with raw->lock held. */
static void mtk_raw_node_queue_next(struct mtk_raw *raw, struct mtk_raw_video *node)
{
	struct mtk_raw_buffer *buf;
	u32 inc = 0;

	if (node->next)
		return;

	buf = list_first_entry_or_null(&node->queued, struct mtk_raw_buffer, list);
	if (!buf)
		return;
	list_del(&buf->list);
	node->next = buf;

	if (node->desc->dma & RAW_DMA_IMGO) {
		raw_write(raw, DMA_IMGO + DMA_BASE_ADDR, buf->daddr);
		inc |= RAW_DMA_IMGO;
	}
	if (node->desc->dma & RAW_DMA_YUVO) {
		raw_write(raw, DMA_YUVO + DMA_BASE_ADDR, buf->daddr);
		raw_write(raw, DMA_YUVBO + DMA_BASE_ADDR, buf->daddr +
			  node->pix.plane_fmt[0].bytesperline * node->pix.height);
		inc |= RAW_DMA_YUVO | RAW_DMA_YUVBO;
	}
	if (node->desc->dma & RAW_DMA_AAO) {
		raw_write(raw, DMA_AAO + DMA_BASE_ADDR, buf->daddr);
		inc |= RAW_DMA_AAO;
	}
	raw_write(raw, CAMCTL_FBC_RCNT_INC, inc);
}

/*
 * AA gathers AWB and AE statistics over AA_WIN_H x AA_WIN_V windows, centred,
 * 4-pixel aligned across and 2 down; AAO writes AA_BLOCK_BYTES per window.
 * AA takes its input through QBN_R1 and CRP_R6. The thresholds left at reset
 * and the gains at 1.0 (0x200) are for userspace to tune.
 */
static const struct {
	u16 reg;
	u32 val;
} mtk_raw_aa_default[] = {
	{ 0x0a14, 0x02000200 }, { 0x0a18, 0x200 }, { 0x0acc, 0x200 },
	{ 0x0ad4, 0x200 }, { 0x0adc, 0x00090200 }, { 0x0ae4, 0x02000200 },
	{ 0x0ae8, 0x200 }, { 0x0aec, 0x0fff0fff }, { 0x0af0, 0xfff },
	{ 0x0af4, 0x200 }, { 0x0afc, 0x200 }, { 0x0b04, 0x00090200 },
	{ AA_AE_SE_STAT_EN, 0x7 }, { AA_AE_STAT_EN, 1 }, { 0x0b94, 1 },
	{ 0x0b98, 0x40000 },
};

static void mtk_raw_setup_aa(struct mtk_raw *raw, u32 w, u32 h)
{
	u32 ww = (w / AA_WIN_H) & ~3, wh = (h / AA_WIN_V) & ~1;
	u32 ox = ((w - ww * AA_WIN_H) / 2) & ~1, oy = ((h - wh * AA_WIN_V) / 2) & ~1;
	u32 q = ww * wh / 4;
	unsigned int i;

	raw_write(raw, CRP_R6_X_POS, (w - 1) << 16);
	raw_write(raw, CRP_R6_Y_POS, (h - 1) << 16);

	raw_write(raw, AA_AWB_WIN_ORG, oy << 16 | ox);
	raw_write(raw, AA_AWB_WIN_SIZE, wh << 16 | ww);
	raw_write(raw, AA_AWB_WIN_PIT, wh << 16 | ww);
	raw_write(raw, AA_AWB_WIN_NUM, AA_WIN_V << 16 | AA_WIN_H);
	/* Reciprocals of the per-channel pixel counts, Q24, as stock checks them */
	raw_write(raw, AA_AWB_PIXEL_CNT0, ((1 << 24) + q / 2) / q);
	raw_write(raw, AA_AWB_PIXEL_CNT1, ((1 << 24) + q) / (2 * q));
	raw_write(raw, AA_AWB_PIXEL_CNT2, ((1 << 24) + q / 2) / q);
	for (i = 0; i < ARRAY_SIZE(mtk_raw_aa_default); i++)
		raw_write(raw, mtk_raw_aa_default[i].reg, mtk_raw_aa_default[i].val);
	raw_write(raw, AA_AWB_STAT_EN, 1);

	mtk_raw_dma_setup(raw, RAW_DMA_AAO, AA_WIN_H * AA_BLOCK_BYTES, AA_WIN_V,
			  AA_WIN_H * AA_BLOCK_BYTES);
}

static void mtk_raw_setup_yuv(struct mtk_raw *raw, struct mtk_raw_video *node)
{
	u32 bpl = node->pix.plane_fmt[0].bytesperline;
	u32 w = node->pix.width, h = node->pix.height;

	mtk_raw_dma_setup(raw, RAW_DMA_YUVO, w, h, bpl);
	mtk_raw_dma_setup(raw, RAW_DMA_YUVBO, w, h / 2, bpl);

	/* MRG_R13/R14 merge the two-pixel stream for CRP_R4, C42 and CRSP */
	raw_write(raw, MRG_R13_CTL, 0x001f0000 | MRG_R13_CAP);
	raw_write(raw, MRG_R13_CROP, (w - 1) << 16);
	raw_write(raw, MRG_R13_VSIZE, h);
	raw_write(raw, MRG_R14_CTL, 0x001f0000 | MRG_R13_CAP);
	raw_write(raw, MRG_R14_CROP, (w - 1) << 16);
	raw_write(raw, MRG_R14_VSIZE, h);
	raw_write(raw, CRP_R4_X_POS, (w - 1) << 16);
	raw_write(raw, CRP_R4_Y_POS, (h - 1) << 16);
	raw_write(raw, C42_CON1, 1);
	raw_write(raw, C42_CON2, 0xf);
	raw_write(raw, C42_R2_CON1, 1);
	raw_write(raw, C42_R2_CON2, 0xf);
	raw_write(raw, C42_R3_CON1, 1);
	raw_write(raw, C42_R3_CON2, 0xf);
	raw_write(raw, CRSP_CTRL, 0x80000002);
	raw_write(raw, CRSP_OUT_IMG, h << 16 | w);
	raw_write(raw, CRSP_STEP_OFST, 0x01040004);
	raw_write(raw, CRSP_CROP_X, (w - 1) << 16);
	raw_write(raw, CRSP_CROP_Y, (h - 1) << 16);

	mtk_raw_setup_yuv_modules(raw, node->fmt->nv21);
}

static enum hrtimer_restart mtk_raw_dbg_timer(struct hrtimer *t);

/* The TG's input format and the Bayer order, from the sink's bus code */
static u32 mtk_raw_fmt_sel_input(u32 code)
{
	u32 tg, id;

	switch (code) {
	case MEDIA_BUS_FMT_SBGGR8_1X8:
	case MEDIA_BUS_FMT_SGBRG8_1X8:
	case MEDIA_BUS_FMT_SGRBG8_1X8:
	case MEDIA_BUS_FMT_SRGGB8_1X8:
		tg = TG_FMT_RAW8;
		break;
	case MEDIA_BUS_FMT_SBGGR12_1X12:
	case MEDIA_BUS_FMT_SGBRG12_1X12:
	case MEDIA_BUS_FMT_SGRBG12_1X12:
	case MEDIA_BUS_FMT_SRGGB12_1X12:
		tg = TG_FMT_RAW12;
		break;
	default:
		tg = TG_FMT_RAW10;
		break;
	}

	switch (code) {
	case MEDIA_BUS_FMT_SBGGR8_1X8:
	case MEDIA_BUS_FMT_SBGGR10_1X10:
	case MEDIA_BUS_FMT_SBGGR12_1X12:
		id = PIX_ID_B;
		break;
	case MEDIA_BUS_FMT_SGBRG8_1X8:
	case MEDIA_BUS_FMT_SGBRG10_1X10:
	case MEDIA_BUS_FMT_SGBRG12_1X12:
		id = PIX_ID_GB;
		break;
	case MEDIA_BUS_FMT_SGRBG8_1X8:
	case MEDIA_BUS_FMT_SGRBG10_1X10:
	case MEDIA_BUS_FMT_SGRBG12_1X12:
		id = PIX_ID_GR;
		break;
	default:
		id = PIX_ID_R;
		break;
	}

	return FIELD_PREP(FMT_SEL_TG_FMT, tg) | FIELD_PREP(FMT_SEL_PIX_ID, id);
}

int mtk_raw_hw_start(struct mtk_raw *raw)
{
	struct v4l2_subdev_state *state;
	const struct v4l2_mbus_framefmt *sink;
	struct mtk_raw_video *rawnode = &raw->nodes[MTK_RAW_NODE_RAW];
	struct mtk_raw_video *yuvnode = &raw->nodes[MTK_RAW_NODE_YUV];
	struct mtk_raw_video *statnode = &raw->nodes[MTK_RAW_NODE_STATS];
	u32 w, h, dma = 0, fmt_sel;
	unsigned long flags;
	int ret;

	state = v4l2_subdev_lock_and_get_active_state(&raw->sd);
	sink = v4l2_subdev_state_get_format(state, MTK_RAW_PAD_SINK);
	w = sink->width;
	h = sink->height;
	fmt_sel = mtk_raw_fmt_sel_input(sink->code);
	v4l2_subdev_unlock_state(state);

	ret = mtk_raw_reset(raw);
	if (ret)
		return ret;

	raw_write(raw, CAMCTL_INT_EN, 0);
	raw_write(raw, CQ_EN, 0);
	raw_write(raw, DMA_FRAME_HEADER_EN1, 0);

	raw_write(raw, TG_SEN_MODE, DBG(dbg_tg, TG_SEN_MODE_TIME_STP_EN | TG_SEN_MODE_DBL_DATA_BUS));
	raw_write(raw, TG_SEN_GRAB_PXL, w << 16);
	raw_write(raw, TG_SEN_GRAB_LIN, h << 16);

	if (rawnode->streaming) {
		mtk_raw_dma_setup(raw, RAW_DMA_IMGO, w * rawnode->fmt->bpp / 8, h,
				  rawnode->pix.plane_fmt[0].bytesperline);
		fmt_sel |= rawnode->fmt->imgo_fmt << FMT_SEL_IMGO_SHIFT;
		dma |= RAW_DMA_IMGO;
	}
	if (yuvnode->streaming) {
		mtk_raw_setup_yuv(raw, yuvnode);
		dma |= RAW_DMA_YUVO | RAW_DMA_YUVBO;
	}
	if (statnode->streaming) {
		mtk_raw_setup_aa(raw, w, h);
		dma |= RAW_DMA_AAO;
	}

	/*
	 * Two pixels per cycle from the TG: SEP_R1 takes them, MRG_R3 merges them
	 * back, CRP_R3 crops for IMGO. As the stock userspace configures it.
	 */
	raw_write(raw, SEP_CTL, 0x000f0000 | SEP_R1_CAP);
	raw_write(raw, SEP_CROP, (w - 1) << 16);
	raw_write(raw, SEP_VSIZE, h);
	raw_write(raw, MRG_R3_CTL, 0x001f0000 | MRG_R3_CAP);
	raw_write(raw, MRG_R3_CROP, (w - 1) << 16);
	raw_write(raw, MRG_R3_VSIZE, h);
	raw_write(raw, CRP_R3_X_POS, (w - 1) << 16);
	raw_write(raw, CRP_R3_Y_POS, (h - 1) << 16);
	fmt_sel |= FIELD_PREP(FMT_SEL_TG_PIX_MODE, 1);

	raw_write(raw, CAMCTL_EN, DBG(dbg_en, CAMCTL_EN_TG | CAMCTL_EN_SEP | CAMCTL_EN_CRP_R3 |
				  CAMCTL_EN_TOP | (yuvnode->streaming ? CAMCTL_EN_DYUV : 0) |
				  (statnode->streaming ? CAMCTL_EN_AA : 0)));
	raw_write(raw, CAMCTL_EN2, DBG(dbg_en2, BIT(11) | BIT(13) |
				   (yuvnode->streaming ? CAMCTL_EN2_DM : 0) |
				   (statnode->streaming ? CAMCTL_EN2_QBN_R1 | CAMCTL_EN2_CRP_R6 : 0)));
	raw_write(raw, CAMCTL_EN3, DBG(dbg_en3, CAMCTL_EN3_MRG_R3 | (yuvnode->streaming ?
				   CAMCTL_EN3_CRSP | CAMCTL_EN3_DYUV | CAMCTL_EN3_TOP |
				   CAMCTL_EN3_CCM | CAMCTL_EN3_GGM | CAMCTL_EN3_G2C |
				   CAMCTL_EN3_C42 | CAMCTL_EN3_CRP_R4 | CAMCTL_EN3_MRG_R13 : 0)));
	raw_write(raw, CAMCTL_SEL, DBG(dbg_sel, SEL_RAW_BASE |
				       FIELD_PREP(SEL_FRONT_SRC, SEL_FRONT_SEP_R1) |
				       FIELD_PREP(SEL_CRP_R3_SRC, SEL_CRP_R3_MRG_R3)));
	if (dbg_sel2 >= 0)
		raw_write(raw, CAMCTL_SEL2, dbg_sel2);
	raw_write(raw, CAMCTL_FMT_SEL, DBG(dbg_fmt, fmt_sel));
	raw_write(raw, CAMCTL_FMT2_SEL, DBG(dbg_fmt2, FMT2_SEL_RAW | (yuvnode->streaming ?
				    FIELD_PREP(FMT2_SEL_YUVO_FMT, YUVO_FMT_420_2P) : 0)));
	/* [23:16] LAST_PASS1_DONE_CTL: 0x12 on CAM_A (0x24 on CAM_B) */
	raw_write(raw, CAMCTL_MISC, DBG(dbg_misc, 0x00120074));
	/* As the stock driver sets them for a single-CQ pipe. */
	raw_write(raw, CAMCTL_DB_EN0, 0xffffffff);
	raw_write(raw, CAMCTL_DB_EN1, 0xffffffff);
	raw_write(raw, CAMCTL_DB_EN2, 0xffffffff);
	raw_write(raw, CAMCTL_DCM_DIS0, 0xffffffff);
	raw_write(raw, CAMCTL_DCM_DIS1, 0xffffffff);
	raw_write(raw, CAMCTL_DONE_SEL2, 0x40000000);
	raw_write(raw, CAMCTL_RAW_DCM_DIS, 1);
	raw_write(raw, CAMCTL_FBC_GROUP, dma);

	spin_lock_irqsave(&raw->lock, flags);
	raw->sequence = 0;
	raw->irq_count = 0;
	hrtimer_setup(&raw->dbg_timer, mtk_raw_dbg_timer, CLOCK_MONOTONIC, HRTIMER_MODE_REL);
	if (!raw->dbg_sys)
		raw->dbg_sys = ioremap(DBG_SYS_BASE, DBG_SYS_SIZE);
	raw->frame_dma = dma;
	memset(&raw->params, 0, sizeof(raw->params));
	mtk_raw_params_next(raw, 0);
	if (rawnode->streaming)
		mtk_raw_node_queue_next(raw, rawnode);
	if (yuvnode->streaming)
		mtk_raw_node_queue_next(raw, yuvnode);
	if (statnode->streaming)
		mtk_raw_node_queue_next(raw, statnode);
	spin_unlock_irqrestore(&raw->lock, flags);

	mtk_raw_dbg_regs(raw);

	raw_write(raw, CAMCTL_INT_EN, RAW_INT_MASK);
	raw_write(raw, CAMCTL_DMA_EN, dma);
	raw_update(raw, TG_SEN_MODE, 0, TG_SEN_MODE_CMOS_EN);
	raw_update(raw, TG_VF_CON, 0, TG_VF_CON_VFDATA_EN);
	mtk_raw_dump(raw, "start");
	for (int i = 0; i < raw->num_clks; i++)
		dev_info(raw->dev, "clk %s %lu\n", raw->clks[i].id,
			 clk_get_rate(raw->clks[i].clk));

	return 0;
}

void mtk_raw_hw_stop(struct mtk_raw *raw)
{
	hrtimer_cancel(&raw->dbg_timer);
	if (raw->dbg_sys) {
		iounmap(raw->dbg_sys);
		raw->dbg_sys = NULL;
	}
	mtk_raw_dump(raw, "stop");
	raw_update(raw, TG_VF_CON, TG_VF_CON_VFDATA_EN, 0);
	raw_update(raw, TG_SEN_MODE, TG_SEN_MODE_CMOS_EN, 0);
	raw_write(raw, CAMCTL_INT_EN, 0);
	raw_write(raw, CAMCTL_DMA_EN, 0);
	mtk_raw_reset(raw);
}

static void mtk_raw_node_frame_done(struct mtk_raw *raw, struct mtk_raw_video *node,
				    u64 ts)
{
	struct mtk_raw_buffer *buf = node->active;

	if (!buf)
		return;
	node->active = NULL;
	buf->vb.sequence = raw->sequence;
	buf->vb.vb2_buf.timestamp = ts;
	vb2_buffer_done(&buf->vb.vb2_buf, VB2_BUF_STATE_DONE);
}

/* The DMA and module handshake debug ports, as the vendor kernel reads them. */
static u32 raw_dbg_port(struct mtk_raw *raw, u32 reg, u32 sel)
{
	raw_write(raw, RAW_INNER + reg, sel);
	return raw_read(raw, RAW_INNER + 0x00a4);
}

static void mtk_raw_dbg_dump(struct mtk_raw *raw)
{
	u32 req[7], rdy[7], d[12];
	const u32 idx = 3;	/* IMGO */
	u32 sel;
	int i;

	/* As the stock userspace's RdyReq_Dump selects them: [23:16] 0x7c, [11:8] group */
	for (i = 0; i < 7; i++) {
		req[i] = raw_dbg_port(raw, 0x00a0, 0x007c0101 + i * 0x100);
		rdy[i] = raw_dbg_port(raw, 0x00a0, 0x007c1101 + i * 0x100);
	}
	raw_write(raw, RAW_INNER + 0x00a0, 0x2);
	sel = 0x400 * idx + 0xb;
	for (i = 0; i < 4; i++)
		d[i] = raw_dbg_port(raw, 0x40b4, sel + i * 0x100);
	sel = 0x100 + idx + 0x300;
	d[4] = raw_dbg_port(raw, 0x40b4, sel + 0x80000);
	d[5] = raw_dbg_port(raw, 0x40b4, sel + 0x90000);
	d[6] = raw_dbg_port(raw, 0x40b4, sel);
	d[7] = raw_dbg_port(raw, 0x40b4, sel + 0x10000);
	sel = 0x200 + idx + 0x100;
	for (i = 0; i < 4; i++)
		d[8 + i] = raw_dbg_port(raw, 0x40b4, sel + i * 0x10000);
	raw_write(raw, RAW_INNER + 0x00a0, 0x00040000);

	for (i = 0; i < 7; i++)
		dev_info(raw->dev, "dbg module group %d req %08x rdy %08x\n", i, req[i], rdy[i]);
	dev_info(raw->dev, "dbg imgo checksum %08x lpix_tmp %08x lpix %08x data %08x smi %08x %08x %08x %08x fifo %08x %08x %08x %08x\n",
		 d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7], d[8], d[9], d[10], d[11]);
}

/*
 * dbg_peek "off=val,off,...": run mid-frame; "off=val" writes, a bare "off"
 * reads and prints. Offsets below 0x10000 are from the pipe's base, inner
 * copies included; 0x1a000000..0x1a07ffff are camsys physical addresses
 * (only blocks that are powered while the pipe streams may be named).
 */
static char *dbg_peek = "";
module_param(dbg_peek, charp, 0644);

static void __iomem *mtk_raw_dbg_addr(struct mtk_raw *raw, u32 off)
{
	if (off & 3)
		return NULL;
	if (off < 0x10000)
		return raw->regs + off;
	if (raw->dbg_sys && off >= DBG_SYS_BASE && off < DBG_SYS_BASE + DBG_SYS_SIZE)
		return raw->dbg_sys + off - DBG_SYS_BASE;
	return NULL;
}

static void mtk_raw_dbg_peek(struct mtk_raw *raw)
{
	char line[512], *p = dbg_peek, *e;
	void __iomem *a;
	int n = 0;
	u32 off, val;

	while (*p && n < (int)sizeof(line) - 24) {
		off = simple_strtoul(p, &e, 0);
		a = mtk_raw_dbg_addr(raw, off);
		if (e == p || !a)
			break;
		if (*e == '=') {
			p = e + 1;
			val = simple_strtoul(p, &e, 0);
			if (e == p)
				break;
			writel(val, a);
		} else {
			n += scnprintf(line + n, sizeof(line) - n, " %x:%08x", off, readl(a));
		}
		p = *e == ',' ? e + 1 : e;
		if (e == p && *p)
			break;
	}
	if (n)
		dev_info(raw->dev, "peek%s\n", line);
}

static enum hrtimer_restart mtk_raw_dbg_timer(struct hrtimer *t)
{
	struct mtk_raw *raw = container_of(t, struct mtk_raw, dbg_timer);
	void __iomem *in = raw->regs + RAW_INNER;

	dev_info(raw->dev,
		 "mid %u: tg %08x int %08x int5 %08x in: dma %08x fmt %08x/%08x imgo x%x y%x s%x con %08x fbc %08x/%08x err %08x rst %08x\n",
		 raw->dbg_samples, raw_read(raw, TG_INTER_ST), raw_read(raw, CAMCTL_INT_STATUSX),
		 raw_read(raw, CAMCTL_INT5_STATUSX), readl(in + CAMCTL_DMA_EN),
		 readl(in + CAMCTL_FMT_SEL), readl(in + CAMCTL_FMT2_SEL),
		 readl(in + DMA_IMGO + DMA_XSIZE), readl(in + DMA_IMGO + DMA_YSIZE),
		 readl(in + DMA_IMGO + DMA_STRIDE), readl(in + DMA_IMGO + DMA_CON),
		 readl(in + FBC_IMGO + FBC_CTL1), readl(in + FBC_IMGO + FBC_CTL2),
		 raw_read(raw, DMA_ERR_IMGO), raw_read(raw, DMA_SOFT_RSTSTAT));
	mtk_raw_dbg_dump(raw);
	mtk_raw_dbg_peek(raw);
	if (++raw->dbg_samples >= 3)
		return HRTIMER_NORESTART;
	hrtimer_forward_now(t, ms_to_ktime(9));
	return HRTIMER_RESTART;
}

irqreturn_t mtk_raw_irq(int irq, void *data)
{
	struct mtk_raw *raw = data;
	unsigned int i;
	u32 status;
	u64 ts;

	status = raw_read(raw, CAMCTL_INT_STATUS);
	if (!status)
		return IRQ_NONE;

	ts = ktime_get_ns();
	if (raw->irq_count++ < 16)
		dev_info(raw->dev, "irq %u seq %u status 0x%08x fbc %08x\n", raw->irq_count,
			 raw->sequence, status, raw_read(raw, FBC_IMGO + 4));
	if (raw->irq_count == 3 && (status & INT_SOF)) {
		raw->dbg_samples = 0;
		hrtimer_start(&raw->dbg_timer, ms_to_ktime(4), HRTIMER_MODE_REL);
	}
	spin_lock(&raw->lock);

	if (status & INT_SW_PASS1_DON) {
		for (i = 0; i <= MTK_RAW_NODE_STATS; i++)
			mtk_raw_node_frame_done(raw, &raw->nodes[i], ts);
		raw->sequence++;
	}

	if (status & INT_SOF) {
		struct v4l2_event ev = {
			.type = V4L2_EVENT_FRAME_SYNC,
			.u.frame_sync.frame_sequence = raw->sequence,
		};

		v4l2_event_queue(raw->sd.devnode, &ev);
		/* Written now, the registers latch at the next frame's start. */
		mtk_raw_params_next(raw, raw->sequence + 1);
		for (i = 0; i <= MTK_RAW_NODE_STATS; i++) {
			struct mtk_raw_video *node = &raw->nodes[i];

			if (!node->streaming)
				continue;
			if (!node->active) {
				node->active = node->next;
				node->next = NULL;
			}
			mtk_raw_node_queue_next(raw, node);
		}
	}

	spin_unlock(&raw->lock);

	if (status & (INT_TG_ERR | INT_TG_GBERR | INT_DMA_ERR))
		dev_err_ratelimited(raw->dev,
				    "int 0x%08x tg 0x%08x imgo err 0x%08x yuvo err 0x%08x in: en %08x/%08x sel %08x fmt %08x sep %08x/%08x/%08x crp3 %08x/%08x\n",
				    status, raw_read(raw, TG_INTER_ST),
				    raw_read(raw, DMA_ERR_IMGO), raw_read(raw, DMA_ERR_YUVO),
				    raw_read(raw, RAW_INNER + CAMCTL_EN), raw_read(raw, RAW_INNER + CAMCTL_EN3),
				    raw_read(raw, RAW_INNER + CAMCTL_SEL), raw_read(raw, RAW_INNER + CAMCTL_FMT_SEL),
				    raw_read(raw, RAW_INNER + SEP_CTL), raw_read(raw, RAW_INNER + SEP_CROP),
				    raw_read(raw, RAW_INNER + SEP_VSIZE), raw_read(raw, RAW_INNER + CRP_R3_X_POS),
				    raw_read(raw, RAW_INNER + CRP_R3_Y_POS));

	return IRQ_HANDLED;
}
