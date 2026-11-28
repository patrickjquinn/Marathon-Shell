# MT6858 AI accelerator (APUSYS)

Whether the MediaTek MT6858 (Dimensity 7100, Jolla Phone JP2601) has an
APU (MDLA/VPU, "APUSYS") that an open driver can use. Everything here comes
from read-only analysis of the phone's stock partitions (backup
2026-11-25), its live stock device tree, MediaTek's GPL kernel modules for
MT6858 (YaAlex3/kernel_xiaomi_tanzanite-modules `a7f9e9e`,
`drivers/misc/mediatek/apusys`) and public specifications. No MediaTek code
or firmware is reproduced.

Status, 2026-11-29: **there is no usable APU.** Neural-network work on this
phone runs on the Mali-G610 MC2 (see [Instead](#instead-the-gpu)).

## Evidence

| Layer | What it shows |
|---|---|
| Specification | MediaTek's Dimensity 7100 page lists CPU, GPU, ISP and modem, and no APU or NPU. The Dimensity 7300 page lists "APU 655". Jolla ships no on-device AI. |
| Device tree | The live stock DTB and MediaTek's `mt6858.dts` have no apusys, mdla, vpu, apu-rproc, APU mailbox, APU IOMMU or APU reserved-memory node. `sapu-data-shm-size` is 0. |
| Firmware | The GPT has no `apusys` partition and `/vendor/firmware` holds no APU image. LK logs `load apu takes 0 ms` and `load apusys_rv takes 0 ms` on every boot, reserves no APU memory and passes no `apusys_status` argument. |
| Secure world | BL31 (`tee_a`, TF-A v2.12.0 `d18829892e1`) registers 87 MediaTek SIP handlers. None is `MTK_SIP_APUSYS_CONTROL` (0x51e), `MTK_SIP_APUSYS_MNOC_CONTROL` (0x519) or `MTK_SIP_APUPWR_CONTROL` (0x526), the calls the vendor `apusys_rv` driver uses to reset and boot the APU's RISC-V controller. GenieZone carries MediaTek's generic secure-APU code, but it binds only to `mediatek,mt6878/6886/6897/6899/6983/6985/6989/6991/6993-apusys_rv`. |
| Kernel | The stock `apusys.ko` and `apu_top.ko` are MediaTek's generic build, with platform data for mt6877, mt6893, mt6895, mt6991, mt8188 and others, but none for mt6858. `clk-mt6858` has no APU PLL or gate. The MT6363 `VSRAM_APU` LDO is an SCP supply (`vscp1-supply`), and the only MT6319 buck feeds the big CPU cluster. |
| Userspace | `ro.vendor.mtk_mvpu_support=0`. NeuroPilot, APUWare and the NNAPI shim are on `/vendor` (MediaTek's common drop), but no init script starts them and `init.mt6858.rc` never sets `/dev/apusys` permissions. |

Against that, `mtk-scpsys-mt6858.c` has an `apu` power domain with no
registers (`MTK_SCPD_APU_OPS`, a hook for an APU power driver), devapc
lists seven `APU_S_S` slave ports, and the SSPM power-meter tables name
MDLA and MVPU counters. MT8189 (Genio 720), whose multimedia blocks the
MT6858 shares, has an MDLA 5.3 behind `apusys_rv`. The die may therefore
contain APU logic, but nothing powers, clocks, loads or boots it.

## Why a driver can't fix this

- MDLA 5.x is driven through the APU's RISC-V controller, whose firmware
  MediaTek does not ship for this SoC. Genio's MT8189 firmware needs Genio's
  own TF-A and LK.
- Starting the controller goes through BL31 SIP calls that this BL31 lacks.
  Replacing BL31 or GenieZone means writing the boot chain, which has no
  USB recovery on MT6858.
- A presence probe (reading APU RPC `0x190f0000 + 0x44` from a test
  module) risks an SError on an unpowered or fused block. That means a
  hard reset, on a phone whose warm resets can hang. Even a positive
  answer leaves no firmware and no boot path, so the probe has not been run.

## Instead: the GPU

The Mali-G610 MC2 (Panthor) runs compute through Mesa 26.3:

- OpenCL 3.0 through Rusticl (OpenCL 3.1 platform). It has `cl_khr_fp16`,
  `cl_khr_integer_dot_product` and `cl_khr_il_program`, 2 compute units and
  a 1 GHz maximum.
- OpenGL ES 3.1 compute on surfaceless EGL.
- Vulkan through PanVK.

Measured on the phone, 2026-11-28, with a 4x4-blocked GEMM in OpenCL
(results checked against a double-precision CPU reference):

| n | fp32 | fp16 |
|---|---|---|
| 1024 | 57 ms, 37.5 GFLOP/s | 55 ms, 38.8 GFLOP/s |
| 2048 | 563 ms, 30.5 GFLOP/s | 339 ms, 50.7 GFLOP/s |

Mesa's Teflon TFLite delegate drives only NPUs (etnaviv, rocket), so the
model runtime is LiteRT (`tensorflow-lite`): XNNPACK on the CPU, or its GPU
delegate on OpenCL.

Models, measured on the phone with LiteRT 2.21 `benchmark_model`, 2026-11-29.
Power is the charger input with the battery full (system power), averaged
over 20 s runs; idle is 0.47 W.

| Model | Backend | Latency | Power | Energy per inference |
|---|---|---|---|---|
| MobileNet v2 float | CPU, 4 x A78 | 10.2 ms | 5.2 W | 49 mJ |
| MobileNet v2 float | GPU, fp16 | 17.5 ms | 2.4 W | 33 mJ |
| MobileNet v2 int8 | CPU, 4 x A78 | 9.9 ms | 3.2 W | 27 mJ |
| MobileNet v2 int8 | GPU, fp16 | 17.9 ms | 2.3 W | 32 mJ |
| SSD MobileNet v1 int8 | CPU, 4 x A78 | 22.3 ms | | |
| SSD MobileNet v1 int8 | GPU, fp16 (post-processing on the CPU) | 29.0 ms | | |

The GPU is about 1.7 times slower than the big cores but takes a third less
energy on float models and leaves the CPU free; int8 on the CPU is both the
fastest and the cheapest. The defaults follow:

- int8 models run on the CPU (XNNPACK);
- float and fp16 models are offloaded to the GPU in fp16, as are models
  that run while the CPU is busy (camera, UI).

Two driver interactions needed fixing in LiteRT (`tensorflow-lite` aport
patches): it loads the OpenCL loader by soname, and Panfrost reports a
per-kernel work-group limit (up to 1024) above the device's (256), so the
delegate's work-group picker produced launches Rusticl rejects. The second is
a Mesa bug too: `panfrost_get_compute_state_info` should clamp `max_threads`
to the screen's `max_threads_per_block`.
