
# AgenticOS — General-Purpose Hardware Controller

An OS-native, zero-MCP execution runtime that gives LLMs direct, low-latency control over hardware, memory, UI, audio/video, and external buses across **macOS**, **Android**, and **Linux**.

---

## Core Design Principles
- **Zero MCP / No Tool Ceiling:** No JSON-RPC serialization tax or static tool schemas. The LLM interacts via shared memory, raw OS IPC, and **JIT Code-as-Action** (compiling and loading native C/Rust/Swift on the fly).
- **Split-Brain Architecture:**
  - **Brain:** Hybrid local reflex model (MLX / LiteRT / vLLM) + frontier cloud reasoning model.
  - **Body:** Minimal native OS daemon (`Swift+C` on macOS, `C++/Rust+Zygisk` on Android, `Rust/C+eBPF` on Linux).
- **Non-LLM Kill Switch:** Hardware/kernel watchdog outside the LLM loop to halt runaway execution immediately.

---

## Target Platforms & Deepness Levels

### 1. macOS — Apple Silicon (M1 Pro 16GB — Primary Dev Target)
| Level | Layer | Unlock Method | Capabilities | Dev Status |
| :--- | :--- | :--- | :--- | :--- |
| **L1** | **Privileged Userland** *(EL0 root, SIP Off)* | `csrutil disable` + `sudo` | `task_for_pid` / `mach_vm_read/write` (cross-process RAM), `AXUIElement` UI tree, zero-copy `IOSurface`, `CGEvent` HID, `IOKit`/SMC, in-process `dlopen` JIT, `dtrace`. | **Active (Start Here)** |
| **L2** | **Kernel Space** *(EL1 XNU)* | `bputil` Permissive Security | Custom XNU / Kexts, MACF syscall interception/modification, raw packet hooks, virtual HID/USB devices. | Phase 2 |
| **L3** | **Bare-Metal Hypervisor** *(EL2)* | `m1n1` custom Mach-O boot | Trap/rewrite raw MMIO hardware registers, GPU/ANE command buffers, PMGR clocks underneath macOS. | Research |
| **L4** | **External Silicon & Analog** | USB4 / Thunderbolt / PCIe | Direct FPGA gateware synthesis (Verilog), JTAG/SWD chip debugging, SDR radio, ESP32/robotics serial/SPI. | Parallel Hardware |

---

### 2. Android — Latest / Beta (Real Phone + AVD Emulator)
| Level | Layer | Unlock Method | Capabilities | Dev Status |
| :--- | :--- | :--- | :--- | :--- |
| **L1–L2** | **Sandbox & ADB Bridge** *(EL0)* | `AccessibilityService` + Shizuku | `AppFunctions`, UI tree, `MediaProjection`, `VirtualDeviceManager` background displays, `dumpsys`/`cmd`. | Baseline |
| **L3** | **Root Userspace Daemon** *(EL0 uid=0)* | `adb root` (AVD) / Magisk / KernelSU | Native `llmd` daemon, `/dev/uinput` hardware touch/keys, `/proc/<pid>/mem`, `iptables`/`nftables`, direct app DBs. | **Active (AVD Start)** |
| **L4** | **Runtime OS & Kernel Injection** *(EL0+EL1)* | **Zygisk + LSPlant/Dobby + eBPF** | Live `system_server` hooks, in-process app method/TLS hooks, `FLAG_SECURE` bypass, live syscall tracing. | **Primary Target** |
| **L5–L6** | **Custom GKI Kernel & AOSP Fork** | Custom `boot.img` / AOSP source | Kernel `/dev/llmd_ctl`, sensor/GPS spoofing, patched `SurfaceFlinger` (`dmabuf`) & `InputFlinger` baked into OS. | Phase 2 (AVD `-kernel`) |
| **L7–L8** | **Hypervisor & TrustZone** *(EL2/EL3)* | pKVM / Engineering Dev Boards | Stage-2 kernel memory guard, baseband/modem DSP, StrongBox (locked on retail phones). | Hardware Floor |

---

### 3. Linux — Latest Kernel (6.12+ / 6.18+ on Cloud VPS)
*Cloud VPS serves as our unrestricted bare-kernel testbed for syscall hooks, network/packet manipulation, and remote headless orchestration.*

| Level | Layer | Unlock Method | Capabilities | Dev Status |
| :--- | :--- | :--- | :--- | :--- |
| **L1** | **Root Userspace & Raw Devices** *(Ring 3)* | `root` (`CAP_SYS_ADMIN`, `CAP_SYS_PTRACE`) | `process_vm_readv/writev` (cross-process RAM), `/dev/uinput`, `ptrace`, `io_uring` zero-copy I/O, Wayland/X11/DRM framebuffer grab, `systemd` control. | **Active (VPS Start)** |
| **L2** | **Dynamic Kernel Programmability** *(Ring 0 — eBPF)* | `BPF_PROG_TYPE_LSM` + `kprobes` + `XDP` | Live syscall interception & blocking (`LSM` hooks), wire-speed packet rewriting (`XDP`/`tc`), ring-buffer telemetry without rebooting. | **Primary VPS Target** |
| **L3** | **Custom Kernel / Loadable Modules** *(Ring 0)* | Custom Kernel Build / `.ko` LKM | Direct `sys_call_table` / `ftrace` live patching, custom char devices (`/dev/llmd`), virtual block/net/HID drivers, scheduler overrides. | Phase 2 |
| **L4** | **Hypervisor / Nested Virt** *(VMX / SVM / EL2)* | KVM + QEMU / Firecracker | MicroVM snapshots (<100ms), hypervisor-level memory introspection, hardware passthrough testing. | Sandboxing |

---

## Development Roadmap
1. **Track 1 — macOS M1 Pro (`macos-host/`):** Level 1 Swift+C native daemon (`KillSwitch`, `AXUIElement` + `CGEvent`, `IOKit`, `task_for_pid`, in-process `.dylib` JIT).
2. **Track 2 — Linux Cloud VPS (`linux-vps/`):** Level 1–2 Rust/C daemon + eBPF (`LSM` + `kprobes` + `process_vm_writev` + `io_uring`) over WireGuard/TLS.
3. **Track 3 — Android Emulator → Phone (`android-body/`):** Level 3–4 C++ `llmd` daemon + Zygisk + eBPF on `-writable-system` AVD, then deploy to physical phone via KernelSU.
EOF
