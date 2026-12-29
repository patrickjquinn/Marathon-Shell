// SPDX-License-Identifier: GPL-2.0-only
/*
 * MediaTek ISP 6s P1 raw pipe: video nodes.
 */

#include <linux/pm_runtime.h>
#include <linux/slab.h>
#include <media/v4l2-ioctl.h>
#include <media/v4l2-isp.h>
#include <media/v4l2-mc.h>
#include <media/videobuf2-dma-contig.h>

#include "mtk_isp6s_params.h"
#include "mtk_isp6s_raw.h"
#include "mtk_isp6s_raw_regs.h"

#define MTK_RAW_STATS_SIZE		(512 * 1024)

static const struct mtk_raw_fmt mtk_raw_fmts[] = {
	{ V4L2_PIX_FMT_SBGGR16, MEDIA_BUS_FMT_SBGGR10_1X10, 16, IMGO_FMT_UNPAK10 },
	{ V4L2_PIX_FMT_SGBRG16, MEDIA_BUS_FMT_SGBRG10_1X10, 16, IMGO_FMT_UNPAK10 },
	{ V4L2_PIX_FMT_SGRBG16, MEDIA_BUS_FMT_SGRBG10_1X10, 16, IMGO_FMT_UNPAK10 },
	{ V4L2_PIX_FMT_SRGGB16, MEDIA_BUS_FMT_SRGGB10_1X10, 16, IMGO_FMT_UNPAK10 },
	{ V4L2_PIX_FMT_SBGGR16, MEDIA_BUS_FMT_SBGGR12_1X12, 16, IMGO_FMT_UNPAK12 },
	{ V4L2_PIX_FMT_SGBRG16, MEDIA_BUS_FMT_SGBRG12_1X12, 16, IMGO_FMT_UNPAK12 },
	{ V4L2_PIX_FMT_SGRBG16, MEDIA_BUS_FMT_SGRBG12_1X12, 16, IMGO_FMT_UNPAK12 },
	{ V4L2_PIX_FMT_SRGGB16, MEDIA_BUS_FMT_SRGGB12_1X12, 16, IMGO_FMT_UNPAK12 },
	{ V4L2_PIX_FMT_NV12, MEDIA_BUS_FMT_YUYV8_1_5X8, 8, 0, true, false },
	{ V4L2_PIX_FMT_NV21, MEDIA_BUS_FMT_YUYV8_1_5X8, 8, 0, true, true },
};

static const struct mtk_raw_node_desc mtk_raw_nodes[MTK_RAW_NUM_NODES] = {
	[MTK_RAW_NODE_RAW] = {
		.name = "raw",
		.pad = MTK_RAW_PAD_RAW,
		.buf_type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
		.caps = V4L2_CAP_VIDEO_CAPTURE_MPLANE | V4L2_CAP_IO_MC,
		.dma = RAW_DMA_IMGO,
	},
	[MTK_RAW_NODE_YUV] = {
		.name = "yuv",
		.pad = MTK_RAW_PAD_YUV,
		.buf_type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
		.caps = V4L2_CAP_VIDEO_CAPTURE_MPLANE | V4L2_CAP_IO_MC,
		.dma = RAW_DMA_YUVO | RAW_DMA_YUVBO,
	},
	[MTK_RAW_NODE_STATS] = {
		.name = "stats",
		.pad = MTK_RAW_PAD_STATS,
		.buf_type = V4L2_BUF_TYPE_META_CAPTURE,
		.caps = V4L2_CAP_META_CAPTURE | V4L2_CAP_IO_MC,
		.dma = RAW_DMA_AAO,
	},
	[MTK_RAW_NODE_PARAMS] = {
		.name = "params",
		.pad = MTK_RAW_PAD_PARAMS,
		.buf_type = V4L2_BUF_TYPE_META_OUTPUT,
		.caps = V4L2_CAP_META_OUTPUT | V4L2_CAP_IO_MC,
	},
};

const struct mtk_raw_fmt *mtk_raw_find_fmt(u32 fourcc, bool yuv)
{
	unsigned int i;

	for (i = 0; i < ARRAY_SIZE(mtk_raw_fmts); i++)
		if (mtk_raw_fmts[i].fourcc == fourcc && mtk_raw_fmts[i].yuv == yuv)
			return &mtk_raw_fmts[i];

	return NULL;
}

