# AgenticOS / GPHC — Vision, Philosophy & Architecture

## 1. Core Philosophy & Founder Thinking

AgenticOS (**GPHC — General-Purpose Hardware Controller for LLMs**) is built around a single, uncompromising premise: **modern LLMs should not be trapped behind slow, artificial tool wrappers.**

### Why We Are Building This
1. **No Artificial Ceiling (Zero MCP / Zero Static Tool Schemas):**
   Traditional agent frameworks force an LLM to talk through JSON-RPC, Base64 screenshots, and a tiny pre-approved list of rigid tools. That adds massive serialization overhead and caps what the model can ever do. AgenticOS replaces that entire layer with **zero-copy shared memory (`mmap`, `IOSurface`, `dmabuf`), raw binary OS IPC, and JIT Code-as-Action** — letting the LLM emit native C/Rust/Swift, compile it in ~120ms, and execute it directly in-process in microseconds.
2. **Unrestricted Research Mindset:**
   The long-term research goal is open-ended exploration of AI-hardware autonomy: giving intelligence direct, transparent access to operating systems today, and eventually downward to raw binary states (`1`s and `0`s), electrical signals, FPGAs, RF waves, and physical experimentation.
3. **True Native Quality — Zero Python, Zero Shortcuts:**
   Every core daemon, collector, actuator, and test harness is written in pure native systems languages (**C11 / C++ / Rust / Swift**), compiled cleanly with `-O2 -Wall -Wextra -Werror`, with zero scripting runtime bloat and zero fake print-only stubs.

---

## 2. Strategic Platform & Risk Split

Rather than risking a daily-driver laptop on unstable kernel experiments, AgenticOS splits its depth across three platforms based on hardware safety and recoverability:

| Platform | Target Depth | Why This Level? | Hardware Risk |
| :--- | :--- | :--- | :--- |
| **macOS (Apple Silicon M1)** (`macos-host/`) | **Level 1 (`L1` — Privileged Userland, EL0)** | With SIP disabled + `sudo`, L1 already delivers ~90% of desktop power: cross-process RAM (`mach_vm_read/write`), full UI tree (`AXUIElement`), hardware-speed HID (`CGEvent`), zero-copy `IOSurface`, `IOKit` telemetry, `dtrace`, and native `arm64` `.dylib` JIT. Keeps your daily Mac safe from kernel panics, boot loops, and DFU restores. | **Zero physical risk** (software/data only) |
| **Android (AVD Emulator → Physical Phone)** (`Android/`) | **Level 3–5 (`L3–L5` on AVD) → `L3–L4` on Phone** | AVD with `-writable-system`, `adb root`, and `-kernel` lets us safely build a native C/C++ `llmd` root daemon (`/dev/uinput`, `/proc/<pid>/mem`), Zygisk + LSPlant/Dobby + eBPF runtime hooks (`system_server`, TLS, `FLAG_SECURE`), and custom GKI kernels with zero brick risk before deploying L3–L4 via KernelSU to a real phone. | **Zero on AVD**; low on phone at L3–L4 |
| **Linux Cloud VPS (Linux `7.4-rc6` Beta)** (`linux-vps/`) | **Level 1 → Level 3 (Full Ring-0 Kernel)** | Disposable cloud VM with 10-second snapshot restores — the ideal unrestricted testbed for raw `io_uring`, `process_vm_readv/writev`, `BPF_PROG_TYPE_LSM` syscall interception, `XDP` wire-speed packet rewriting, and custom Linux `7.4-rc6` loadable kernel modules (`.ko`). | **Zero local hardware risk** |
| **Future Hardware Bus** | **Level 4 (External Silicon & Analog)** | USB4/Thunderbolt outward to FPGAs (Verilog synthesis), JTAG/SWD silicon debugging, SDR radio waves, and microcontroller SPI/I2C/PWM control. | Electrical/physical precautions required |

---

## 3. Unified Architecture (Split-Brain + Zero-Copy Bus)

```
┌─────────────────────────────────────────────────────────────┐
│  BRAIN (Local Reflex LLM 4B–8B  +  Frontier Reasoning LLM)  │
└───────────────▲───────────────────────────────┬─────────────┘
                │ Zero-Copy mmap Seqlock        │ 16-Byte Binary IPC
                │ (Sub-microsecond State Read)  │ (Zero JSON-RPC / Zero MCP)
┌───────────────┴───────────────────────────────▼─────────────┐
│  BODY — Native OS Daemon (C11 / C++ / Rust)                 │
│  • macOS (`macos-host/`): kqueue + Mach VM + IOKit + AX/HID │
│    + IOSurface + arm64 clang/dlopen JIT                     │
│  • Android (`Android/`): epoll + /dev/uinput + /proc/mem +  │
│    Zygisk/eBPF hooks                                        │
│  • Linux (`linux-vps/`): io_uring + eBPF LSM/XDP + LKM      │
└─────────────────────────────────────────────────────────────┘
```

### Execution Loop: Observe → Act → Verify
1. **Observe:** Read the lock-free `mmap` token stream + semantic UI tree (`AXUIElement` / `AccessibilityNodeInfo`) or process memory map in microseconds without taking slow screenshots.
2. **Act:** Dispatch an atomic binary opcode (`OP_HID_MOUSE`, `OP_HID_KEY`, `OP_MEM_WRITE`) or send raw native C code via `OP_JIT_EXEC` to compile and execute on the fly.
3. **Verify:** Re-read the `mmap` state diff or UI/memory state immediately to confirm the action took effect.

---

## 4. Current Implementation Status
- **`macos-host/` (Level 1 — Complete Foundation):** Pure C11 `agenticd` (57 KB), `agenticctl` (34 KB), `test_l1_native` (58 KB). Verified live on Apple M1 (`MacBookPro17,1`).
- **`Android/` (Level 3–4 — Initialized):** Unified binary ABI (`include/llmd_abi.h`) and AVD fast-path architecture ready for native NDK C/C++ `llmd` build.
- **`linux-vps/` (Level 1–3 — Next):** Linux `7.4-rc6` mainline beta target (`io_uring`, eBPF `LSM`/`XDP`, `.ko` kernel module).
