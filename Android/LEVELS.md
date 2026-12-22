# Android Levels Specification (`L0` → `L7`)

Complete privilege, kernel, and hardware hierarchy for **AgenticOS on Android (ARM64)** — from standard Play-compatible apps all the way down to custom GKI kernels, TrustZone/pKVM, baseband DSPs, and external silicon.

---

## L0 — Standard Unprivileged App (`EL0`, App Sandbox)
- **Privilege:** Normal Android UID (`u0_a*`), strict SELinux `untrusted_app` domain.
- **Native Interfaces:**
  - `AccessibilityService` (`AccessibilityNodeInfo` tree inspection, `performAction`, `dispatchGesture`)
  - `MediaProjection` (user-consented screen capture — blocked by `FLAG_SECURE`)
  - `NotificationListenerService`, `AppActions` / `Intent` system, `VoiceInteractionService`
  - Android NNAPI / LiteRT / Gemini Nano (on-device model inference)
- **Capabilities:** Basic UI automation and screen reading on cooperating apps.
- **Limitations:** Cannot read `FLAG_SECURE` screens (banking/DRM), cannot inspect process memory, cannot inject low-level HID input when Accessibility is blocked, subject to OS background kills.
- **Risk:** **Zero.**

## L1 — ADB / Shizuku Shell Privilege (`EL0`, `uid=2000` `shell`)
- **Privilege:** ADB debugging bridge (`adbd`) or **Shizuku** (binder proxy running as `uid=2000` without root).
- **Native Interfaces:**
  - Direct Binder transactions to hidden `system_server` services (`IActivityManager`, `IWindowManager`, `IPackageManager`, `IInputManager`)
  - `uiautomator`, `screencap`, `input tap/swipe/keyevent`, `dumpsys`, `am` / `pm`
- **Capabilities:** Much faster and deeper control than L0 without unlocking the bootloader or rooting the phone.
- **Limitations:** Still constrained by `shell` SELinux policy; no `/dev/uinput`, no `/proc/<pid>/mem`, no kernel hooks.
- **Risk:** **Zero** (resets on reboot unless wireless ADB/Shizuku restarts).

## L2 — Privileged System App & Device Owner (`EL0`, `priv-app` / `MDM`)
- **Privilege:** APK installed in `/system/priv-app` or `/product/priv-app`, or provisioned as **Device Owner (`DevicePolicyManager`)**.
- **Native Interfaces:**
  - Signature/privileged permissions (`INJECT_EVENTS`, `READ_FRAME_BUFFER`, `CAPTURE_VIDEO_OUTPUT`, `MANAGE_USERS`)
  - Hidden `@SystemApi` framework calls
- **Capabilities:** Silent app installation/removal, persistent background execution, enterprise kiosk/automation control.
- **Limitations:** Requires system partition write (AVD `-writable-system` or custom ROM) or factory-reset Device Owner provisioning.
- **Risk:** **Very Low.**

## L3 — Root Userspace Native Daemon (`llmd`, `EL0`, `uid=0`) — *AgenticOS Active Target (AVD + KernelSU Phone)*
- **Privilege:** Full Linux root (`uid=0`) + permissive/custom SELinux context (via `adb root` on AVD or **KernelSU / Magisk** on physical phone).
- **Native Interfaces (Zero-Python C/C++):**
  - `epoll` event loop + 16-byte binary `AF_UNIX` IPC + lock-free `<stdatomic.h>` `mmap` seqlock (`include/llmd_abi.h`)
  - **`/dev/uinput`:** Kernel-level virtual touchscreen, stylus, and keyboard injection (sub-millisecond latency, indistinguishable from hardware touch)
  - **`/proc/<pid>/maps`, `/proc/<pid>/mem`, `process_vm_readv`/`writev`:** Direct cross-process memory reading and patching
  - **`SurfaceFlinger` / `GraphicBuffer` / `dmabuf`:** Zero-copy framebuffer capture
  - **`/proc`, `/sys/class/thermal`, `/sys/class/power_supply`, `/sys/class/kgsl`:** Real-time SoC thermal, CPU/GPU frequency, battery, and memory telemetry
  - Native `arm64` JIT (`clang`/`dlopen` or NDK compiler) for Code-as-Action
- **Capabilities:** Full hardware-speed input, direct RAM inspection, live telemetry, and zero-overhead binary IPC.
- **Risk:** **Zero on AVD; Low on physical phone (KernelSU).**