static bool mtk_raw_node_is_yuv(struct mtk_raw_video *node)
{
	return node->desc->pad == MTK_RAW_PAD_YUV;
}

static void mtk_raw_fill_pix(struct mtk_raw_video *node, struct v4l2_pix_format_mplane *pix)
{
	const struct mtk_raw_fmt *fmt = mtk_raw_find_fmt(pix->pixelformat,
							  mtk_raw_node_is_yuv(node));
	u32 bpl;

	if (!fmt)
		fmt = mtk_raw_node_is_yuv(node) ? &mtk_raw_fmts[ARRAY_SIZE(mtk_raw_fmts) - 2]
						: &mtk_raw_fmts[3];
	pix->pixelformat = fmt->fourcc;
	pix->width = clamp_t(u32, pix->width, 32, 4224) & ~1;
	pix->height = clamp_t(u32, pix->height, 32, 8192) & ~1;
	pix->field = V4L2_FIELD_NONE;
	pix->num_planes = 1;
	bpl = ALIGN(pix->width * fmt->bpp / 8, 16);
	pix->plane_fmt[0].bytesperline = max(bpl, pix->plane_fmt[0].bytesperline);
	pix->plane_fmt[0].bytesperline = ALIGN(pix->plane_fmt[0].bytesperline, 16);
	pix->plane_fmt[0].sizeimage = pix->plane_fmt[0].bytesperline * pix->height;
	if (fmt->yuv) {
		pix->plane_fmt[0].sizeimage += pix->plane_fmt[0].sizeimage / 2;
		pix->colorspace = V4L2_COLORSPACE_SRGB;
	} else {
		pix->colorspace = V4L2_COLORSPACE_RAW;
	}
}

static int mtk_raw_querycap(struct file *file, void *fh, struct v4l2_capability *cap)
{
	strscpy(cap->driver, "mtk-isp6s-raw", sizeof(cap->driver));
	strscpy(cap->card, "MediaTek ISP 6s raw pipe", sizeof(cap->card));

	return 0;
}

static int mtk_raw_enum_fmt(struct file *file, void *fh, struct v4l2_fmtdesc *f)
{
	struct mtk_raw_video *node = video_drvdata(file);
	unsigned int i, n = 0;

	if (node->desc->buf_type != V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE) {
		if (f->index)
			return -EINVAL;
		f->pixelformat = node->meta.dataformat;
		return 0;
	}

	for (i = 0; i < ARRAY_SIZE(mtk_raw_fmts); i++) {
		const struct mtk_raw_fmt *fmt = &mtk_raw_fmts[i];

		if (fmt->yuv != mtk_raw_node_is_yuv(node))
			continue;
		if (f->mbus_code && fmt->code != f->mbus_code)
			continue;
		if (n++ == f->index) {
			f->pixelformat = fmt->fourcc;
			return 0;
		}
	}

	return -EINVAL;
}

static int mtk_raw_g_fmt(struct file *file, void *fh, struct v4l2_format *f)
{
	struct mtk_raw_video *node = video_drvdata(file);

	if (node->desc->buf_type == V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE)
		f->fmt.pix_mp = node->pix;
	else
		f->fmt.meta = node->meta;

	return 0;
}

static int mtk_raw_try_fmt(struct file *file, void *fh, struct v4l2_format *f)
{
	struct mtk_raw_video *node = video_drvdata(file);

	if (node->desc->buf_type != V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE) {
		f->fmt.meta = node->meta;
		return 0;
	}
	mtk_raw_fill_pix(node, &f->fmt.pix_mp);

	return 0;
}

static int mtk_raw_s_fmt(struct file *file, void *fh, struct v4l2_format *f)
{
	struct mtk_raw_video *node = video_drvdata(file);

	if (vb2_is_busy(&node->queue))
		return -EBUSY;

	mtk_raw_try_fmt(file, fh, f);
	if (node->desc->buf_type == V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE) {
		node->pix = f->fmt.pix_mp;
		node->fmt = mtk_raw_find_fmt(node->pix.pixelformat, mtk_raw_node_is_yuv(node));
	}

	return 0;
}

