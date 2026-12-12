cat << 'EOF' > research/ARCHITECTURE_NOTES.md
# AgenticOS — Deep Systems Research Notes

## 1. Why Direct Control Replaces MCP
1. **Zero Serialization Tax:** No JSON-RPC or Base64 encoding of screen frames, memory dumps, or sensor structs. Use `mmap` ring buffers, `IOSurface` (macOS), `dmabuf` (Android), and `io_uring` / `BPF_MAP_TYPE_RINGBUF` (Linux).
2. **Unbounded Action Space (JIT Code-as-Action):** Instead of fixed schemas, the LLM emits raw C/Rust/Swift snippets compiled and `dlopen`ed inside the privileged host process in ~100–300ms.
3. **Semantic + Memory Access:** Read structured UI trees (`AXUIElement` / `AccessibilityNodeInfo`) or inspect/patch target process RAM directly (`mach_vm_write` / `access_remote_vm` / `process_vm_writev`).

---

## 2. Platform-Specific Hardware & Kernel Boundaries

### Apple Silicon (M1 Pro)
- **Software Wall (SIP):** Disabled via `csrutil disable` in Recovery Mode + `bputil` Permissive Security. Unlocks `task_for_pid`, `dtrace`, unsigned Kexts, and custom Mach-O boot images.
- **Hardware Walls:** KTRR (kernel read-only lock), PAC (pointer authentication), PPL/SPTM (page table protection).
- **Below XNU (EL2):** `m1n1` hypervisor boots underneath macOS to trap MMIO registers and GPU/ANE command buffers.
- **Silicon Floor (EL3 / RTKit):** SEP, DCP, SMC, BootROM are cryptographically fused on retail hardware; physical expansion continues outward via Thunderbolt/USB4 to FPGAs (Level 6) and JTAG/SDR (Level 7).

### Android (API 37–38 / GKI 6.18)
- **Emulator Fast Path:** Always use **AOSP / Google APIs** images (never Google Play) with `-writable-system`, `adb root`, `setenforce 0`, and `-kernel` for instant custom kernel boot.
- **Level 4 Sweet Spot:** KernelSU/APatch (KPM) + Zygisk (`libllm_agent.so` injected at `Zygote` fork) + LSPlant/Dobby + eBPF delivers ~92% of a full AOSP fork without maintaining a 300GB source tree.
- **Hardware Floor:** EL3 TrustZone / StrongBox / Baseband DSP are OEM-fused on retail phones.

### Linux (Latest Kernel 6.12+ / 6.18+ on Cloud VPS)
- **Why Cloud VPS is Ideal:** Full root access, ability to compile and boot custom mainline kernels via GRUB/kexec, full `BPF_LSM` + `XDP` + `ftrace` support, and zero risk to local hardware.
- **Key Primitives:**
  - `process_vm_readv()` / `process_vm_writev()` for zero-copy cross-process memory patching.
  - `BPF_PROG_TYPE_LSM` (`security_bprm_check`, `security_file_open`, `security_socket_connect`) to intercept, modify, or deny syscalls in kernel space safely without kernel panics.
  - `XDP` (eXpress Data Path) for line-rate packet inspection/rewriting before the kernel network stack allocates `sk_buff`.
  - `/dev/uinput` + `Xvfb` / headless `wlroots` compositor for GUI/browser automation on a headless VPS.

---

## 3. Non-Negotiable Operational Guardrails
1. **External Kill Switch:** Runs outside the LLM loop (`CGEventTap` on macOS, Volume chord on Android, dedicated systemd/SSH watchdog + kernel `sysrq` timer on Linux VPS).
2. **State-Diff Execution Loop:** `Observe (telemetry + UI/memory state) → Act (atomic primitive or JIT) → Verify (diff check)`.
3. **Checkpoint Snapshots:** Always keep a clean VM/AVD/VPS snapshot before testing kernel hooks or memory writes.
EOF
