// SPDX-License-Identifier: GPL-2.0
/*
 * MediaTek ISP 6s P1 raw pipe: bring-up backend for the CAMSV V4L2 core.
 * The timing generator grabs the SENINF cam-mux stream and IMGO writes it
 * to memory with every processing module off.
 */

#include <linux/device.h>
#include <linux/dma-mapping.h>
#include <linux/interrupt.h>
#include <linux/iopoll.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/platform_device.h>

#include "../camsv/mtk_camsv.h"
#include "mtk_cam_raw_regs.h"

#define MTK_RAW_AUTOSUSPEND_DELAY_MS	100

/* Bring-up knobs, to be replaced by fixed values once the path is known. */
static uint ctl_en = 0x1;
module_param(ctl_en, uint, 0644);
static uint ctl_en2 = 0x2800;
module_param(ctl_en2, uint, 0644);
static uint ctl_en3;
module_param(ctl_en3, uint, 0644);
static uint ctl_sel;
module_param(ctl_sel, uint, 0644);
static uint ctl_sel2;
module_param(ctl_sel2, uint, 0644);
static int fmt_sel = -1;
module_param(fmt_sel, int, 0644);
static uint ctl_misc = 0x74;
module_param(ctl_misc, uint, 0644);
static uint tg_mode = RAW_TG_SEN_MODE_TIME_STP_EN | RAW_TG_SEN_MODE_DBL_DATA_BUS;
module_param(tg_mode, uint, 0644);
static uint imgo_con = 0x80000100;
module_param(imgo_con, uint, 0644);
static uint imgo_con2 = 0x00800040;
module_param(imgo_con2, uint, 0644);
static uint imgo_con3 = 0x00400020;
module_param(imgo_con3, uint, 0644);
static uint int_en = RAW_INT_TG_ERR | RAW_INT_TG_GBERR | RAW_INT_SOF |
		     RAW_INT_HW_PASS1_DON | RAW_INT_SW_PASS1_DON | RAW_INT_DMA_ERR;
module_param(int_en, uint, 0644);

static const struct mtk_cam_conf raw_conf = {
	.enableFH = false,
};

static u32 raw_read(struct mtk_cam_dev *cam, u32 reg)
{
	return readl(cam->regs + reg);
}

static void raw_write(struct mtk_cam_dev *cam, u32 reg, u32 val)
{
	writel(val, cam->regs + reg);
}

static unsigned char raw_get_pixel_mode(struct mtk_cam_dev *cam)
{
	return !!(tg_mode & RAW_TG_SEN_MODE_DBL_DATA_BUS);
}

static void raw_update_buffers_add(struct mtk_cam_dev *cam,
				   struct mtk_cam_dev_buffer *buf)
{
	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_BASE_ADDR, buf->daddr);
	raw_write(cam, RAW_CTL_FBC_RCNT_INC, RAW_DMA_EN_IMGO);
}

static void raw_cmos_vf_hw_enable(struct mtk_cam_dev *cam, bool pak_en)
{
	raw_write(cam, RAW_TG_VF_CON,
		  raw_read(cam, RAW_TG_VF_CON) | RAW_TG_VF_CON_VFDATA_EN);
}

static void raw_cmos_vf_hw_disable(struct mtk_cam_dev *cam, bool pak_en)
{
	raw_write(cam, RAW_TG_SEN_MODE,
		  raw_read(cam, RAW_TG_SEN_MODE) & ~RAW_TG_SEN_MODE_CMOS_EN);
	raw_write(cam, RAW_TG_VF_CON,
		  raw_read(cam, RAW_TG_VF_CON) & ~RAW_TG_VF_CON_VFDATA_EN);
}

/*
 * FMT_SEL: IMGO's format in [8:4] (0 and 12-15 write 16 bits per pixel, 8,
 * 9, 10 and 11 pack 8, 10, 12 and 14 bits), RRZO's depth in [3:2]. Where the
 * TG input depth goes is still open: tg_fmt lands in [1:0] for now.
 */
static int imgo_fmt;
module_param(imgo_fmt, int, 0644);
static int tg_fmt = -1;
module_param(tg_fmt, int, 0644);