static const struct v4l2_ioctl_ops mtk_raw_ioctl_ops = {
	.vidioc_querycap = mtk_raw_querycap,
	.vidioc_enum_fmt_vid_cap = mtk_raw_enum_fmt,
	.vidioc_g_fmt_vid_cap_mplane = mtk_raw_g_fmt,
	.vidioc_s_fmt_vid_cap_mplane = mtk_raw_s_fmt,
	.vidioc_try_fmt_vid_cap_mplane = mtk_raw_try_fmt,
	.vidioc_enum_fmt_meta_cap = mtk_raw_enum_fmt,
	.vidioc_g_fmt_meta_cap = mtk_raw_g_fmt,
	.vidioc_s_fmt_meta_cap = mtk_raw_s_fmt,
	.vidioc_try_fmt_meta_cap = mtk_raw_try_fmt,
	.vidioc_enum_fmt_meta_out = mtk_raw_enum_fmt,
	.vidioc_g_fmt_meta_out = mtk_raw_g_fmt,
	.vidioc_s_fmt_meta_out = mtk_raw_s_fmt,
	.vidioc_try_fmt_meta_out = mtk_raw_try_fmt,
	.vidioc_reqbufs = vb2_ioctl_reqbufs,
	.vidioc_querybuf = vb2_ioctl_querybuf,
	.vidioc_create_bufs = vb2_ioctl_create_bufs,
	.vidioc_prepare_buf = vb2_ioctl_prepare_buf,
	.vidioc_qbuf = vb2_ioctl_qbuf,
	.vidioc_dqbuf = vb2_ioctl_dqbuf,
	.vidioc_expbuf = vb2_ioctl_expbuf,
	.vidioc_streamon = vb2_ioctl_streamon,
	.vidioc_streamoff = vb2_ioctl_streamoff,
};

static const struct v4l2_file_operations mtk_raw_fops = {
	.owner = THIS_MODULE,
	.open = v4l2_fh_open,
	.release = vb2_fop_release,
	.unlocked_ioctl = video_ioctl2,
	.mmap = vb2_fop_mmap,
	.poll = vb2_fop_poll,
};

static int mtk_raw_queue_setup(struct vb2_queue *q, unsigned int *nbufs,
			       unsigned int *nplanes, unsigned int sizes[],
			       struct device *alloc_devs[])
{
	struct mtk_raw_video *node = vb2_get_drv_priv(q);
	u32 size = node->desc->buf_type == V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE ?
		   node->pix.plane_fmt[0].sizeimage : node->meta.buffersize;

	if (*nplanes)
		return (*nplanes == 1 && sizes[0] >= size) ? 0 : -EINVAL;

	*nplanes = 1;
	sizes[0] = size;

	return 0;
}

static int mtk_raw_params_wb_validate(struct device *dev,
				      const struct v4l2_isp_block_header *block)
{
	const struct mtk_isp6s_params_wb *wb = (const void *)block;
	unsigned int i;

	for (i = 0; i < ARRAY_SIZE(wb->gain); i++)
		if (wb->gain[i] > MTK_RAW_WB_GAIN_MAX)
			return -EINVAL;

	return 0;
}

static int mtk_raw_params_blc_validate(struct device *dev,
				       const struct v4l2_isp_block_header *block)
{
	const struct mtk_isp6s_params_blc *blc = (const void *)block;
	unsigned int i;

	for (i = 0; i < ARRAY_SIZE(blc->level); i++)
		if (blc->level[i] > MTK_RAW_BLC_MAX)
			return -EINVAL;

	return 0;
}

static int mtk_raw_params_ccm_validate(struct device *dev,
				       const struct v4l2_isp_block_header *block)
{
	const struct mtk_isp6s_params_ccm *ccm = (const void *)block;
	unsigned int i, j;

	for (i = 0; i < 3; i++)
		for (j = 0; j < 3; j++)
			if (ccm->coeff[i][j] < MTK_RAW_CCM_MIN || ccm->coeff[i][j] > MTK_RAW_CCM_MAX)
				return -EINVAL;

	return 0;
}

