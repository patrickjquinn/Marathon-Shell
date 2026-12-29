// SPDX-License-Identifier: GPL-2.0-only
/*
 * MediaTek ISP 6s P1 raw pipe: hardware programming and interrupts.
 */

#include <linux/bitfield.h>
#include <linux/interrupt.h>
#include <linux/iopoll.h>
#include <linux/media-bus-format.h>
#include <linux/pm_runtime.h>
#include <media/v4l2-event.h>

#include "mtk_isp6s_params.h"
#include "mtk_isp6s_raw.h"
#include "mtk_isp6s_raw_regs.h"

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
	/* CCM: the identity (see mtk_raw_ccm_coef()) */
	{ CCM_CNV_1, 0 }, { CCM_CNV_1 + 0x4, 0 }, { CCM_CNV_1 + 0x8, 0 },
	{ CCM_CNV_1 + 0xc, 0 }, { CCM_CNV_1 + 0x10, 0 }, { CCM_CNV_1 + 0x14, 0 },
	{ CCM_CTRL, 0x40 }, { CCM_CFC_CTRL1, 0x0fdf0020 }, { CCM_CFC_CTRL2, 0x1ce729ce },
	{ GGM_CTRL, 0x000f07fe },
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

static int mtk_raw_reset(struct mtk_raw *raw)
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

static const s16 mtk_raw_ccm_identity[3][3] = {
	{ 512, 0, 0 }, { 0, 512, 0 }, { 0, 0, 512 },
};

/*
 * CCM_R1 adds the matrix to the identity, in Q6: a coefficient of 0 passes
 * its input through, 64 adds it once more. Measured on the JP2601 with the
 * IMX214's solid test pattern.
 */
static u32 mtk_raw_ccm_coef(const s16 (*ccm)[3], unsigned int i, unsigned int j)
{
	s32 c = ccm[i][j] - (i == j ? 512 : 0);

	return DIV_ROUND_CLOSEST(c, 8) & CCM_COEF_MASK;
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
	const s16 (*ccm)[3];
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

	ccm = p->enabled & BIT(MTK_ISP6S_PARAMS_CCM) ? p->ccm : mtk_raw_ccm_identity;
	for (i = 0; i < 3; i++) {
		raw_write(raw, CCM_CNV_1 + 8 * i, mtk_raw_ccm_coef(ccm, i, 1) << 16 |
			  mtk_raw_ccm_coef(ccm, i, 0));
		raw_write(raw, CCM_CNV_1 + 8 * i + 4, mtk_raw_ccm_coef(ccm, i, 2));
	}
}

/* A table to fill, or NULL while all are queued or in use. */
struct mtk_raw_lsc_table *mtk_raw_lsc_get(struct mtk_raw *raw)
{
	struct mtk_raw_lsc_table *table = NULL;
	unsigned long flags;
	unsigned int i;

	spin_lock_irqsave(&raw->lock, flags);
	for (i = 0; i < MTK_RAW_LSC_TABLES && !table; i++) {
		/* The frame before the one it was replaced for may read it to its end. */
		if (raw->lsc[i].state == MTK_RAW_LSC_FREE ||
		    (raw->lsc[i].state == MTK_RAW_LSC_RETIRED &&
		     (s32)(raw->sequence - raw->lsc[i].retired) > 0))
			table = &raw->lsc[i];
	}
	if (table)
		table->state = MTK_RAW_LSC_QUEUED;
	spin_unlock_irqrestore(&raw->lock, flags);

	return table;
}

/* Give back a table that never reached the pipe. */
void mtk_raw_lsc_put(struct mtk_raw *raw, struct mtk_raw_lsc_table *table)
{
	unsigned long flags;

	if (!table)
		return;
	spin_lock_irqsave(&raw->lock, flags);
	table->state = MTK_RAW_LSC_FREE;
	spin_unlock_irqrestore(&raw->lock, flags);
}

/* A gain of 1.0 everywhere */
void mtk_raw_lsc_identity(struct mtk_raw_lsc_table *table)
{
	u16 *coeff = table->vaddr;
	unsigned int i;

	for (i = 0; i < 16 * 16 * 4 * 12; i++)
		coeff[i] = i % 12 == 11 ? 0x1000 : 0;
}

