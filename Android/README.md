# AgenticOS — Android Body (`L3–L5` Native Runtime)

Native C/C++ low-level hardware & OS runtime for Android, targeting **AVD Emulator (`L3–L5`)** first and physical Android devices via **KernelSU (`L3–L4`)** second.

## Target Levels
- **L3 — Root Userspace Daemon (`llmd`, `uid=0`):**
  - Pure C/C++ `epoll` daemon using the same 16-byte binary IPC + lock-free `mmap` seqlock ABI as `macos-host`.
  - Direct `/dev/uinput` hardware touch/swipe/key injection (zero ADB shell lag).
  - Direct `/proc/<pid>/maps` + `/proc/<pid>/mem` (and `process_vm_readv`/`writev`) cross-process memory inspection and patching.
  - Native `/proc` + `/sys/class/thermal` + battery/GPU telemetry token stream.
- **L4 — Runtime OS & Kernel Injection (`Zygisk + LSPlant/Dobby + eBPF`):**
  - Inject `libllm_agent.so` at `Zygote` fork for live `system_server` hooks, in-process app method inspection, `FLAG_SECURE` bypass, and live eBPF syscall tracing.
- **L5 — Custom GKI Kernel (AVD `-kernel` fast path):**
  - Custom `/dev/llmd_ctl` char device and kernel-level sensor/display/input hooks.

## Emulator Fast Path (Zero Brick Risk)
Always use an **AOSP / Google APIs** system image (not Google Play):
```bash
emulator -avd AgenticOS_AVD -writable-system -no-snapshot-load
adb root
adb shell setenforce 0
```

## Structure
- `include/llmd_abi.h` — Shared binary IPC & lock-free `mmap` state ABI (wire-compatible with `macos-host`).
- `src/` — Native C/C++ `llmd` daemon, `/dev/uinput` touch/key injector, `/proc/mem` bridge, and NDK `Makefile` / `Android.bp` (next build step).