static u32 raw_fmt_sel(const struct mtk_cam_format_info *fi)
{
	u32 tg;

	if (fmt_sel >= 0)
		return fmt_sel;

	switch (fi->code) {
	case MEDIA_BUS_FMT_SBGGR8_1X8:
	case MEDIA_BUS_FMT_SGBRG8_1X8:
	case MEDIA_BUS_FMT_SGRBG8_1X8:
	case MEDIA_BUS_FMT_SRGGB8_1X8:
		tg = 0;
		break;
	case MEDIA_BUS_FMT_SBGGR12_1X12:
	case MEDIA_BUS_FMT_SGBRG12_1X12:
	case MEDIA_BUS_FMT_SGRBG12_1X12:
	case MEDIA_BUS_FMT_SRGGB12_1X12:
		tg = 2;
		break;
	default:
		tg = 1;
		break;
	}
	if (tg_fmt >= 0)
		tg = tg_fmt;

	return (imgo_fmt << 4) | tg;
}

static int raw_reset(struct mtk_cam_dev *cam)
{
	u32 val;
	int ret;

	raw_write(cam, RAW_CTL_SW_CTL, 0);
	raw_write(cam, RAW_CTL_SW_CTL, RAW_SW_CTL_RST_TRIG);
	ret = readl_poll_timeout_atomic(cam->regs + RAW_CTL_SW_CTL, val,
					val & RAW_SW_CTL_RST_ST, 10, 100000);
	if (ret)
		dev_err(cam->dev, "reset timed out, SW_CTL 0x%x DMA_RSTSTAT 0x%x\n",
			val, raw_read(cam, RAW_DMA_SOFT_RSTSTAT));
	raw_write(cam, RAW_CTL_SW_CTL, RAW_SW_CTL_SW_RST);
	raw_write(cam, RAW_CTL_SW_CTL, 0);

	return ret;
}

static void raw_dump(struct mtk_cam_dev *cam, const char *when)
{
	void __iomem *in = cam->regs + RAW_INNER_OFFSET;

	dev_info(cam->dev,
		 "%s: EN %08x/%08x/%08x DMA %08x/%08x SEL %08x/%08x FMT %08x MISC %08x INT %08x/%08x/%08x\n",
		 when, readl(in + RAW_CTL_EN), readl(in + RAW_CTL_EN2),
		 readl(in + RAW_CTL_EN3), readl(in + RAW_CTL_DMA_EN),
		 readl(in + RAW_CTL_DMA2_EN), readl(in + RAW_CTL_SEL),
		 readl(in + RAW_CTL_SEL2), readl(in + RAW_CTL_FMT_SEL),
		 readl(in + RAW_CTL_MISC), raw_read(cam, RAW_CTL_INT_EN),
		 raw_read(cam, RAW_CTL_INT3_STATUS),
		 raw_read(cam, RAW_CTL_INT4_STATUS));
	dev_info(cam->dev,
		 "%s: TG %08x %08x %08x %08x %08x INTER %08x IMGO %08x x%08x y%08x s%08x con %08x err %08x fbc %08x/%08x rst %08x\n",
		 when, readl(in + RAW_TG_SEN_MODE), readl(in + RAW_TG_VF_CON),
		 readl(in + RAW_TG_SEN_GRAB_PXL), readl(in + RAW_TG_SEN_GRAB_LIN),
		 readl(in + RAW_TG_PATH_CFG), raw_read(cam, RAW_TG_INTER_ST),
		 readl(in + RAW_DMA_IMGO + RAW_DMA_BASE_ADDR),
		 readl(in + RAW_DMA_IMGO + RAW_DMA_XSIZE),
		 readl(in + RAW_DMA_IMGO + RAW_DMA_YSIZE),
		 readl(in + RAW_DMA_IMGO + RAW_DMA_STRIDE),
		 readl(in + RAW_DMA_IMGO + RAW_DMA_CON),
		 raw_read(cam, RAW_DMA_IMGO_ERR_STAT),
		 raw_read(cam, RAW_FBC_IMGO_CTL1), raw_read(cam, RAW_FBC_IMGO_CTL2),
		 raw_read(cam, RAW_DMA_SOFT_RSTSTAT));
}