/* Called with raw->lock held; the address latches at the frame's start. */
static void mtk_raw_lsc_use(struct mtk_raw *raw, struct mtk_raw_lsc_table *table, u32 frame)
{
	if (raw->lsc_cur) {
		raw->lsc_cur->state = MTK_RAW_LSC_RETIRED;
		raw->lsc_cur->retired = frame;
	}
	table->state = MTK_RAW_LSC_IN_USE;
	raw->lsc_cur = table;
	raw_write(raw, DMA_LSCI + DMA_BASE_ADDR, table->daddr);
}

/*
 * The table's DMA has no frame counter: it reads as long as it is enabled,
 * and must be exactly while LSC is. So both stay on for the whole stream,
 * with a table of ones until the params bring one.
 */
static int mtk_raw_lsc_start(struct mtk_raw *raw, u32 w, u32 h)
{
	const u32 n = MTK_ISP6S_LSC_BLOCKS, bw = w / 2 / n, bh = h / 2 / n;
	struct mtk_raw_lsc_table *table = mtk_raw_lsc_get(raw);
	unsigned long flags;

	if (!table)
		return -EBUSY;
	mtk_raw_lsc_identity(table);

	raw_write(raw, LSC_CTL1, LSC_CTL1_BASE);
	raw_write(raw, LSC_CTL2, FIELD_PREP(LSC_NUM, n - 1) | bw);
	raw_write(raw, LSC_CTL3, FIELD_PREP(LSC_NUM, n - 1) | bh);
	raw_write(raw, LSC_LBLOCK, (w / 2 - (n - 1) * bw) << 16 | (h / 2 - (n - 1) * bh));
	raw_write(raw, LSC_RATIO_0, LSC_RATIO_FULL);
	raw_write(raw, LSC_RATIO_1, LSC_RATIO_FULL);
	raw_write(raw, LSC_GAIN_TH, 0);

	raw_write(raw, DMA_LSCI + DMA_OFST_ADDR, 0);
	raw_write(raw, DMA_LSCI + DMA_DRS, 0x8019000c);
	raw_write(raw, DMA_LSCI + DMA_XSIZE, LSC_ROW_BYTES - 1);
	raw_write(raw, DMA_LSCI + DMA_YSIZE, n - 1);
	raw_write(raw, DMA_LSCI + DMA_STRIDE, LSC_ROW_BYTES);
	raw_write(raw, DMA_LSCI + DMA_CON, 0x80000080);
	raw_write(raw, DMA_LSCI + DMA_CON2, 0x00c00006);
	raw_write(raw, DMA_LSCI + DMA_CON3, 0);

	spin_lock_irqsave(&raw->lock, flags);
	mtk_raw_lsc_use(raw, table, 0);
	spin_unlock_irqrestore(&raw->lock, flags);

	return 0;
}