## L4 — Runtime OS, ART/Zygote & eBPF Injection (`EL0` `system_server` + Kernel-Verified eBPF) — *AgenticOS Active Target (AVD + KernelSU Phone)*
- **Privilege:** `uid=0` + `Zygisk` (or KernelSU `ZygiskNext`) + `CAP_BPF` / `CAP_PERFMON`.
- **Native Interfaces:**
  - **Zygisk + LSPlant / Dobby / Frida-style native inline hooking:** Inject `libllm_agent.so` into `Zygote` fork so it lives inside `system_server` and target app processes
  - **Live ART / JNI / Binder Interception:** Call app internals directly without UI, bypass `FLAG_SECURE`, inspect/modify live UI views (`ViewRootImpl`), hook TLS/HTTP cleanly in-process
  - **Android eBPF (`libbpf`):** Attach `kprobes`, `tracepoints`, and `LSM` hooks on GKI 5.10+/6.x kernels for zero-overhead syscall, file, and network observability
- **Capabilities:** True **Zero-UI app control** on Android — invoking app logic and reading state directly in-process without simulating taps.
- **Risk:** **Zero on AVD; Low-to-Medium on physical phone** (bad `system_server` hook causes soft-reboot, recoverable by disabling module).

## L5 — Custom GKI Kernel & Loadable Kernel Modules (`EL1`, Ring 0) — *AgenticOS Active Target (AVD `-kernel` Fast Path)*
- **Privilege:** Full ARM64 `EL1` supervisor mode (Android Generic Kernel Image — GKI 6.x).
- **Native Interfaces:**
  - Custom kernel build booted on AVD via `emulator -avd AgenticOS_AVD -kernel ./Image`
  - Custom character device `/dev/llmd_ctl` + `ioctl` / `mmap` ring buffer directly between kernel space and the LLM Brain
  - Kernel-level input (`evdev` interception/synthesis), display (`DRM/KMS` framebuffer tap), sensor spoofing/fusion, custom `LSM` security hooks, and `KernelSU`-style in-kernel root/stealth primitives
- **Capabilities:** Complete control over every syscall, memory page, hardware interrupt, and peripheral driver on the Android OS.
- **Risk:** **Zero on AVD**; **High on physical phone** (kernel panic/bootloop; requires unlocked bootloader & `fastboot` recovery).

## L6 — Hypervisor (`EL2`), Secure World / TrustZone (`EL3` / `S-EL1`) & Bootloader
- **Privilege:** Higher than the Android kernel (`EL2` Hypervisor, `EL3` Secure Monitor, `S-EL0`/`S-EL1` Trusted OS).
- **Native Interfaces:**
  - **pKVM (Protected KVM) / Gunyah (`EL2`):** Hardware-isolated microVMs (Android Virtualization Framework — AVF) running alongside or beneath Android
  - **TrustZone / TEE (`EL3` / `S-EL1`, QSEE / Trusty / OP-TEE):** Hardware Keystore/StrongBox, Gatekeeper, Widevine L1 DRM, biometric templates
  - **Bootloader (`ABL` / `LK` / `U-Boot`):** Verified Boot (`AVB 2.0`), partition table, early hardware bring-up
- **Capabilities:** Hypervisor-level memory introspection of the entire Android OS (invisible to `EL1`), isolated secure enclaves for AI agent keys/policies.
- **Limitations:** Locked by OEM fused cryptographic root-of-trust on retail phones; researchable on QEMU/AVD/dev boards (e.g., Pixel AVF/pKVM, Open-Q, Raspberry Pi/ARM FVP).
- **Risk:** **Very High** (hard-brick risk if flashing unsigned bootloaders on locked retail hardware).

## L7 — Bare Silicon, Baseband Modem & External Hardware Bus
- **Privilege:** Independent SoC co-processors and raw physical electrical/RF interfaces.
- **Native Interfaces:**
  - **Cellular Baseband / Modem (e.g., Qualcomm Hexagon DSP):** Independent RTOS managing 4G/5G/NR radio stacks, SIM/eSIM, AT/QMI/DIAG interfaces
  - **SoC Co-Processors:** NPU/HTP (Hexagon Tensor Processor), ISP (Camera pipeline), Audio DSP (always-on wake word), PMIC (power rails)
  - **External Bus (USB-C OTG / UART / JTAG / SWD):** Bridging Android outward to microcontrollers, FPGAs, logic analyzers, and Software-Defined Radios (SDR)
- **Capabilities:** Direct silicon-level telemetry, custom NPU kernels, and physical-world robotics/RF actuation.
- **Risk:** **Physical / Regulatory** (RF transmission laws, electrical hardware safety).
