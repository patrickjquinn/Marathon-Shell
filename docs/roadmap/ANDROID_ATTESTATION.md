# Android attestation and app compatibility under Deckard

Status as of 7 December 2026. Measured on the Jolla Phone (JP2601, MediaTek
MT6858) and Q25 phone 2 (Zinwa Q25, MediaTek MT6789). Both run Deckard's
LineageOS 23.2 image (Android 16, build BP4A.251205.006, 28 October 2026)
with microG 0.3.18.

## Rules

Android under Deckard reports the device it really runs on and nothing else:

- no other device's build fingerprint;
- no leaked or third-party keyboxes or attestation keys;
- no faked `verifiedBootState` and no faked locked bootloader;
- no PlayIntegrityFix-style hooks.

The work is to remove false signals (emulator, container, spoofed device)
and to close real security gaps. It never adds new claims the hardware or
software cannot back.

## Where things stand

| | Before | After (hand-deployed; Marathon-Deckard #35) |
|---|---|---|
| Build fingerprint | `google/tangorpro/tangorpro:16/BP4A.260205.001/14624666:user/release-keys` (a Pixel Tablet's) | `Jolla/lineage_deckard_arm64_only/jp2601:16/BP4A.251205.006/1793176546:userdebug/test-keys`; on the Q25 `Zinwa/…/q25:…` |
| Maker, brand | Deckard, deckard | Jolla; Zinwa (from the device tree) |
| Device, board | deckard_arm64_only, deckard | jp2601; q25 |
| Platform, SoC | deckard, unset | mt6858, MediaTek MT6858; mt6789, MediaTek MT6789 |
| Boot state | unset (what emulators report) | `orange`, `flash.locked=0`: the bootloader is open and Android's partitions are not verified |
| Hostname | deckard | localhost |
| MAC | 00:16:3e:… (Xen's OUI) | 02:16:3e:… (locally administered) |
| App seccomp | off: one filter (LXC's) | on: LXC's plus Android's app/system filter |
| SELinux | not running (see below) | unchanged |
| Build type, keys | userdebug, AOSP test keys | unchanged: that is what the image is (see "Release keys") |
| Play Integrity (SPIC 1.4.0) | NO_INTEGRITY | NO_INTEGRITY, on both phones |
| Key attestation (KeyAttestation 1.8.4) | software: AOSP software attestation root, every field `SW`, bootloader unlocked | unchanged |

The identity changes make Android honest; they do not move the Play
Integrity verdict. microG delivers integrity tokens without errors (DroidGuard
flow `pia_attest_e1`), and Google's verdict on the device is NO_INTEGRITY.

## Tells found and what happened to each

| Tell | Where it came from | Fix |
|---|---|---|
| Pixel Tablet fingerprint on `ro.build.fingerprint` and every `ro.<partition>.build.fingerprint` | `BUILD_FINGERPRINT` "spoof for GApps" in Waydroid's `device.mk` | The host renders the real fingerprint from a template in `image/deckard.prop`. Device patch 0010 removes the spoof from the next image. |
| Manufacturer "Deckard", model "Deckard arm64 only Device" on the partitions | Waydroid's product names | `ro.product.deckard.*` from the device tree's `compatible` (`jolla,jp2601`, `zinwa,q25`) |
| Board "deckard", `ro.hardware` "unknown" | Waydroid. `ro.hardware=deckard` in `deckard.prop` never took effect: init sets `ro.hardware` from the kernel command line before it reads any property file | Board and platform from the device tree. Audio, gatekeeper and memtrack HALs are now selected by `ro.hardware.<module>=deckard`. `ro.hardware` stays "unknown" until the container gets an Android boot command line (`androidboot.hardware`); that is still to do. |
| No `ro.boot.verifiedbootstate` | No Android bootloader | `orange`, which is the truth |
| Hostname "deckard" | `lxc.uts.name` | localhost, passed at `lxc-start` so existing installs get it |
| Xen MAC prefix on eth0 and the bridge | Waydroid's LXC config | Locally administered addresses. dnsmasq now starts without old leases: on the Jolla, the old MAC's lease held the single uplink address and Android was offline until it was cleared. |
| Apps ran without Android's seccomp filter | Waydroid's libselinux returns 0 from `security_getenforce()`, which Zygote read as "permissive" | Zygote keeps seccomp unless SELinux is running and permissive (frameworks/base patch 0006, already in Marathon-Deckard). Hand-deployed as an overlay `libandroid_runtime.so` on both phones until the next image; `system_server` now has 2 seccomp filters. |
| SELinux absent: no `/sys/fs/selinux`, `/proc/self/attr/current` fails, `getcon` returns "HACKED" | SELinux isn't an active LSM in either kernel, and Waydroid's image patches it out | Plan below |
| `userdebug`, `test-keys` | Image build | Plan below: user build with Marathon's release keys |
| Host paths in `/proc/mounts` (`/var/lib/deckard/...`), `/proc/self/cgroup` = `0::/.lxc`, host kernel command line in `/proc/cmdline` | LXC | Not fixed yet. Masking `/proc/cmdline` with an honest Android boot command line (`androidboot.hardware=mt6858`, `androidboot.verifiedbootstate=orange`) would also set `ro.hardware`. The mount and cgroup paths need LXC mount-namespace work. |
| Sensor vendor "Deckard" | Deckard's sensors HAL | The real part names are already shown (icm42607p, mmc5603, stk3a5x). The vendor field should name the maker (TDK InvenSense, MEMSIC, Sensortek). |
| No telephony, no NFC | No RIL or NFC HAL in the container | Honest: neither is exposed to Android yet. Wallet depends on NFC (see the matrix). |
| Not found | | No goldfish, ranchu, qemu or waydroid strings in props or `/dev`; no `ro.kernel.qemu`. The GL renderer is the real "Mali-G610 MC2 (Panfrost)". |

## microG's integrity settings

Checked through microG's settings provider, without reading any prefs or
tokens:

- SafetyNet, DroidGuard, check-in and GCM are on.
- The device profile is `auto`, which resolves to `native`: no other device's
  profile is applied.
- Hardware attestation blocking is on (`droidguard_block_hw_attestation=1`).
  That is moot while KeyMint is software-only.
- The vending companion's Play Integrity service delivered tokens to TikTok,
  Claude and SPIC.

## App compatibility

What each app checks, and what happened on the Jolla (7 December, after the
identity change). Nobody signed in on the agent's behalf; the user signs in.

| App | Needs | On the Jolla | What would fix it, within the rules |
|---|---|---|---|
| Revolut (`com.revolut.revolut` 10.158) | Promon SHIELD RASP in a protected process (`ProtectedRevolutApplication`). It looks for root, a disabled SELinux, test keys, emulators, hooks and repackaging on the device, before any Play Integrity call. Revolut has also blocked GrapheneOS sign-ins, which pass BASIC. | Blocked at launch: "The app cannot run because the environment is not secure and your data may be at risk", with a support QR code. The SDK logs the fingerprint and kernel, then throws a `TerminateException`. | SELinux enforcing, then a user build with release keys. Even then Revolut may refuse non-certified systems, as it does GrapheneOS. |
| AIB | Skipped at the user's request. Public reports say AIB rejects GrapheneOS ("Your device isn't compatible"). | Not tested | Likely the same story as Revolut |
| WhatsApp | No integrity gate. Phone-number verification by SMS or call; push through FCM. | Welcome screen; no gate seen | Needs a SIM-capable path for SMS verification on phones without telephony in Android |
| Google Wallet | DEVICE integrity (STRONG for some features, which needs a locked bootloader), plus NFC with HCE for tap-to-pay | Not installable: Play withholds it from this device (Aurora shows "v (0)", 0 B) because Android declares no NFC | An honest NFC path: the Jolla's ST21NFCD works on the host (neard, `nfc0`). Exposing it to Android (feature flag plus an NFC HAL bridged to the host) is real work. Tap-to-pay would still fail DEVICE/STRONG integrity. Passes and loyalty cards could work. |
| Claude (`com.anthropic.claude` 1.261205.13) | Sign in with Google through Credential Manager, then a Play Integrity check. The earlier 403 at sign-in matches a NO_INTEGRITY verdict: microG's record shows "Delivered encrypted integrity token" to Claude. | Launches to the Credential Manager sheet "Use your account for Claude" | Needs at least BASIC integrity, or Anthropic accepting non-certified devices |
| Beeper (`com.beeper.android` 4.68.0) | Sign in with Google or email; FCM push | Registered with microG GCM at first launch. Sign-in through Credential Manager and microG completed. A later Credential Manager request came back "no provider with the required capabilities" (likely a passkey or password request microG doesn't serve). No FCM delivery seen yet after the Android restart, which matches the stall another agent is fixing. | Push: the FCM-after-restart fix. Passkeys: a Credential Manager password/passkey provider. |
| TikTok | Play Integrity token (delivered) | Works today | |
| Signal | No Play Integrity. FCM, or its own websocket without Google services. | Not tested here | Works with microG on GrapheneOS-like systems |
| Uber | SafetyNet/Play Integrity on some flows | Not tested here | |
| Netflix | Widevine. Deckard ships Google's Widevine L3 (Marathon-Deckard `docs/widevine.md`), so SD only; L1 needs the SoC's secure video path in the TEE | Not tested here | L1 is not reachable on mainline Linux |

## SELinux: why it is off, and how to turn it on

SELinux isn't permissive in Deckard; it isn't running at all:

- Both kernels build `CONFIG_SECURITY_SELINUX=y`, but `CONFIG_LSM` leaves it out
  (`landlock,lockdown,yama,loadpin,safesetid,ipe,bpf`). The active LSMs are
  capability, landlock, yama and bpf.
- Waydroid's image hard-wires SELinux off. Its libselinux patch makes
  `security_getenforce()` return 0 and every `getcon()` return "HACKED". init
  doesn't load a policy, and Zygote skips its seapp contexts.

SELinux has one policy for the whole kernel; there are no per-container
policies (SELinux namespaces are still out-of-tree). So "Android enforcing" means
**one combined policy**: Android's sepolicy plus Marathon's host, loaded by the
host. ChromeOS ran exactly this model for ARC++ (Android in a container),
building Chrome OS's and Android's policies into one before ARC moved into a VM
(ARCVM). The steps:

1. **Kernel.** Add `selinux` to `CONFIG_LSM`, or to `lsm=` on the command line, on
   the Jolla, the Q25 and the Pi. With SELinux on and no policy loaded, the
   kernel allows everything, so this step alone changes nothing for the host.
   Test it first by booting once with the cmdline change.
2. **Policy.** Compile Android's policy from the image tree (system, vendor and
   Deckard's own), plus a small host module:
   - the host's domains: `kernel` for everything started before the load,
     plus unlabeled files on the host's ext4, made unconfined;
   - `neverallow` checks kept for Android domains.
   - deckard-containerd loads it through `/sys/fs/selinux/load` before Android
     starts. The container must not load or change the global policy.
3. **Image.** Drop Waydroid's libselinux "ignore selinux" patch and its init
   changes. Android's second-stage init then:
   - finds a loaded policy;
   - transitions to `u:r:init:s0`;
   - labels `/dev`, `/data` and the overlays from its file contexts;
   - leaves Zygote to apply seapp contexts.
   `/data` is a bind mount of the host's ext4, which stores `security.selinux`
   xattrs.
4. **Deckard policy.** New types for Deckard's surfaces:
   - the composer's Wayland socket, the bridge sockets and `/dev/host_binder`;
   - the camera and sensor services, `deckard.*` properties and overlay files.
   Iterate on `avc: denied` until boot is clean. Then check the camera, sensors,
   audio, composer, IME, notifications, media sessions and sharing. Enforce
   only after that; before that, permissive with no denials.
5. **Host safety.** A broken host module can stop the phone from booting, so the
   policy load is fail-open: deckard-containerd loads it, never systemd at
   boot. Every phone also keeps a cmdline entry without `selinux` in its boot
   menu or one-shot path.

This also turns on what SELinux enforces in Android: app sandboxing between
apps, protected system files, and binder service access checks.

## Release keys

The image is a `userdebug` build signed with AOSP's public test keys. Anyone
can sign an app with the platform key and run it as the system. Marathon's
own keys now exist, outside the tree (`~/.marathon-secrets/deckard/android-release-keys`):

- releasekey, platform, shared, media, networkstack, sdk_sandbox, bluetooth and
  nfc;
- a container certificate and an AVB payload key for each of the image's 37
  APEXes.

Marathon-Deckard #36 (a draft) signs a `user` build's target files with them.
After that, `ro.build.type=user`, `release-keys`, `ro.debuggable=0`, and adb
stays off by default. Moving installed phones from test-key to release-key
signatures needs a migration: the platform certificate changes, so
signature-permission grants and shared-UID data must be redone, or `/data`
reset.

Blocked on: the Lineage tree's SD card had ext4 directory checksum errors and
was mounted read-only. It is being checked and remounted read-write so the
image can be built.

## Hardware-backed attestation on the Jolla: feasibility

### What the hardware has

- **NFC.** ST21NFCD on I2C (`st,st21nfcd-i2c` at `i2c@11281000`, address 0x08),
  driven by mainline `st_nci`. The ST21NFCD is an NFC controller with SWP
  lines for a UICC or an external secure element; it has no secure element
  inside it (ST's ST54 family does). The device-tree node has no `ese-present`
  or `uicc-present`, so `st_nci` discovers no secure element, and `nfctool` lists none.
- **No discrete eSE in the device tree.** The SPI devices are the Goodix
  GF3956 fingerprint sensor (`spidev0.0`), the TDK ICM-42607-P IMU and the
  Hynitron touchscreen. Read from `/proc/device-tree` only; debugfs and
  `/dev/mem` were not touched.
- **TEE.** The stock `tee_a` image is MediaTek's (MTEE/GenieZone shared memory
  regions, MediaTek SIP calls), and its strings include "STRONGBOX". Secure boot
  is fused (`secure: yes` in the stock `fastboot getvar all`); the bootloader
  is unlocked.
- **Still to check.** Whether the stock vendor partition carries a StrongBox
  KeyMint HAL, and therefore a secure element on a path the device tree doesn't
  show. A streaming scan of the stock `super.img` backup was interrupted by
  the card's fsck and will be rerun.

### Options

| Option | What it needs | Verdict |
|---|---|---|
| KeyMint in the stock MediaTek TEE | The vendor's TEE driver and the KeyMint trusted application, both closed and built for Android kernels. Its RootOfTrust is fed by MediaTek's LK, which reports an unlocked device. Attestation keys are provisioned by Jolla, and chain to Google only on GMS-certified devices. | Not viable on mainline Linux without vendor sources, and it would attest "unlocked" anyway. |
| StrongBox KeyMint on an eSE: AOSP's JavaCard KeyMint applet (`external/libese/ready_se/google/keymint`, KM200/KM300) with a HAL like `hardware/nxp/keymint` | A JavaCard/GlobalPlatform secure element on the board, the card issuer's GlobalPlatform keys to install the applet, and an attestation key and certificate chain provisioned into it | No eSE is wired on the Jolla per its device tree. A UICC on SWP isn't ours to install applets on. Viable only on hardware designed with a Marathon-controlled SE. |
| GrapheneOS Auditor model | Hardware attestation whose RootOfTrust carries the OS's verified boot key, so a verifier can pin it by trust on first use | Needs one of the two above, plus a locked boot chain with Marathon's key. On MediaTek LK that means a vendor-supported user key ("yellow"), which the Jolla's bootloader isn't known to offer. |
| Honest software attestation (today) | Nothing | What Deckard does now: AOSP's software root, every field `SW`, bootloader unlocked. Truthful, and apps that need hardware attestation will refuse it. |

### Honest verified-boot reporting from Marathon's own chain

Marathon boots a signed UKI. On the Jolla the chain is MediaTek preloader,
then LK, then U-Boot/EFI, then the UKI. The pieces needed for apps to trust Marathon's key, as some trust
GrapheneOS's:

1. The boot chain verifies the UKI against Marathon's key and records the
   result. That means U-Boot's UEFI secure boot with Marathon's db key, or the
   bootloader's own verification.
2. The result, verified or not plus the key's digest, reaches a hardware
   KeyMint's RootOfTrust: `verifiedBootKey` and `verifiedBootState` yellow, the
   locked state for a user key. Only the trusted environment can attest to
   that; a value Linux writes into a property proves nothing.
3. Verifiers allowlist Marathon's key digest, as Auditor and some banks do for
   GrapheneOS.

Until a hardware KeyMint exists, Deckard reports `orange` and software
attestation. That is the truth.

## Next steps

| Step | Owner | Next action |
|---|---|---|
| Truthful identity, hostname, MAC, lease fix | Deckard | Merge Marathon-Deckard #35 after the session code runs on the Jolla. Bump Marathon-Shell's `deckard` pin through main. |
| App seccomp | Deckard | Ships in the next image (patch 0006). Overlay on both phones until then. |
| `ro.hardware` and an honest Android boot command line | Deckard | Bind an Android command line over `/proc/cmdline` in the container. |
| Release keys and user build | Deckard image | Build and sign once the SD card is read-write; test HALs on a user build; plan the key migration; merge #36. |
| SELinux | Kernel + Deckard | Kernel `CONFIG_LSM` change and a test boot. Then the combined policy, the image without the libselinux hack, and Deckard policy. |
| NFC for Android | Deckard | Scope an NFC HAL bridged to the host's `nfc0`; no feature flag until the path works. |
| Stock vendor scan for a StrongBox HAL | Attestation | Rerun the streaming scan of the stock `super.img` backup. |
| Sensor vendors | Deckard | Name the real makers in the sensors HAL. |
| Re-measure | Attestation | SPIC, KeyAttestation and Revolut after each of SELinux and release keys |