static int raw_setup(struct mtk_cam_dev *cam, u32 w, u32 h, u32 bpl)
{
	const struct mtk_cam_format_info *fi = cam->vdev.fmtinfo;
	unsigned long flags;
	int ret;

	ret = pm_runtime_resume_and_get(cam->dev);
	if (ret < 0)
		return ret;

	raw_dump(cam, "power-on");

	spin_lock_irqsave(&cam->irqlock, flags);

	ret = raw_reset(cam);
	if (ret)
		goto out;

	raw_write(cam, RAW_CTL_INT_EN, 0);
	raw_write(cam, RAW_CQ_EN, 0);
	raw_write(cam, RAW_DMA_FRAME_HEADER_EN1, 0);

	raw_write(cam, RAW_TG_SEN_MODE, tg_mode);
	raw_write(cam, RAW_TG_SEN_GRAB_PXL, w << 16);
	raw_write(cam, RAW_TG_SEN_GRAB_LIN, h << 16);

	raw_write(cam, RAW_CTL_EN, ctl_en);
	raw_write(cam, RAW_CTL_EN2, ctl_en2);
	raw_write(cam, RAW_CTL_EN3, ctl_en3);
	raw_write(cam, RAW_CTL_SEL, ctl_sel);
	raw_write(cam, RAW_CTL_SEL2, ctl_sel2);
	raw_write(cam, RAW_CTL_FMT_SEL, raw_fmt_sel(fi));
	raw_write(cam, RAW_CTL_MISC, ctl_misc);

	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_XSIZE,
		  mtk_cam_line_bytes(fi, w, raw_get_pixel_mode(cam)) - 1);
	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_YSIZE, h - 1);
	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_STRIDE, bpl);
	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_OFST_ADDR, 0);
	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_CROP, 0);
	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_CON, imgo_con);
	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_CON2, imgo_con2);
	raw_write(cam, RAW_DMA_IMGO + RAW_DMA_CON3, imgo_con3);

	raw_write(cam, RAW_FBC_IMGO_CTL1, 0);
	raw_write(cam, RAW_FBC_IMGO_CTL1, RAW_FBC_EN | RAW_FBC_MODE);
	raw_write(cam, RAW_CTL_DMA_EN, RAW_DMA_EN_IMGO);

	raw_write(cam, RAW_CTL_INT_EN, int_en);
	enable_irq(cam->irq);
	raw_write(cam, RAW_TG_SEN_MODE,
		  raw_read(cam, RAW_TG_SEN_MODE) | RAW_TG_SEN_MODE_CMOS_EN);
out:
	spin_unlock_irqrestore(&cam->irqlock, flags);
	raw_dump(cam, "configured");
	pm_runtime_put_autosuspend(cam->dev);

	return ret;
}

static void raw_stop(struct mtk_cam_dev *cam)
{
	unsigned long flags;

	raw_dump(cam, "stop");
	disable_irq(cam->irq);
	spin_lock_irqsave(&cam->irqlock, flags);
	raw_write(cam, RAW_CTL_INT_EN, 0);
	raw_write(cam, RAW_CTL_DMA_EN, 0);
	raw_write(cam, RAW_FBC_IMGO_CTL1, 0);
	spin_unlock_irqrestore(&cam->irqlock, flags);
}

static irqreturn_t raw_irq(int irq, void *data)
{
	struct mtk_cam_dev *cam = data;
	struct mtk_cam_irq_info *info = &cam->irq_info;
	struct mtk_cam_dev_buffer *buf;
	u32 status;

	spin_lock(&cam->irqlock);

	status = raw_read(cam, RAW_CTL_INT_STATUS);
	if (!status) {
		spin_unlock(&cam->irqlock);
		return IRQ_NONE;
	}

	info->irq_status = status;
	info->imgo_base_addr = raw_read(cam, RAW_INNER_OFFSET + RAW_DMA_IMGO);
	info->imgo_ctl1 = raw_read(cam, RAW_FBC_IMGO_CTL1);
	info->imgo_ctl2 = raw_read(cam, RAW_FBC_IMGO_CTL2);
	info->imgo_error = raw_read(cam, RAW_DMA_IMGO_ERR_STAT);

	if (status & (RAW_INT_SW_PASS1_DON | RAW_INT_HW_PASS1_DON)) {
		cam->sequence++;
		if (cam->buf_curr) {
			cam->buf_curr->v4l2_buf.sequence = cam->sequence;
			cam->buf_curr->v4l2_buf.vb2_buf.timestamp = ktime_get_ns();
			vb2_buffer_done(&cam->buf_curr->v4l2_buf.vb2_buf,
					VB2_BUF_STATE_DONE);
			cam->buf_curr = NULL;
		}
		buf = list_first_entry_or_null(&cam->buf_list,
					       struct mtk_cam_dev_buffer, list);
		if (buf) {
			raw_update_buffers_add(cam, buf);
			list_del(&buf->list);
			cam->buf_curr = buf;
		}
	}

	spin_unlock(&cam->irqlock);

	return IRQ_WAKE_THREAD;
}

