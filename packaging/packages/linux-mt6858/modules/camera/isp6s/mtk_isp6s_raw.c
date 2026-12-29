// SPDX-License-Identifier: GPL-2.0-only
/*
 * MediaTek ISP 6s P1 raw pipe driver (CAM_A/CAM_B on MT6858 and MT6789).
 *
 * The pipe takes a Bayer stream from a SENINF cam-mux and writes raw (IMGO)
 * and processed YUV (YUVO) frames to memory. Its subdev joins the SENINF
 * media graph the way CAMSV does: SENINF binds it through the DT graph and
 * links its source pads to the pipe's sink pad.
 */

#include <linux/dma-mapping.h>
#include <linux/interrupt.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/platform_device.h>
#include <linux/pm_qos.h>
#include <linux/pm_runtime.h>
#include <linux/remoteproc/mtk_vcp.h>
#include <media/v4l2-async.h>
#include <media/v4l2-event.h>
#include <media/v4l2-mc.h>

#include "mtk_isp6s_raw.h"
#include "mtk_isp6s_raw_regs.h"

#define MTK_RAW_AUTOSUSPEND_MS		100
#define MTK_RAW_MIN_SIZE		32
#define MTK_RAW_MAX_WIDTH		4224
#define MTK_RAW_MAX_HEIGHT		8192
#define MTK_RAW_MMDVFS_OPP		0	/* the fastest */
/* Under MT6858's mcusys-off (2100 us), in which the pipe drops frames */
#define MTK_RAW_CPU_LATENCY_US		1000

static const u32 mtk_raw_bayer_codes[] = {
	MEDIA_BUS_FMT_SBGGR10_1X10, MEDIA_BUS_FMT_SGBRG10_1X10,
	MEDIA_BUS_FMT_SGRBG10_1X10, MEDIA_BUS_FMT_SRGGB10_1X10,
	MEDIA_BUS_FMT_SBGGR12_1X12, MEDIA_BUS_FMT_SGBRG12_1X12,
	MEDIA_BUS_FMT_SGRBG12_1X12, MEDIA_BUS_FMT_SRGGB12_1X12,
};

static inline struct mtk_raw *sd_to_raw(struct v4l2_subdev *sd)
{
	return container_of(sd, struct mtk_raw, sd);
}

static bool mtk_raw_is_bayer(u32 code)
{
	unsigned int i;

	for (i = 0; i < ARRAY_SIZE(mtk_raw_bayer_codes); i++)
		if (mtk_raw_bayer_codes[i] == code)
			return true;

	return false;
}

static int mtk_raw_init_state(struct v4l2_subdev *sd, struct v4l2_subdev_state *state)
{
	static const struct v4l2_mbus_framefmt def = {
		.code = MEDIA_BUS_FMT_SRGGB10_1X10,
		.width = 1920,
		.height = 1080,
		.field = V4L2_FIELD_NONE,
		.colorspace = V4L2_COLORSPACE_RAW,
	};
	struct v4l2_mbus_framefmt *fmt;

	*v4l2_subdev_state_get_format(state, MTK_RAW_PAD_SINK) = def;
	*v4l2_subdev_state_get_format(state, MTK_RAW_PAD_RAW) = def;
	fmt = v4l2_subdev_state_get_format(state, MTK_RAW_PAD_YUV);
	*fmt = def;
	fmt->code = MEDIA_BUS_FMT_YUYV8_1_5X8;
	fmt->colorspace = V4L2_COLORSPACE_SRGB;

	return 0;
}

