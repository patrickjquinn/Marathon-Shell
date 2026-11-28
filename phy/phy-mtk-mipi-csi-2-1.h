/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Copyright (c) 2025 MediaTek Inc.
 */

#ifndef __PHY_MTK_MIPI_CSI_2_1_H__
#define __PHY_MTK_MIPI_CSI_2_1_H__

#include <linux/types.h>

struct device;
struct phy;

enum CSI_PORT {
	CSI_PORT_0 = 0,
	CSI_PORT_1,
	CSI_PORT_2,
	CSI_PORT_0A,
	CSI_PORT_0B,
	CSI_PORT_1A,
	CSI_PORT_1B,
	CSI_PORT_2A,
	CSI_PORT_2B,
	CSI_PORT_MAX_NUM,
};

/* phy_get_drvdata() of a phy-mtk-mipi-csi-2-1 PHY, read by the seninf driver */
struct mtk_mipi_cdphy_port {
	struct device *dev;
	void __iomem *base;
	struct phy *phy;
	u32 type;
	u32 mode;
	u32 num_lanes;

	s64 mipi_pixel_rate;
	s64 buffered_pixel_rate;
	s64 customized_pixel_rate;

	u32 port;
	u32 port_a;
	u32 port_b;
	u32 port_num;
	u32 is_4d1c:1;
	u32 is_cphy:1;
	u32 m_csi_efuse;

	void __iomem *reg_ana_csi_rx[CSI_PORT_MAX_NUM];
	void __iomem *reg_ana_dphy_top[CSI_PORT_MAX_NUM];
	void __iomem *reg_ana_cphy_top[CSI_PORT_MAX_NUM];

	u32 cphy_settle_delay_dt;
	u32 dphy_settle_delay_dt;
	u32 settle_delay_ck;
	u32 hs_trail_parameter;
};

#endif