static const struct v4l2_isp_params_block_type_info mtk_raw_params_blocks[] = {
	[MTK_ISP6S_PARAMS_BLC] = {
		sizeof(struct mtk_isp6s_params_blc), mtk_raw_params_blc_validate,
	},
	[MTK_ISP6S_PARAMS_WB] = {
		sizeof(struct mtk_isp6s_params_wb), mtk_raw_params_wb_validate,
	},
	[MTK_ISP6S_PARAMS_CCM] = {
		sizeof(struct mtk_isp6s_params_ccm), mtk_raw_params_ccm_validate,
	},
	[MTK_ISP6S_PARAMS_LSC] = {
		sizeof(struct mtk_isp6s_params_lsc), NULL,
	},
};

/* Validate a params buffer and parse a kernel copy of it into buf->params. */
static int mtk_raw_params_prepare(struct mtk_raw *raw, struct mtk_raw_buffer *buf)
{
	struct vb2_buffer *vb = &buf->vb.vb2_buf;
	struct v4l2_isp_params_buffer *cfg;
	void *vaddr = vb2_plane_vaddr(vb, 0);
	size_t off = 0;
	int ret;

	ret = v4l2_isp_params_validate_buffer_size(raw->dev, vb,
						   v4l2_isp_buffer_size(MTK_ISP6S_PARAMS_MAX_SIZE));
	if (ret)
		return ret;
	if (!vaddr)
		return -EINVAL;

	cfg = kmemdup(vaddr, vb2_get_plane_payload(vb, 0), GFP_KERNEL);
	if (!cfg)
		return -ENOMEM;
	ret = v4l2_isp_params_validate_buffer(raw->dev, vb, cfg, mtk_raw_params_blocks,
					      ARRAY_SIZE(mtk_raw_params_blocks));
	if (ret)
		goto out;

	mtk_raw_lsc_put(raw, buf->lsc);
	buf->lsc = NULL;
	buf->params_set = 0;
	buf->params.enabled = 0;
	while (off < cfg->data_size) {
		const struct v4l2_isp_block_header *h = (const void *)&cfg->data[off];
		u32 bit = BIT(h->type);

		off += h->size;
		if (h->type == MTK_ISP6S_PARAMS_LSC) {
			struct mtk_raw_lsc_table *table = buf->lsc ?: mtk_raw_lsc_get(raw);

			/* Eight tables in flight already: keep the current one. */
			if (!table)
				continue;
			buf->lsc = table;
			if (h->flags & V4L2_ISP_PARAMS_FL_BLOCK_DISABLE)
				mtk_raw_lsc_identity(table);
			else
				memcpy(table->vaddr, ((const struct mtk_isp6s_params_lsc *)h)->coeff,
				       sizeof(((const struct mtk_isp6s_params_lsc *)h)->coeff));
			continue;
		}
		buf->params_set |= bit;
		if (h->flags & V4L2_ISP_PARAMS_FL_BLOCK_DISABLE)
			continue;
		buf->params.enabled |= bit;
		if (h->type == MTK_ISP6S_PARAMS_BLC)
			memcpy(buf->params.blc, ((const struct mtk_isp6s_params_blc *)h)->level,
			       sizeof(buf->params.blc));
		else if (h->type == MTK_ISP6S_PARAMS_WB)
			memcpy(buf->params.wb, ((const struct mtk_isp6s_params_wb *)h)->gain,
			       sizeof(buf->params.wb));
		else
			memcpy(buf->params.ccm, ((const struct mtk_isp6s_params_ccm *)h)->coeff,
			       sizeof(buf->params.ccm));
	}

out:
	kfree(cfg);
	return ret;
}

static int mtk_raw_buf_prepare(struct vb2_buffer *vb)
{
	struct mtk_raw_video *node = vb2_get_drv_priv(vb->vb2_queue);
	struct mtk_raw_buffer *buf = container_of(to_vb2_v4l2_buffer(vb),
						  struct mtk_raw_buffer, vb);
	u32 size = node->desc->buf_type == V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE ?
		   node->pix.plane_fmt[0].sizeimage : node->meta.buffersize;

	if (V4L2_TYPE_IS_OUTPUT(vb->type))
		return mtk_raw_params_prepare(node->raw, buf);
	if (vb2_plane_size(vb, 0) < size)
		return -EINVAL;
	vb2_set_plane_payload(vb, 0, size);
	buf->daddr = vb2_dma_contig_plane_dma_addr(vb, 0);

	return 0;
}