static int mtk_raw_enum_mbus_code(struct v4l2_subdev *sd,
				  struct v4l2_subdev_state *state,
				  struct v4l2_subdev_mbus_code_enum *code)
{
	switch (code->pad) {
	case MTK_RAW_PAD_SINK:
		if (code->index >= ARRAY_SIZE(mtk_raw_bayer_codes))
			return -EINVAL;
		code->code = mtk_raw_bayer_codes[code->index];
		return 0;
	case MTK_RAW_PAD_RAW:
		if (code->index)
			return -EINVAL;
		code->code = v4l2_subdev_state_get_format(state, MTK_RAW_PAD_SINK)->code;
		return 0;
	case MTK_RAW_PAD_YUV:
		if (code->index)
			return -EINVAL;
		code->code = MEDIA_BUS_FMT_YUYV8_1_5X8;
		return 0;
	case MTK_RAW_PAD_STATS:
	case MTK_RAW_PAD_PARAMS:
		if (code->index)
			return -EINVAL;
		code->code = MEDIA_BUS_FMT_METADATA_FIXED;
		return 0;
	}

	return -EINVAL;
}

static int mtk_raw_set_fmt(struct v4l2_subdev *sd, const struct v4l2_subdev_client_info *ci,
			   struct v4l2_subdev_state *state, struct v4l2_subdev_format *format)
{
	struct mtk_raw *raw = sd_to_raw(sd);
	struct v4l2_mbus_framefmt *sink, *src;

	if (format->which == V4L2_SUBDEV_FORMAT_ACTIVE && raw->running)
		return -EBUSY;

	if (format->pad != MTK_RAW_PAD_SINK)
		return v4l2_subdev_get_fmt(sd, state, format);

	sink = v4l2_subdev_state_get_format(state, MTK_RAW_PAD_SINK);
	if (!mtk_raw_is_bayer(format->format.code))
		format->format.code = MEDIA_BUS_FMT_SRGGB10_1X10;
	sink->code = format->format.code;
	sink->width = clamp_t(u32, format->format.width, MTK_RAW_MIN_SIZE, MTK_RAW_MAX_WIDTH);
	sink->height = clamp_t(u32, format->format.height, MTK_RAW_MIN_SIZE,
			       MTK_RAW_MAX_HEIGHT);
	sink->field = V4L2_FIELD_NONE;
	sink->colorspace = V4L2_COLORSPACE_RAW;
	format->format = *sink;

	src = v4l2_subdev_state_get_format(state, MTK_RAW_PAD_RAW);
	*src = *sink;
	src = v4l2_subdev_state_get_format(state, MTK_RAW_PAD_YUV);
	src->width = sink->width;
	src->height = sink->height;

	return 0;
}

static int mtk_raw_enable_streams(struct v4l2_subdev *sd, struct v4l2_subdev_state *state,
				  u32 pad, u64 streams_mask)
{
	return 0;
}

static int mtk_raw_disable_streams(struct v4l2_subdev *sd, struct v4l2_subdev_state *state,
				   u32 pad, u64 streams_mask)
{
	return 0;
}

static const struct v4l2_subdev_pad_ops mtk_raw_pad_ops = {
	.enum_mbus_code = mtk_raw_enum_mbus_code,
	.get_fmt = v4l2_subdev_get_fmt,
	.set_fmt = mtk_raw_set_fmt,
	.link_validate = v4l2_subdev_link_validate_default,
	.enable_streams = mtk_raw_enable_streams,
	.disable_streams = mtk_raw_disable_streams,
};

static int mtk_raw_subscribe_event(struct v4l2_subdev *sd, struct v4l2_fh *fh,
				   struct v4l2_event_subscription *sub)
{
	if (sub->type != V4L2_EVENT_FRAME_SYNC)
		return -EINVAL;

	return v4l2_event_subscribe(fh, sub, 0, NULL);
}

static const struct v4l2_subdev_core_ops mtk_raw_core_ops = {
	.subscribe_event = mtk_raw_subscribe_event,
	.unsubscribe_event = v4l2_event_subdev_unsubscribe,
};

static const struct v4l2_subdev_ops mtk_raw_subdev_ops = {
	.core = &mtk_raw_core_ops,
	.pad = &mtk_raw_pad_ops,
};

