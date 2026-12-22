# macOS Apple Silicon Levels Specification (`L0` → `L7`)

Complete privilege, kernel, hypervisor, and silicon hierarchy for **AgenticOS on macOS (Apple Silicon — M1/M2/M3/M4, macOS 26/27)** — showing exactly why **L0 + L1** is our daily-driver sweet spot and what sits underneath down to Apple Silicon hardware.

---

## L0 — Sandboxed App & Apple Intelligence Layer (`EL0`, App Sandbox)
- **Privilege:** Standard user UID inside macOS App Sandbox (`com.apple.security.app-sandbox`).
- **Native Interfaces:**
  - **`FoundationModels` (`SystemLanguageModel`, `LanguageModelSession`, `Tool`):** Zero-setup on-device Apple Silicon LLM
  - **`AppIntents` & `AppShortcutsProvider`:** Native system Siri, Shortcuts, and Spotlight integration (`AgenticIntents.swift`)
  - **`SpeechAnalyzer` / `SpeechTranscriber` + `AVSpeechSynthesisVoice`:** On-device Neural STT and Siri Premium/Enhanced TTS
  - **`NSWorkspace`, `NSPasteboard`, `CoreServices` Spotlight (`MDQuery`):** Sandboxed/user-scoped OS services
- **Capabilities:** Voice/Siri HUD, on-device reasoning, Spotlight search, and user-consented automation.
- **Limitations:** Cannot inspect other apps' UI trees, cannot synthesize global HID input, cannot read arbitrary process memory or compile/load native JIT code freely.
- **Risk:** **Zero.**

## L1 — Privileged Userland (`EL0`, Unsandboxed Host Daemon) — *AgenticOS Active Target (Implemented & Verified)*
- **Privilege:** Unsandboxed native C11 daemon (`agenticd`, `uid=user` or `sudo`), with two clean operating modes:
  - **L1 Standard Mode (SIP ON — Daily-Driver Safe):**
    - Lock-free `<stdatomic.h>` `mmap` seqlock telemetry (`/tmp/agenticos_state.mmap`) + 16-byte binary `AF_UNIX` IPC (`/tmp/agenticos.sock`)
    - **Zero-UI Background App Control:** `AXUIElementPerformAction(kAXPressAction)` (`OP_AX_PRESS`), `AXUIElementSetAttributeValue(kAXValueAttribute)` (`OP_AX_SET_VAL`), `NSWorkspace.OpenConfiguration` (`activates=false, hides=true`), and native `NSAppleScript` Apple Events
    - **Zero-Copy Neural Vision:** `ScreenCaptureKit` (`SCScreenshotManager.captureSampleBuffer`) → GPU `IOSurface`/`CVPixelBuffer` → Apple Neural Engine `Vision` (`VNRecognizeTextRequest`) returning on-screen text with `(x, y)` coordinates
    - **Hardware-Speed HID Fallback:** `CGEvent` mouse/keyboard synthesis + `CGWindowListCopyWindowInfo`
    - **Native `arm64` JIT Code-as-Action:** `clang -O2 -shared -fPIC -arch arm64` + `dlopen`/`dlsym` (~80ms compile, 1–12µs exec)
    - **Mach/IOKit Telemetry:** Live CPU, VM, process count, battery, chip, SIP, and Accessibility status
  - **L1 Deep Research Mode (SIP OFF + `sudo` — Opt-In):**
    - **`task_for_pid` + `mach_vm_read_overwrite` / `mach_vm_write` / `mach_vm_region_recurse`:** Full cross-process RAM inspection and hot-patching across foreign PIDs
    - **`dtrace` / `kdebug`:** Live kernel/syscall tracing without modifying XNU
- **Capabilities:** ~90% of total desktop hardware & OS control with **zero kernel panic or brick risk**.
- **Risk:** **Zero physical risk** (software/data only).