/* Called once the pipe is reset: nothing reads a table any more. */
static void mtk_raw_lsc_stop(struct mtk_raw *raw)
{
	unsigned long flags;
	unsigned int i;

	spin_lock_irqsave(&raw->lock, flags);
	raw->lsc_cur = NULL;
	for (i = 0; i < MTK_RAW_LSC_TABLES; i++)
		if (raw->lsc[i].state != MTK_RAW_LSC_QUEUED)
			raw->lsc[i].state = MTK_RAW_LSC_FREE;
	spin_unlock_irqrestore(&raw->lock, flags);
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
	if (buf->params.enabled & BIT(MTK_ISP6S_PARAMS_CCM))
		memcpy(raw->params.ccm, buf->params.ccm, sizeof(raw->params.ccm));
	raw->params.enabled = (raw->params.enabled & ~buf->params_set) | buf->params.enabled;
	mtk_raw_params_write(raw);
	if (buf->lsc) {
		if (raw->lsc_cur)
			mtk_raw_lsc_use(raw, buf->lsc, frame);
		else
			buf->lsc->state = MTK_RAW_LSC_FREE;
		buf->lsc = NULL;
	}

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

	raw_write(raw, TG_SEN_MODE, TG_SEN_MODE_TIME_STP_EN | TG_SEN_MODE_DBL_DATA_BUS);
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
	mtk_raw_lsc_stop(raw);
	if (yuvnode->streaming) {
		ret = mtk_raw_lsc_start(raw, w, h);
		if (ret)
			return ret;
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

	raw_write(raw, CAMCTL_EN, CAMCTL_EN_TG | CAMCTL_EN_SEP | CAMCTL_EN_CRP_R3 |
		  CAMCTL_EN_TOP | (yuvnode->streaming ? CAMCTL_EN_DYUV | CAMCTL_EN_LSC : 0) |
		  (statnode->streaming ? CAMCTL_EN_AA : 0));
	raw_write(raw, CAMCTL_EN2, BIT(11) | BIT(13) |
		  (yuvnode->streaming ? CAMCTL_EN2_DM : 0) |
		  (statnode->streaming ? CAMCTL_EN2_QBN_R1 | CAMCTL_EN2_CRP_R6 : 0));
	raw_write(raw, CAMCTL_EN3, CAMCTL_EN3_MRG_R3 | (yuvnode->streaming ?
		  CAMCTL_EN3_CRSP | CAMCTL_EN3_DYUV | CAMCTL_EN3_TOP |
		  CAMCTL_EN3_CCM | CAMCTL_EN3_GGM | CAMCTL_EN3_G2C |
		  CAMCTL_EN3_C42 | CAMCTL_EN3_CRP_R4 | CAMCTL_EN3_MRG_R13 : 0));
	raw_write(raw, CAMCTL_SEL, SEL_RAW_BASE |
		  FIELD_PREP(SEL_FRONT_SRC, SEL_FRONT_SEP_R1) |
		  FIELD_PREP(SEL_CRP_R3_SRC, SEL_CRP_R3_MRG_R3));
	raw_write(raw, CAMCTL_FMT_SEL, fmt_sel);
	raw_write(raw, CAMCTL_FMT2_SEL, FMT2_SEL_RAW | (yuvnode->streaming ?
		  FIELD_PREP(FMT2_SEL_YUVO_FMT, YUVO_FMT_420_2P) : 0));
	/* [23:16] LAST_PASS1_DONE_CTL: 0x12 on CAM_A (0x24 on CAM_B) */
	raw_write(raw, CAMCTL_MISC, 0x00120074);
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

	raw_write(raw, CAMCTL_INT_EN, RAW_INT_MASK);
	raw_write(raw, CAMCTL_DMA_EN, dma);
	raw_write(raw, CAMCTL_DMA2_EN, yuvnode->streaming ? RAW_DMA2_LSCI : 0);
	raw_update(raw, TG_SEN_MODE, 0, TG_SEN_MODE_CMOS_EN);
	raw_update(raw, TG_VF_CON, 0, TG_VF_CON_VFDATA_EN);

	return 0;
}

void mtk_raw_hw_stop(struct mtk_raw *raw)
{
	raw_update(raw, TG_VF_CON, TG_VF_CON_VFDATA_EN, 0);
	raw_update(raw, TG_SEN_MODE, TG_SEN_MODE_CMOS_EN, 0);
	raw_write(raw, CAMCTL_INT_EN, 0);
	raw_write(raw, CAMCTL_DMA_EN, 0);
	raw_write(raw, CAMCTL_DMA2_EN, 0);
	mtk_raw_reset(raw);
	mtk_raw_lsc_stop(raw);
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
				    "int 0x%08x tg 0x%08x dma err imgo 0x%08x yuvo 0x%08x aao 0x%08x lsci 0x%08x\n",
				    status, raw_read(raw, TG_INTER_ST), raw_read(raw, DMA_ERR_IMGO),
				    raw_read(raw, DMA_ERR_YUVO), raw_read(raw, DMA_ERR_AAO),
				    raw_read(raw, DMA_ERR_LSCI));

	return IRQ_HANDLED;
}
