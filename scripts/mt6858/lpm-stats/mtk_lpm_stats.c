// SPDX-License-Identifier: GPL-2.0
/*
 * Reads the BL31's low-power statistics on MediaTek SoCs with the lpm SiP
 * interface (MT6789, MT6858): for each SPM constraint (MT6789: bus26m,
 * syspll, dram, cpu-buck-ldo; MT6858: vcore, bus26m, syspll) whether it is
 * enabled, how often the SoC entered it and what blocks it now. Read-only
 * firmware calls, as MediaTek's lpm debug driver makes them, one value per
 * file in /sys/kernel/mtk_lpm/.
 */
#include <linux/arm-smccc.h>
#include <linux/kobject.h>
#include <linux/module.h>
#include <linux/of.h>
#include <linux/sysfs.h>

#define SIP_LPM_CONTROL		ARM_SMCCC_CALL_VAL(ARM_SMCCC_FAST_CALL, ARM_SMCCC_SMC_64, \
						   ARM_SMCCC_OWNER_SIP, 0x507)
#define LPM_USER_SPM_DBG	1
#define LPM_ID(uid)		(0xDA000000 | (LPM_USER_SPM_DBG << 16) | (uid))
#define ACT_GET			BIT(2)

enum { IDLE_CNT = 1, RC_SWITCH = 5, RC_CNT = 6, COND_CHECK = 7, COND_BLOCK = 8,
       BLOCK_DETAIL = 10 };

#define NR_RC 6
/* The BL31's constraint order: MT6789's lpm, and MT6858's lpm v2 (as mt8189). */
static const char * const rc_mt6789[NR_RC] = {
	"bus26m", "syspll", "dram", "cpu_buck_ldo", "rc4", "rc5"
};
static const char * const rc_mt6858[NR_RC] = {
	"vcore", "bus26m", "syspll", "rc3", "rc4", "rc5"
};
static const char * const *rc_name = rc_mt6789;

static unsigned long lpm_get(u32 uid, unsigned long a, unsigned long b)
{
	struct arm_smccc_res res;

	arm_smccc_smc(SIP_LPM_CONTROL, LPM_ID(uid), ACT_GET, a, b, 0, 0, 0, &res);
	return res.a0;
}

struct rc_attr {
	struct kobj_attribute attr;
	u32 uid;
	int rc;
	int detail;
};

static ssize_t rc_show(struct kobject *kobj, struct kobj_attribute *attr, char *buf)
{
	struct rc_attr *a = container_of(attr, struct rc_attr, attr);

	if (a->uid == IDLE_CNT)
		return sysfs_emit(buf, "%lu\n", lpm_get(IDLE_CNT, a->rc, 0));
	if (a->uid == COND_BLOCK || a->uid == RC_SWITCH || a->uid == BLOCK_DETAIL)
		return sysfs_emit(buf, "%#010lx\n", lpm_get(a->uid, a->rc, a->detail));
	return sysfs_emit(buf, "%lu\n", lpm_get(a->uid, a->rc, 0));
}

/* idle_count, idle_duration, then per constraint switch, count, blocked,
 * block and the eight block detail words (cg0..cg7). */
#define NR_ATTRS (2 + NR_RC * (4 + 8))
static struct rc_attr attrs[NR_ATTRS];
static struct attribute *attr_ptrs[NR_ATTRS + 1];
static const struct attribute_group group = { .attrs = attr_ptrs };
static struct kobject *kobj;

static void add(int *n, const char *name, u32 uid, int rc, int detail)
{
	struct rc_attr *a = &attrs[*n];

	a->attr.attr.name = name;
	a->attr.attr.mode = 0444;
	a->attr.show = rc_show;
	a->uid = uid;
	a->rc = rc;
	a->detail = detail;
	attr_ptrs[(*n)++] = &a->attr.attr;
}

static int __init mtk_lpm_stats_init(void)
{
	static const char * const what[] = { "switch", "count", "blocked", "block" };
	static const u32 uid[] = { RC_SWITCH, RC_CNT, COND_CHECK, COND_BLOCK };
	int n = 0, rc, i, ret;

	if (of_machine_is_compatible("mediatek,mt6858"))
		rc_name = rc_mt6858;
	add(&n, "idle_count", IDLE_CNT, 0, 0);
	add(&n, "idle_duration", IDLE_CNT, 1, 0);
	for (rc = 0; rc < NR_RC; rc++) {
		for (i = 0; i < ARRAY_SIZE(what); i++)
			add(&n, kasprintf(GFP_KERNEL, "%s_%s", rc_name[rc], what[i]),
			    uid[i], rc, 0);
		for (i = 0; i < 8; i++)
			add(&n, kasprintf(GFP_KERNEL, "%s_cg%d", rc_name[rc], i),
			    BLOCK_DETAIL, rc, i);
	}
	for (i = 0; i < n; i++)
		if (!attrs[i].attr.attr.name)
			return -ENOMEM;

	kobj = kobject_create_and_add("mtk_lpm", kernel_kobj);
	if (!kobj)
		return -ENOMEM;
	ret = sysfs_create_group(kobj, &group);
	if (ret)
		kobject_put(kobj);
	return ret;
}

static void __exit mtk_lpm_stats_exit(void)
{
	int i;

	sysfs_remove_group(kobj, &group);
	kobject_put(kobj);
	for (i = 2; i < NR_ATTRS; i++)
		kfree(attrs[i].attr.attr.name);
}

module_init(mtk_lpm_stats_init);
module_exit(mtk_lpm_stats_exit);
MODULE_DESCRIPTION("MediaTek BL31 low-power statistics in sysfs");
MODULE_LICENSE("GPL");