static int mtk_raw_registered(struct v4l2_subdev *sd)
{
	return mtk_raw_video_register(sd_to_raw(sd));
}

static void mtk_raw_unregistered(struct v4l2_subdev *sd)
{
	mtk_raw_video_unregister(sd_to_raw(sd));
}

static const struct v4l2_subdev_internal_ops mtk_raw_internal_ops = {
	.init_state = mtk_raw_init_state,
	.registered = mtk_raw_registered,
	.unregistered = mtk_raw_unregistered,
};

static int mtk_raw_link_setup(struct media_entity *entity, const struct media_pad *local,
			      const struct media_pad *remote, u32 flags)
{
	struct mtk_raw *raw = sd_to_raw(media_entity_to_v4l2_subdev(entity));

	if (local->index != MTK_RAW_PAD_SINK)
		return 0;

	raw->seninf = (flags & MEDIA_LNK_FL_ENABLED) ?
		      media_entity_to_v4l2_subdev(remote->entity) : NULL;

	return 0;
}

static const struct media_entity_operations mtk_raw_entity_ops = {
	.link_setup = mtk_raw_link_setup,
	.link_validate = v4l2_subdev_link_validate,
	.get_fwnode_pad = v4l2_subdev_get_fwnode_pad_1_to_1,
};

static bool mtk_raw_is_capture(const struct mtk_raw_video *node)
{
	return node->desc->buf_type == V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
}

/* Every capture node with an enabled link is streaming. */
static bool mtk_raw_all_streaming(struct mtk_raw *raw)
{
	for (unsigned int i = 0; i < MTK_RAW_NUM_NODES; i++) {
		struct mtk_raw_video *node = &raw->nodes[i];

		if (mtk_raw_is_capture(node) && !node->streaming &&
		    media_pad_remote_pad_first(&node->pad))
			return false;
	}

	return true;
}

static int mtk_raw_start(struct mtk_raw *raw)
{
	int ret;

	if (!raw->seninf)
		return -ENOLINK;

	ret = pm_runtime_resume_and_get(raw->dev);
	if (ret)
		return ret;

	/*
	 * The VCP's MMDVFS sets the pipe's clock and lowers it with no vote:
	 * the TG then overruns on anything wider than a binned mode.
	 */
	if (raw->vcp) {
		ret = mtk_vcp_mmdvfs_vote(raw->vcp, MTK_VCP_MMDVFS_USER_CAM,
					  MTK_RAW_MMDVFS_OPP);
		if (ret)
			goto err_pm;
	}

	ret = mtk_raw_hw_start(raw);
	if (ret)
		goto err_vote;
	cpu_latency_qos_add_request(&raw->cpu_qos, MTK_RAW_CPU_LATENCY_US);
	enable_irq(raw->irq);

	ret = v4l2_subdev_call(raw->seninf, video, s_stream, 1);
	if (ret)
		goto err_hw;

	raw->running = true;
	return 0;

err_hw:
	disable_irq(raw->irq);
	cpu_latency_qos_remove_request(&raw->cpu_qos);
	mtk_raw_hw_stop(raw);
err_vote:
	if (raw->vcp)
		mtk_vcp_mmdvfs_vote(raw->vcp, MTK_VCP_MMDVFS_USER_CAM, MTK_VCP_MMDVFS_OPP_NONE);
err_pm:
	pm_runtime_put_autosuspend(raw->dev);
	return ret;
}

static void mtk_raw_stop(struct mtk_raw *raw)
{
	v4l2_subdev_call(raw->seninf, video, s_stream, 0);
	disable_irq(raw->irq);
	cpu_latency_qos_remove_request(&raw->cpu_qos);
	mtk_raw_hw_stop(raw);
	raw->running = false;
	if (raw->vcp)
		mtk_vcp_mmdvfs_vote(raw->vcp, MTK_VCP_MMDVFS_USER_CAM, MTK_VCP_MMDVFS_OPP_NONE);
	pm_runtime_put_autosuspend(raw->dev);
}