static void mtk_raw_buf_cleanup(struct vb2_buffer *vb)
{
	struct mtk_raw_video *node = vb2_get_drv_priv(vb->vb2_queue);
	struct mtk_raw_buffer *buf = container_of(to_vb2_v4l2_buffer(vb),
						  struct mtk_raw_buffer, vb);

	mtk_raw_lsc_put(node->raw, buf->lsc);
	buf->lsc = NULL;
}

static void mtk_raw_buf_queue(struct vb2_buffer *vb)
{
	struct mtk_raw_video *node = vb2_get_drv_priv(vb->vb2_queue);
	struct mtk_raw_buffer *buf = container_of(to_vb2_v4l2_buffer(vb),
						  struct mtk_raw_buffer, vb);
	unsigned long flags;

	spin_lock_irqsave(&node->raw->lock, flags);
	list_add_tail(&buf->list, &node->queued);
	spin_unlock_irqrestore(&node->raw->lock, flags);
}

static void mtk_raw_return_buffers(struct mtk_raw_video *node, enum vb2_buffer_state state)
{
	struct mtk_raw_buffer *buf, *tmp;
	unsigned long flags;

	spin_lock_irqsave(&node->raw->lock, flags);
	list_for_each_entry_safe(buf, tmp, &node->queued, list) {
		list_del(&buf->list);
		vb2_buffer_done(&buf->vb.vb2_buf, state);
	}
	if (node->next)
		vb2_buffer_done(&node->next->vb.vb2_buf, state);
	if (node->active)
		vb2_buffer_done(&node->active->vb.vb2_buf, state);
	node->next = NULL;
	node->active = NULL;
	spin_unlock_irqrestore(&node->raw->lock, flags);
}

static int mtk_raw_start_streaming(struct vb2_queue *q, unsigned int count)
{
	struct mtk_raw_video *node = vb2_get_drv_priv(q);
	int ret;

	ret = mtk_raw_stream(node->raw, node, true);
	if (ret)
		mtk_raw_return_buffers(node, VB2_BUF_STATE_QUEUED);

	return ret;
}

static void mtk_raw_stop_streaming(struct vb2_queue *q)
{
	struct mtk_raw_video *node = vb2_get_drv_priv(q);

	mtk_raw_stream(node->raw, node, false);
	mtk_raw_return_buffers(node, VB2_BUF_STATE_ERROR);
}

static const struct vb2_ops mtk_raw_vb2_ops = {
	.queue_setup = mtk_raw_queue_setup,
	.buf_prepare = mtk_raw_buf_prepare,
	.buf_queue = mtk_raw_buf_queue,
	.buf_cleanup = mtk_raw_buf_cleanup,
	.start_streaming = mtk_raw_start_streaming,
	.stop_streaming = mtk_raw_stop_streaming,
};

static int mtk_raw_link_validate(struct media_link *link)
{
	struct video_device *vdev;
	struct mtk_raw_video *node;
	struct v4l2_subdev_format sfmt = {
		.which = V4L2_SUBDEV_FORMAT_ACTIVE,
		.pad = link->source->index,
	};
	struct v4l2_subdev *sd;
	int ret;

	if (!is_media_entity_v4l2_video_device(link->sink->entity))
		return 0;
	vdev = media_entity_to_video_device(link->sink->entity);
	node = video_get_drvdata(vdev);
	if (node->desc->buf_type != V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE)
		return 0;
	sd = media_entity_to_v4l2_subdev(link->source->entity);

	ret = v4l2_subdev_call_state_active(sd, pad, get_fmt, &sfmt);
	if (ret)
		return ret;
	if (sfmt.format.width != node->pix.width || sfmt.format.height != node->pix.height ||
	    (node->fmt && sfmt.format.code != node->fmt->code))
		return -EPIPE;

	return 0;
}

static const struct media_entity_operations mtk_raw_video_entity_ops = {
	.link_validate = mtk_raw_link_validate,
};

