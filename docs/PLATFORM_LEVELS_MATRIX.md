# AgenticOS — Unified Platform Levels Matrix (`L0` → `L7`)

This document defines the canonical **Privilege, Hardware-Access, and Risk Taxonomy (`L0` through `L7`)** across all three AgenticOS target platforms: **macOS (Apple Silicon)**, **Android (ARM64)**, and **Linux (`7.4-rc6` Cloud / Bare-Metal)**.

Each platform also has its own deep-dive specification:
- **macOS:** [`macos-host/LEVELS.md`](../macos-host/LEVELS.md)
- **Android:** [`Android/LEVELS.md`](../Android/LEVELS.md)
- **Linux:** [`linux-vps/LEVELS.md`](../linux-vps/LEVELS.md)

---

## Cross-Platform Level Comparison (`L0` → `L7`)

| Level | Architectural Layer | CPU Privilege | macOS (Apple Silicon) | Android (ARM64) | Linux (`7.4-rc6` x86_64 / ARM64) | Hardware / Brick Risk |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **L0** | **Sandboxed / Standard Userland** | `EL0` / `Ring 3` (restricted) | App Sandbox, `AppIntents`, `FoundationModels`, `NSAppleScript` (user-consented) | Standard APK, `AccessibilityService`, `MediaProjection`, `NotificationListener` | Unprivileged user process, standard POSIX syscalls, Wayland/X11 client | **Zero** |
| **L1** | **Privileged Userland (Host Control)** | `EL0` / `Ring 3` (elevated) | **AgenticOS Active Target:** `agenticd` (SIP ON: `AXUIElement`, `CGEvent`, `ScreenCaptureKit`+Vision, `IOSurface`, `arm64` JIT; SIP OFF+`sudo`: foreign `mach_vm_read/write`) | `ADB` (`uid=2000` `shell`) / **Shizuku** (`Binder` system APIs, `input`, `uiautomator`, `screencap` without root) | `uid=0` / `CAP_SYS_ADMIN` / `CAP_SYS_PTRACE`: `io_uring`, `process_vm_readv/writev`, `/dev/uinput`, `/dev/fb0` / DRM, raw sockets | **Zero** (software/data only) |
| **L2** | **OS Extensions & Sandboxed System Services** | `EL0` / `Ring 3` (system-signed / privileged IPC) | `EndpointSecurity`, `DriverKit` (DEXT), `NetworkExtension`, `LaunchDaemon` (`root`) | Privileged System App (`/system/priv-app`), Device Owner (MDM), hidden `@SystemApi` | `systemd` root daemons, `seccomp-unotify`, `FUSE`, `netlink`, `auditd`, `userfaultfd` | **Very Low** |
| **L3** | **Root Native Runtime & Kernel-Adjacent Telemetry** | `EL0` (`uid=0`) + kernel-verified bytecode | `dtrace` / `kdebug` (SIP OFF), `task_for_pid` + `mach_vm_*` across all processes | **AgenticOS Phone & AVD Target:** Native C/C++ `llmd` (`uid=0`), `/dev/uinput`, `/proc/<pid>/mem`, `/sys/class/thermal`, `epoll` + `mmap` seqlock | **AgenticOS Cloud Target:** **eBPF** (`BPF_PROG_TYPE_LSM`, `XDP`, `kprobes`, `fentry/fexit`, `ringbuf`) — verifier-safe in-kernel execution | **Low** (recoverable) |
| **L4** | **Runtime OS / Framework & Kernel Module Injection** | `EL0` (system_server) → `EL1` / `Ring 0` | Third-party KEXT (deprecated on Apple Silicon; requires Reduced Security + recoveryOS) | **AgenticOS Phone & AVD Target:** **Zygisk + LSPlant/Dobby + eBPF** (`libllm_agent.so` in `Zygote`/`system_server`, `FLAG_SECURE` bypass, ART/JNI hooks) | **AgenticOS Cloud Target:** **Loadable Kernel Modules (`.ko`)** — custom `/dev/gphc` char dev, VFS/netfilter/scheduler hooks, direct physical page access | **Medium** (panic/bootloop on physical device; **Zero** on VPS/AVD) |
| **L5** | **Custom OS Kernel** | `EL1` / `Ring 0` (Full Supervisor) | Custom XNU build / Apple **Kernel Research Kernel (KRK)**, `arm64e` PAC/PPL research | **AgenticOS AVD Target:** Custom **GKI Kernel** (`emulator -kernel`), custom `/dev/llmd_ctl`, kernel-level input/display/sensor hooks | **AgenticOS Cloud Target:** Custom compiled **Linux `7.4-rc6`** kernel (custom syscalls, modified scheduler/mm/network stack) | **High** on physical; **Zero** on AVD / Cloud VPS |
| **L6** | **Hypervisor, Bootloader & Secure World** | `EL2` (Hypervisor) & `EL3` (Secure Monitor) / `Ring -1` to `-3` | `Hypervisor.framework` (`EL2`), `m1n1` bare-metal bootloader (Asahi), `iBoot`, **Secure Enclave (SEP)** | **pKVM / Gunyah (`EL2`)**, **TrustZone / TEE (`EL3` / `S-EL1`)**, `Fastboot` / `ABL` bootloader | **KVM / Xen / custom Type-1 Hypervisor (`Ring -1`)**, **UEFI / ACPI / SMM (`Ring -2`)**, **BMC / Intel ME / AMD PSP (`Ring -3`)** | **Very High** (hard-brick risk on locked hardware) |
| **L7** | **Bare Silicon, Co-Processors & Physical Bus** | Hardware / Analog / RF / Gate-Level | Apple Silicon AMX/ANE/ISP/DCP co-processors; **USB4/Thunderbolt** outward to FPGAs, JTAG, SDR | Cellular **Baseband / Modem** (Hexagon DSP), ISP/NPU DSP, PMIC, USB-C OTG to external MCUs/FPGAs | **Direct PCIe / VFIO / DMA**, **FPGA (Verilog/SystemVerilog)**, **JTAG/SWD**, **SDR (RF spectrum)**, SPI/I2C/UART/PWM physical actuation | **Physical / Electrical** (requires lab hardware & safety) |

---

## AgenticOS Active Deployment Strategy

| Platform | Active Target Levels | Why |
| :--- | :--- | :--- |
| **macOS (`macos-host/`)** | **L0 + L1** (SIP ON default; SIP OFF opt-in) | Keeps daily Apple Silicon Mac 100% safe from kernel panics/DFU restores while delivering full Zero-UI app control, Neural OCR, `arm64` JIT, and Siri `AppIntents`. |
| **Android (`Android/`)** | **L3–L5** on AVD Emulator → **L3–L4** on physical phone (KernelSU) | AVD gives zero-brick-risk custom kernel & `system_server` freedom; KernelSU brings L3–L4 safely to real phones. |
| **Linux (`linux-vps/`)** | **L1 → L5** on Cloud VPS (`7.4-rc6`) → **L7** via external hardware lab | Disposable cloud VMs with 10s snapshot restore make full Ring-0 `.ko` modules, eBPF LSM/XDP, and custom kernels completely safe. |