/*
 * The pipe starts when the last capture node with an enabled link streams,
 * so the raw and YUV outputs run together when both links are enabled. The
 * first capture node to stop stops the pipe. The meta nodes never start or
 * stop it: params buffers apply from the next frame whenever they come, and
 * statistics flow only if the stats node streamed before the pipe started.
 */
int mtk_raw_stream(struct mtk_raw *raw, struct mtk_raw_video *node, bool on)
{
	int ret = 0;

	mutex_lock(&raw->stream_lock);

	if (!mtk_raw_is_capture(node)) {
		node->streaming = on;
		goto out;
	}

	if (!on) {
		if (!node->streaming)
			goto out;
		node->streaming = false;
		if (raw->running)
			mtk_raw_stop(raw);
		video_device_pipeline_stop(&node->vdev);
		goto out;
	}

	if (raw->running) {
		ret = -EBUSY;
		goto out;
	}
	if (!media_pad_remote_pad_first(&node->pad)) {
		ret = -ENOLINK;
		goto out;
	}

	ret = video_device_pipeline_start(&node->vdev, &raw->pipe);
	if (ret)
		goto out;
	node->streaming = true;

	if (!mtk_raw_all_streaming(raw))
		goto out;

	ret = mtk_raw_start(raw);
	if (ret) {
		node->streaming = false;
		video_device_pipeline_stop(&node->vdev);
	}
out:
	mutex_unlock(&raw->stream_lock);
	return ret;
}

static int mtk_raw_v4l2_init(struct mtk_raw *raw)
{
	struct v4l2_subdev *sd = &raw->sd;
	int ret;

	v4l2_subdev_init(sd, &mtk_raw_subdev_ops);
	sd->internal_ops = &mtk_raw_internal_ops;
	sd->dev = raw->dev;
	sd->owner = THIS_MODULE;
	sd->flags |= V4L2_SUBDEV_FL_HAS_DEVNODE | V4L2_SUBDEV_FL_HAS_EVENTS;
	sd->entity.function = MEDIA_ENT_F_PROC_VIDEO_ISP;
	sd->entity.ops = &mtk_raw_entity_ops;
	/* SENINF picks its cam-mux by the engine's name: "cam1" is CAM_A. */
	snprintf(sd->name, sizeof(sd->name), "%s", dev_name(raw->dev));
	v4l2_set_subdevdata(sd, raw);

	raw->pads[MTK_RAW_PAD_SINK].flags = MEDIA_PAD_FL_SINK | MEDIA_PAD_FL_MUST_CONNECT;
	raw->pads[MTK_RAW_PAD_RAW].flags = MEDIA_PAD_FL_SOURCE;
	raw->pads[MTK_RAW_PAD_YUV].flags = MEDIA_PAD_FL_SOURCE;
	raw->pads[MTK_RAW_PAD_STATS].flags = MEDIA_PAD_FL_SOURCE;
	raw->pads[MTK_RAW_PAD_PARAMS].flags = MEDIA_PAD_FL_SINK;
	ret = media_entity_pads_init(&sd->entity, MTK_RAW_NUM_PADS, raw->pads);
	if (ret)
		return ret;

	ret = v4l2_subdev_init_finalize(sd);
	if (ret)
		goto err_entity;

	ret = v4l2_async_register_subdev(sd);
	if (ret)
		goto err_finalize;

	return 0;

err_finalize:
	v4l2_subdev_cleanup(sd);
err_entity:
	media_entity_cleanup(&sd->entity);
	return ret;
}

static int mtk_raw_runtime_suspend(struct device *dev)
{
	struct mtk_raw *raw = dev_get_drvdata(dev);

	clk_bulk_disable_unprepare(raw->num_clks, raw->clks);

	return 0;
}

static int mtk_raw_runtime_resume(struct device *dev)
{
	struct mtk_raw *raw = dev_get_drvdata(dev);

	return clk_bulk_prepare_enable(raw->num_clks, raw->clks);
}