static int mtk_raw_video_init(struct mtk_raw *raw, struct mtk_raw_video *node,
			      const struct mtk_raw_node_desc *desc)
{
	struct video_device *vdev = &node->vdev;
	struct vb2_queue *q = &node->queue;
	bool out = desc->buf_type == V4L2_BUF_TYPE_META_OUTPUT;
	int ret;

	node->raw = raw;
	node->desc = desc;
	INIT_LIST_HEAD(&node->queued);
	mutex_init(&node->lock);

	if (desc->buf_type == V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE) {
		node->pix.pixelformat = desc->pad == MTK_RAW_PAD_YUV ? V4L2_PIX_FMT_NV12
								      : V4L2_PIX_FMT_SRGGB16;
		node->pix.width = 1920;
		node->pix.height = 1080;
		mtk_raw_fill_pix(node, &node->pix);
		node->fmt = mtk_raw_find_fmt(node->pix.pixelformat, desc->pad == MTK_RAW_PAD_YUV);
	} else {
		node->meta.dataformat = V4L2_META_FMT_GENERIC_8;
		node->meta.buffersize = out ? v4l2_isp_buffer_size(MTK_ISP6S_PARAMS_MAX_SIZE)
					   : MTK_RAW_STATS_SIZE;
	}

	q->type = desc->buf_type;
	q->io_modes = VB2_MMAP | VB2_DMABUF;
	q->drv_priv = node;
	q->buf_struct_size = sizeof(struct mtk_raw_buffer);
	q->ops = &mtk_raw_vb2_ops;
	q->mem_ops = &vb2_dma_contig_memops;
	/* The CPU reads the frames and statistics: let userspace ask for cacheable buffers. */
	q->allow_cache_hints = !out;
	q->timestamp_flags = V4L2_BUF_FLAG_TIMESTAMP_MONOTONIC;
	q->min_queued_buffers = 0;
	q->dev = raw->dev;
	q->lock = &node->lock;
	ret = vb2_queue_init(q);
	if (ret)
		return ret;

	node->pad.flags = out ? MEDIA_PAD_FL_SOURCE : MEDIA_PAD_FL_SINK;
	ret = media_entity_pads_init(&vdev->entity, 1, &node->pad);
	if (ret)
		return ret;

	snprintf(vdev->name, sizeof(vdev->name), "%s %s", dev_name(raw->dev), desc->name);
	vdev->entity.ops = &mtk_raw_video_entity_ops;
	vdev->fops = &mtk_raw_fops;
	vdev->ioctl_ops = &mtk_raw_ioctl_ops;
	vdev->release = video_device_release_empty;
	vdev->v4l2_dev = raw->sd.v4l2_dev;
	vdev->queue = q;
	vdev->lock = &node->lock;
	vdev->device_caps = desc->caps | V4L2_CAP_STREAMING;
	vdev->vfl_dir = out ? VFL_DIR_TX : VFL_DIR_RX;
	video_set_drvdata(vdev, node);

	ret = video_register_device(vdev, VFL_TYPE_VIDEO, -1);
	if (ret)
		goto err_entity;

	if (out)
		ret = media_create_pad_link(&vdev->entity, 0, &raw->sd.entity, desc->pad,
					    MEDIA_LNK_FL_ENABLED | MEDIA_LNK_FL_IMMUTABLE);
	else
		ret = media_create_pad_link(&raw->sd.entity, desc->pad, &vdev->entity, 0,
					    MEDIA_LNK_FL_ENABLED |
					    (desc->buf_type == V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE ?
					     0 : MEDIA_LNK_FL_IMMUTABLE));
	if (ret)
		goto err_vdev;

	return 0;

err_vdev:
	video_unregister_device(vdev);
err_entity:
	media_entity_cleanup(&vdev->entity);
	return ret;
}

int mtk_raw_video_register(struct mtk_raw *raw)
{
	unsigned int i;
	int ret;

	for (i = 0; i < MTK_RAW_NUM_NODES; i++) {
		ret = mtk_raw_video_init(raw, &raw->nodes[i], &mtk_raw_nodes[i]);
		if (ret)
			goto err;
	}

	return 0;

err:
	while (i--) {
		video_unregister_device(&raw->nodes[i].vdev);
		media_entity_cleanup(&raw->nodes[i].vdev.entity);
	}
	return ret;
}

void mtk_raw_video_unregister(struct mtk_raw *raw)
{
	unsigned int i;

	for (i = 0; i < MTK_RAW_NUM_NODES; i++) {
		video_unregister_device(&raw->nodes[i].vdev);
		media_entity_cleanup(&raw->nodes[i].vdev.entity);
	}
}
