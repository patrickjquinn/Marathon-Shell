// SPDX-License-Identifier: GPL-2.0
/* Bring-up: apply one DT overlay from the firmware path. Add-only, never removed. */
#include <linux/firmware.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/platform_device.h>

static char *fw = "jp2601-camera-isp.dtbo";
module_param(fw, charp, 0444);

static int __init isp_dt_init(void)
{
	struct platform_device *pdev;
	const struct firmware *f;
	int ovcs = 0, ret;

	pdev = platform_device_register_simple("isp-dt", PLATFORM_DEVID_NONE, NULL, 0);
	if (IS_ERR(pdev))
		return PTR_ERR(pdev);
	ret = request_firmware(&f, fw, &pdev->dev);
	if (!ret) {
		ret = of_overlay_fdt_apply(f->data, f->size, &ovcs, NULL);
		release_firmware(f);
	}
	platform_device_unregister(pdev);
	pr_info("isp-dt: %s applied: %d (changeset %d)\n", fw, ret, ovcs);
	return ret;
}
module_init(isp_dt_init);
MODULE_LICENSE("GPL");
