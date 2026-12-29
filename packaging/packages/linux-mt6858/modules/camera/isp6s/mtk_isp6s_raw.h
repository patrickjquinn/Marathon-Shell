/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * MediaTek ISP 6s P1 raw pipe driver.
 */
#ifndef __MTK_ISP6S_RAW_H__
#define __MTK_ISP6S_RAW_H__

#include <linux/clk.h>
#include <linux/pm_qos.h>
#include <linux/spinlock.h>
#include <media/media-entity.h>
#include <media/v4l2-device.h>
#include <media/v4l2-subdev.h>
#include <media/videobuf2-v4l2.h>

enum mtk_raw_pad {
	MTK_RAW_PAD_SINK,
	MTK_RAW_PAD_RAW,
	MTK_RAW_PAD_YUV,
	MTK_RAW_PAD_STATS,
	MTK_RAW_PAD_PARAMS,
	MTK_RAW_NUM_PADS,
};

enum mtk_raw_node {
	MTK_RAW_NODE_RAW,
	MTK_RAW_NODE_YUV,
	MTK_RAW_NODE_STATS,
	MTK_RAW_NODE_PARAMS,
	MTK_RAW_NUM_NODES,
};

struct mtk_raw;

struct mtk_raw_fmt {
	u32 fourcc;
	u32 code;
	u8 bpp;
	u8 imgo_fmt;
	bool yuv;
	bool nv21;
};

#define MTK_RAW_WB_GAIN_MAX	4095	/* Q9, just under 8.0 */
#define MTK_RAW_BLC_MAX		1023	/* 12-bit; a quarter of the range */
#define MTK_RAW_CCM_MIN		-4096	/* 13-bit signed Q9 */
#define MTK_RAW_CCM_MAX		4095

/* Lens shading tables: some queued, one in use, some just out of use. */
#define MTK_RAW_LSC_TABLES	8

enum mtk_raw_lsc_state {
	MTK_RAW_LSC_FREE,
	MTK_RAW_LSC_QUEUED,	/* held by a params buffer */
	MTK_RAW_LSC_IN_USE,	/* programmed */
	MTK_RAW_LSC_RETIRED,	/* replaced; a frame may still read it */
};

struct mtk_raw_lsc_table {
	void *vaddr;
	dma_addr_t daddr;
	enum mtk_raw_lsc_state state;	/* protected by raw->lock */
	u32 retired;			/* sequence it was replaced for */
};

/* Pipe parameters set through the params node */
struct mtk_raw_params {
	u32 enabled;		/* BIT(MTK_ISP6S_PARAMS_*) */
	u16 blc[4];		/* R, Gr, Gb, B black level, 12-bit */
	u16 wb[4];		/* R, Gr, Gb, B gain, Q9 */
	s16 ccm[3][3];		/* rows R, G, B out, signed Q9 */
};

struct mtk_raw_buffer {
	struct vb2_v4l2_buffer vb;
	struct list_head list;
	dma_addr_t daddr;
	struct mtk_raw_params params;	/* params node: the parsed buffer */
	u32 params_set;		/* params node: blocks the buffer carries */
	struct mtk_raw_lsc_table *lsc;	/* params node: the buffer's table */
};

struct mtk_raw_node_desc {
	const char *name;
	enum mtk_raw_pad pad;
	u32 buf_type;
	u32 caps;
	u32 dma;	/* CAMCTL_DMA_EN bits this node drives */
};

struct mtk_raw_video {
	struct mtk_raw *raw;
	const struct mtk_raw_node_desc *desc;
	struct video_device vdev;
	struct media_pad pad;
	struct vb2_queue queue;
	struct mutex lock;		/* serialises the queue and the format */

	union {
		struct v4l2_pix_format_mplane pix;
		struct v4l2_meta_format meta;
	};
	const struct mtk_raw_fmt *fmt;

	/* protected by raw->lock */
	struct list_head queued;
	struct mtk_raw_buffer *next;	/* programmed, latched at the next SOF */
	struct mtk_raw_buffer *active;	/* being written */
	bool streaming;
};

struct mtk_raw {
	struct device *dev;
	void __iomem *regs;
	int irq;
	struct clk_bulk_data *clks;
	int num_clks;
	struct mtk_vcp *vcp;		/* votes for the pipe's clock, if set */

	struct v4l2_subdev sd;
	struct media_pad pads[MTK_RAW_NUM_PADS];
	struct media_pipeline pipe;
	struct v4l2_subdev *seninf;
	struct mtk_raw_video nodes[MTK_RAW_NUM_NODES];

	struct mutex stream_lock;	/* hardware start and stop */
	bool running;
	struct pm_qos_request cpu_qos;	/* keeps the CPUs out of mcusys-off while streaming */

	spinlock_t lock;		/* buffers and frame state */
	u32 sequence;
	u32 frame_dma;			/* DMA ports of the running configuration */
	struct mtk_raw_params params;	/* the pipe's current parameters */
	struct mtk_raw_lsc_table lsc[MTK_RAW_LSC_TABLES];
	struct mtk_raw_lsc_table *lsc_cur;	/* NULL while LSC is off */
};

static inline u32 raw_read(struct mtk_raw *raw, u32 reg)
{
	return readl(raw->regs + reg);
}

static inline void raw_write(struct mtk_raw *raw, u32 reg, u32 val)
{
	writel(val, raw->regs + reg);
}

static inline void raw_update(struct mtk_raw *raw, u32 reg, u32 mask, u32 val)
{
	raw_write(raw, reg, (raw_read(raw, reg) & ~mask) | val);
}

int mtk_raw_hw_start(struct mtk_raw *raw);
void mtk_raw_hw_stop(struct mtk_raw *raw);
irqreturn_t mtk_raw_irq(int irq, void *data);
struct mtk_raw_lsc_table *mtk_raw_lsc_get(struct mtk_raw *raw);
void mtk_raw_lsc_put(struct mtk_raw *raw, struct mtk_raw_lsc_table *table);
void mtk_raw_lsc_identity(struct mtk_raw_lsc_table *table);

int mtk_raw_video_register(struct mtk_raw *raw);
void mtk_raw_video_unregister(struct mtk_raw *raw);
int mtk_raw_stream(struct mtk_raw *raw, struct mtk_raw_video *node, bool on);
const struct mtk_raw_fmt *mtk_raw_find_fmt(u32 fourcc, bool yuv);

#endif /* __MTK_ISP6S_RAW_H__ */