static irqreturn_t raw_irq_thread(int irq, void *data)
{
	struct mtk_cam_dev *cam = data;
	struct mtk_cam_irq_info *info = &cam->irq_info;

	dev_info_ratelimited(cam->dev,
			     "seq %u int 0x%x imgo 0x%x fbc 0x%x/0x%x err 0x%x\n",
			     cam->sequence, info->irq_status, info->imgo_base_addr,
			     info->imgo_ctl1, info->imgo_ctl2, info->imgo_error);

	return IRQ_HANDLED;
}

static struct mtk_cam_hw_functions raw_hw_functions = {
	.mtk_cam_setup = raw_setup,
	.mtk_cam_reset = raw_stop,
	.mtk_cam_update_buffers_add = raw_update_buffers_add,
	.mtk_cam_cmos_vf_hw_enable = raw_cmos_vf_hw_enable,
	.mtk_cam_cmos_vf_hw_disable = raw_cmos_vf_hw_disable,
	.mtk_cam_get_pixel_mode = raw_get_pixel_mode,
};

static int raw_runtime_suspend(struct device *dev)
{
	struct mtk_cam_dev *cam = dev_get_drvdata(dev);

	clk_bulk_disable_unprepare(cam->num_clks, cam->clks);

	return 0;
}

static int raw_runtime_resume(struct device *dev)
{
	struct mtk_cam_dev *cam = dev_get_drvdata(dev);

	return clk_bulk_prepare_enable(cam->num_clks, cam->clks);
}

static int raw_probe(struct platform_device *pdev)
{
	static const char * const clk_names[] = {
		"cam", "camtg", "gals", "raw-cam", "raw-camtg", "camtm",
	};
	struct device *dev = &pdev->dev;
	struct mtk_cam_dev *cam;
	int ret, i;

	ret = dma_set_mask_and_coherent(dev, DMA_BIT_MASK(32));
	if (ret)
		return ret;

	cam = devm_kzalloc(dev, sizeof(*cam), GFP_KERNEL);
	if (!cam)
		return -ENOMEM;

	cam->conf = &raw_conf;
	cam->dev = dev;
	dev_set_drvdata(dev, cam);

	cam->regs = devm_platform_ioremap_resource(pdev, 0);
	if (IS_ERR(cam->regs))
		return PTR_ERR(cam->regs);

	cam->num_clks = ARRAY_SIZE(clk_names);
	cam->clks = devm_kcalloc(dev, cam->num_clks, sizeof(*cam->clks),
				 GFP_KERNEL);
	if (!cam->clks)
		return -ENOMEM;
	for (i = 0; i < cam->num_clks; i++)
		cam->clks[i].id = clk_names[i];
	ret = devm_clk_bulk_get(dev, cam->num_clks, cam->clks);
	if (ret)
		return dev_err_probe(dev, ret, "failed to get the clocks\n");

	cam->irq = platform_get_irq(pdev, 0);
	ret = devm_request_threaded_irq(dev, cam->irq, raw_irq, raw_irq_thread,
					IRQF_ONESHOT | IRQF_NO_AUTOEN, dev_name(dev), cam);
	if (ret)
		return ret;

	cam->hw_functions = &raw_hw_functions;
	spin_lock_init(&cam->irqlock);

	pm_runtime_set_autosuspend_delay(dev, MTK_RAW_AUTOSUSPEND_DELAY_MS);
	pm_runtime_use_autosuspend(dev);
	pm_runtime_set_suspended(dev);
	ret = devm_pm_runtime_enable(dev);
	if (ret)
		return ret;

	return mtk_isp6s_camsv_dev_init(cam);
}

static void raw_remove(struct platform_device *pdev)
{
	struct mtk_cam_dev *cam = dev_get_drvdata(&pdev->dev);

	mtk_isp6s_camsv_dev_cleanup(cam);
}

static const struct dev_pm_ops raw_pm_ops = {
	SET_RUNTIME_PM_OPS(raw_runtime_suspend, raw_runtime_resume, NULL)
};

static const struct of_device_id raw_of_ids[] = {
	{ .compatible = "mediatek,mt6858-cam-raw" },
	{}
};
MODULE_DEVICE_TABLE(of, raw_of_ids);

static struct platform_driver raw_driver = {
	.probe = raw_probe,
	.remove = raw_remove,
	.driver = {
		.name = "mtk-isp6s-raw",
		.of_match_table = raw_of_ids,
		.pm = &raw_pm_ops,
	},
};
module_platform_driver(raw_driver);

MODULE_DESCRIPTION("MediaTek ISP 6s P1 raw pipe");
MODULE_LICENSE("GPL");
MODULE_SOFTDEP("pre: mtk-seninf6s");
