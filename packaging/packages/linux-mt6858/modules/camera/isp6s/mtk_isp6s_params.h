/* SPDX-License-Identifier: ((GPL-2.0+ WITH Linux-syscall-note) OR MIT) */
/*
 * MediaTek ISP 6s P1 raw pipe: parameters buffer format, in the V4L2 ISP
 * extensible layout (struct v4l2_isp_params_buffer holding typed blocks).
 */

#ifndef __MTK_ISP6S_PARAMS_H__
#define __MTK_ISP6S_PARAMS_H__

#include <linux/media/v4l2-isp.h>
#include <linux/types.h>

enum mtk_isp6s_params_block_type {
	MTK_ISP6S_PARAMS_BLC,
	MTK_ISP6S_PARAMS_WB,
	MTK_ISP6S_PARAMS_CCM,
	MTK_ISP6S_PARAMS_LSC,
};

/**
 * struct mtk_isp6s_params_blc - black level correction (OBC)
 * @header: block header, type MTK_ISP6S_PARAMS_BLC
 * @level: black level of the R, Gr, Gb and B channels, 12-bit
 *
 * The pipe subtracts the level and stretches the rest back to full range.
 */
struct mtk_isp6s_params_blc {
	struct v4l2_isp_params_block_header header;
	__u16 level[4];
} __attribute__((aligned(8)));

/**
 * struct mtk_isp6s_params_wb - white balance gains
 * @header: block header, type MTK_ISP6S_PARAMS_WB
 * @gain: gains of the R, Gr, Gb and B channels, Q9 (512 is 1.0), up to 8.0
 */
struct mtk_isp6s_params_wb {
	struct v4l2_isp_params_block_header header;
	__u16 gain[4];
} __attribute__((aligned(8)));

/**
 * struct mtk_isp6s_params_ccm - colour correction matrix
 * @header: block header, type MTK_ISP6S_PARAMS_CCM
 * @coeff: rows give the R, G and B outputs, columns weigh the R, G and B
 *	   inputs; signed Q9 (512 is 1.0), from -8.0 to just under 8.0
 *
 * The matrix applies after demosaicing. Without the block it is the identity.
 */
struct mtk_isp6s_params_ccm {
	struct v4l2_isp_params_block_header header;
	__s16 coeff[3][3];
} __attribute__((aligned(8)));

#define MTK_ISP6S_LSC_BLOCKS		16

/**
 * struct mtk_isp6s_params_lsc - lens shading correction
 * @header: block header, type MTK_ISP6S_PARAMS_LSC
 * @coeff: per block, by row and column from the top left; then the B, Gb, Gr
 *	   and R channels; then the twelve terms of the gain's polynomial
 *
 * The frame is split into 16 by 16 equal blocks of whole Bayer quads, the last
 * column and row taking what is left over. With u and v running from 0 to 1
 * across a block, left to right and top to bottom, a pixel's gain is
 *
 *   c[0] u^3 v + c[1] u v^3 + c[2] u^3 + c[3] u^2 v + c[4] u v^2 + c[5] v^3 +
 *   c[6] u^2 + c[7] u v + c[8] v^2 + c[9] u + c[10] v + c[11]
 *
 * c[11] is in Q12, the others in Q11. All are sign and magnitude, bit 15 being
 * the sign. Gains stay below 8.0. The correction applies before white balance.
 */
struct mtk_isp6s_params_lsc {
	struct v4l2_isp_params_block_header header;
	__u16 coeff[MTK_ISP6S_LSC_BLOCKS][MTK_ISP6S_LSC_BLOCKS][4][12];
} __attribute__((aligned(8)));

#define MTK_ISP6S_PARAMS_MAX_SIZE					\
	(sizeof(struct mtk_isp6s_params_blc) + sizeof(struct mtk_isp6s_params_wb) + \
	 sizeof(struct mtk_isp6s_params_ccm) + sizeof(struct mtk_isp6s_params_lsc))

#endif /* __MTK_ISP6S_PARAMS_H__ */