## L2 — System Extensions, `EndpointSecurity` & `DriverKit` (`EL0`, System-Signed Daemons)
- **Privilege:** Root `LaunchDaemon` (`/Library/LaunchDaemons`) + Apple-entitled System Extensions running in isolated userspace.
- **Native Interfaces:**
  - **`EndpointSecurity.framework` (`es_new_client`):** Real-time AUTH/NOTIFY interception of every process `exec`, `fork`, `open`, `mmap`, and `signal` system-wide (macOS's official replacement for kernel `MACF` hooks)
  - **`DriverKit` (`.dext`):** Userspace USB, HID, PCI, Audio, and Network drivers (e.g., virtual HID devices via `IOUserHIDEventService`)
  - **`NetworkExtension` (`NEFilterDataProvider` / `NEPacketTunnelProvider`):** System-wide packet inspection and routing
- **Capabilities:** Enterprise-grade system-wide syscall/file/network authorization and custom virtual hardware drivers without touching `EL1`.
- **Limitations:** Requires Apple Developer ID + Apple-approved restricted entitlements (or SIP disabled for local development).
- **Risk:** **Very Low.**

## L3 — Root Dynamic Instrumentation & Kernel-Adjacent Tracing (`EL0` `uid=0`, SIP/AMFI Off)
- **Privilege:** `sudo` with SIP disabled (`csrutil disable`) and optionally AMFI/Library Validation relaxed (`nvram boot-args`).
- **Native Interfaces:**
  - **`dtrace` & `kdebug`:** Live DTrace probes across XNU syscalls, Mach traps, and user binaries
  - **`DYLD_INSERT_LIBRARIES` / `task_for_pid` + `mach_vm_allocate` + `thread_create_running`:** Direct native `.dylib` injection into running macOS apps (in-process Objective-C/Swift method swizzling via `objc_msgSend` / `fishhook` / `Dobby`)
  - **`IOKit` UserClients (`IOServiceOpen` / `IOConnectCallMethod`):** Direct communication with GPU (`AGXAccelerator`), ANE (`H11ANEIn`), SMC, and HID kernel drivers
- **Capabilities:** Full in-process instrumentation of any macOS app and direct IOKit driver interaction.
- **Risk:** **Low-to-Medium** (app crashes or system instability if misused; OS remains recoverable).

## L4 — Kernel Extensions (`KEXT`, `EL1` Supervisor Mode)
- **Privilege:** Full ARM64 `EL1` inside the XNU kernel address space.
- **Native Interfaces:**
  - Legacy `IOKit` C++ KEXTs, `MACF` (Mandatory Access Control Framework) policies, `kauth`, `KPI` (Kernel Programming Interfaces)
- **Limitations on Apple Silicon:** Deprecated by Apple. Loading unsigned/third-party KEXTs requires booting into **recoveryOS → Startup Security Utility → Reduced Security**, enabling KEXT management, rebuilding the Auxiliary Kernel Collection (`kmutil`), and rebooting.
- **Risk:** **High** (buggy KEXT = instant kernel panic / boot loop; we intentionally do NOT run KEXTs on a daily-driver Mac).

## L5 — Custom XNU Kernel & Apple Kernel Research Kernel (`KRK`, `EL1`)
- **Privilege:** Full control of the XNU Mach + BSD + IOKit kernel binary (`kernelcache`), including `arm64e` Pointer Authentication (PAC) and Page Protection Layer (PPL) research.
- **Native Interfaces:**
  - Building open-source **Apple XNU** (`apple-oss-distributions/xnu`) or booting Apple's **Kernel Development Kit (KDK)** / **Kernel Research Kernel** (`bputil` + `kmutil` in Permissive Security mode)
  - Direct Mach IPC internals, custom BSD syscalls, IOKit driver modifications, kernel debugger (`kdp` / `lldb` over Ethernet/USB)
- **Capabilities:** Complete kernel-level OS research and custom XNU primitives.
- **Risk:** **High** on a daily-driver Mac (can require Apple Configurator DFU restore from a second Mac).

## L6 — Hypervisor (`EL2`), Bare-Metal Bootloader (`m1n1`) & Secure Enclave (`SEP`)
- **Privilege:** `EL2` Hypervisor mode, pre-XNU boot chain, and isolated security co-processor.
- **Native Interfaces:**
  - **`Hypervisor.framework` (`EL2`):** Native hardware-accelerated ARM64 VMs on Apple Silicon (e.g., running our Linux `7.4-rc6` L5 kernel locally inside a lightweight native Swift/C VM!)
  - **`m1n1` (Asahi Linux Bootloader/Hypervisor, `EL2`):** Boots bare-metal ARM64 code or Linux directly on Apple Silicon with a live `EL2` hypervisor proxy capable of tracing macOS XNU itself
  - **`iBoot` (LLB / iBoot2) & Secure Enclave Processor (`SEP`):** Cryptographically signed Apple boot chain (`Secure Boot`), hardware AES/Keychain engine, Touch ID, and `SPTM` (Secure Page Table Monitor)
- **Capabilities:** Running custom OSes/kernels natively on Apple Silicon via `Hypervisor.framework` (safe) or bare-metal `m1n1` (advanced).
- **Risk:** **Zero** via `Hypervisor.framework`; **Very High** for bare-metal boot/firmware tampering (`SEP` is hardware-fused and immutable).

## L7 — Apple Silicon Co-Processors & External Thunderbolt/USB4 Hardware Bus
- **Privilege:** Dedicated SoC silicon engines and external physical hardware interfaces.
- **Native Interfaces:**
  - **On-Die Apple Silicon Engines:** **ANE** (Apple Neural Engine), **AMX** (Apple Matrix Coprocessor), **Metal GPU** (unified memory compute shaders), **DCP** (Display Coprocessor), **ISP** (Image Signal Processor), **SMC** (System Management Controller)
  - **External Bus (Thunderbolt 4 / USB4):** Outward high-bandwidth PCIe tunneling & USB interfaces to **FPGAs (Verilog/SystemVerilog)**, **JTAG/SWD** debuggers, **SDR** radio transceivers, and embedded robotics/microcontrollers
- **Capabilities:** Maximum unified-memory AI/compute throughput on Apple Silicon plus physical-world hardware experimentation without risking the Mac's internal OS.
- **Risk:** **Zero** for Metal/ANE compute; **Physical / Electrical** precautions for external hardware lab gear.