static void mtk_raw_put_vcp(void *vcp)
{
	mtk_vcp_put(vcp);
}

static int mtk_raw_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct mtk_raw *raw;
	unsigned int i;
	int ret;

	raw = devm_kzalloc(dev, sizeof(*raw), GFP_KERNEL);
	if (!raw)
		return -ENOMEM;
	raw->dev = dev;
	platform_set_drvdata(pdev, raw);
	mutex_init(&raw->stream_lock);
	spin_lock_init(&raw->lock);

	ret = dma_set_mask_and_coherent(dev, DMA_BIT_MASK(32));
	if (ret)
		return ret;

	raw->regs = devm_platform_ioremap_resource(pdev, 0);
	if (IS_ERR(raw->regs))
		return PTR_ERR(raw->regs);

	raw->num_clks = devm_clk_bulk_get_all(dev, &raw->clks);
	if (raw->num_clks < 0)
		return dev_err_probe(dev, raw->num_clks, "failed to get the clocks\n");

	if (of_property_present(dev->of_node, "mediatek,vcp")) {
		raw->vcp = mtk_vcp_get(dev);
		if (IS_ERR(raw->vcp))
			return dev_err_probe(dev, PTR_ERR(raw->vcp), "failed to get the VCP\n");
		ret = devm_add_action_or_reset(dev, mtk_raw_put_vcp, raw->vcp);
		if (ret)
			return ret;
	}

	raw->irq = platform_get_irq(pdev, 0);
	if (raw->irq < 0)
		return raw->irq;
	/* The pipe's registers are only reachable while it is powered. */
	ret = devm_request_irq(dev, raw->irq, mtk_raw_irq, IRQF_NO_AUTOEN, dev_name(dev), raw);
	if (ret)
		return ret;

	/* A row to spare: whether LSCI reads one past its size is not known. */
	for (i = 0; i < MTK_RAW_LSC_TABLES; i++) {
		raw->lsc[i].vaddr = dmam_alloc_coherent(dev, PAGE_ALIGN(LSC_ROW_BYTES * 17),
							&raw->lsc[i].daddr, GFP_KERNEL);
		if (!raw->lsc[i].vaddr)
			return -ENOMEM;
	}

	pm_runtime_set_autosuspend_delay(dev, MTK_RAW_AUTOSUSPEND_MS);
	pm_runtime_use_autosuspend(dev);
	ret = devm_pm_runtime_enable(dev);
	if (ret)
		return ret;

	return mtk_raw_v4l2_init(raw);
}

static void mtk_raw_remove(struct platform_device *pdev)
{
	struct mtk_raw *raw = platform_get_drvdata(pdev);

	v4l2_async_unregister_subdev(&raw->sd);
	v4l2_subdev_cleanup(&raw->sd);
	media_entity_cleanup(&raw->sd.entity);
}

static const struct dev_pm_ops mtk_raw_pm_ops = {
	RUNTIME_PM_OPS(mtk_raw_runtime_suspend, mtk_raw_runtime_resume, NULL)
};

static const struct of_device_id mtk_raw_of_ids[] = {
	{ .compatible = "mediatek,mt6858-cam-raw" },
	{ }
};
MODULE_DEVICE_TABLE(of, mtk_raw_of_ids);

static struct platform_driver mtk_raw_driver = {
	.probe = mtk_raw_probe,
	.remove = mtk_raw_remove,
	.driver = {
		.name = "mtk-isp6s-raw",
		.of_match_table = mtk_raw_of_ids,
		.pm = pm_ptr(&mtk_raw_pm_ops),
	},
};
module_platform_driver(mtk_raw_driver);

MODULE_DESCRIPTION("MediaTek ISP 6s P1 raw pipe driver");
MODULE_LICENSE("GPL");
MODULE_SOFTDEP("pre: mtk-seninf6s");
