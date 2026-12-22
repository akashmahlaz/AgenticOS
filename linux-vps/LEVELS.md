# Linux Levels Specification (`L0` → `L7`)

Complete privilege, kernel, hypervisor, and hardware hierarchy for **AgenticOS on Linux (`7.4-rc6` Cloud VPS & Bare-Metal)** — our unrestricted Ring-0 research and systems testbed.

---

## L0 — Unprivileged Userland (`Ring 3` / `EL0`)
- **Privilege:** Standard non-root user (`uid >= 1000`), standard POSIX permissions, optional `seccomp`/AppArmor/SELinux confinement.
- **Native Interfaces:**
  - Standard POSIX syscalls (`read`, `write`, `mmap`, `epoll`, `AF_UNIX`, `fork`/`exec`)
  - Wayland/X11 client protocols, D-Bus session bus, PipeWire/ALSA user audio
  - Native C11/Rust compilation & `dlopen` JIT Code-as-Action
- **Capabilities:** File processing, local compilers, networking, IPC with user services.
- **Limitations:** No cross-process memory access, no raw HID synthesis, no kernel observability or packet interception.
- **Risk:** **Zero.**

## L1 — Privileged Root Userland (`Ring 3` / `EL0`, `uid=0` + Capabilities) — *AgenticOS Active Target*
- **Privilege:** `uid=0` with Linux capabilities (`CAP_SYS_ADMIN`, `CAP_SYS_PTRACE`, `CAP_NET_RAW`, `CAP_SYS_RAWIO`).
- **Native Interfaces (Zero-Python C11/Rust):**
  - **`io_uring`:** Zero-syscall async I/O ring buffers shared directly with the kernel
  - **`process_vm_readv` / `process_vm_writev` & `/proc/<pid>/mem`:** Direct cross-process RAM inspection and hot-patching
  - **`/dev/uinput`:** Virtual kernel mouse, keyboard, and gamepad HID injection
  - **`DRM/KMS` & `dmabuf`:** Zero-copy GPU framebuffer access
  - **`cgroups v2` & Linux Namespaces (`CLONE_NEW*`):** Instant sub-millisecond process/network/mount isolation
  - **`/proc` & `/sys`:** Live CPU, memory, thermal, PCI, and scheduler telemetry streamed via lock-free `mmap` seqlock
- **Capabilities:** Full control over every userspace process, virtual input, display buffer, and container/namespace.
- **Risk:** **Zero on Cloud VPS** (snapshot-recoverable in seconds).

## L2 — System Daemons, `FUSE`, `seccomp-unotify` & `Netlink` (`Ring 3` System Integration)
- **Privilege:** `uid=0` system daemons hooked into kernel-to-userspace control planes.
- **Native Interfaces:**
  - **`seccomp_unotify` (`SECCOMP_RET_USER_NOTIF`):** Intercept and emulate syscalls of any child process in userspace
  - **`userfaultfd`:** Intercept page faults in userspace for live memory snapshotting, copy-on-write, or dynamic RAM synthesis
  - **`FUSE`:** Synthetic filesystems backed directly by the LLM Brain (files that compute on read)
  - **`Netlink` (`NETLINK_ROUTE`, `NETLINK_AUDIT`, `NETLINK_KOBJECT_UEVENT`):** Real-time kernel routing, hotplug, and audit event streams
- **Capabilities:** Deep reactive OS automation and syscall/memory virtualization without writing kernel C code.
- **Risk:** **Very Low.**

## L3 — In-Kernel eBPF (`Ring 0`, Verifier-Safe Kernel Bytecode) — *AgenticOS Active Target*
- **Privilege:** `CAP_BPF` + `CAP_PERFMON` + `CAP_NET_ADMIN` (Linux `7.4-rc6` full eBPF subsystem).
- **Native Interfaces:**
  - **`BPF_PROG_TYPE_LSM`:** Kernel-level Mandatory Access Control — allow, block, or redirect any file open, exec, socket, or ptrace syscall in nanoseconds
  - **`XDP` (eXpress Data Path) & `TC`:** Wire-speed packet inspection, filtering, and rewriting directly in the NIC driver before `sk_buff` allocation
  - **`kprobes` / `fentry` / `fexit` / `tracepoints` / `uprobes`:** Zero-overhead tracing of any kernel function or userspace binary
  - **`BPF_MAP_TYPE_RINGBUF` & `BPF_MAP_TYPE_MMAPABLE`:** Zero-copy kernel-to-Brain event streaming
- **Capabilities:** True Ring-0 observability, security enforcement, and wire-speed networking with kernel-verifier crash safety.
- **Risk:** **Zero on Cloud VPS** (eBPF verifier prevents kernel panics and infinite loops).

## L4 — Loadable Kernel Modules (`.ko`, Full `Ring 0` / `EL1`) — *AgenticOS Active Target (Cloud VPS)*
- **Privilege:** Unrestricted `Ring 0` kernel execution inside Linux `7.4-rc6`.
- **Native Interfaces:**
  - Custom `.ko` module (`gphc_kmod.ko`) exposing `/dev/gphc` character device + `mmap` shared kernel ring buffer + `ioctl` command dispatch
  - Direct access to kernel structures (`task_struct`, `mm_struct`, page tables, `sched_ext` / scheduler hooks, VFS operations, `netfilter` hooks)
  - Direct physical memory mapping (`ioremap`, `kmap_local_page`), hardware timers (`hrtimer`), and kernel threads (`kthread`)
- **Capabilities:** Zero-barrier control over the entire OS kernel, memory allocator, scheduler, and device drivers.
- **Risk:** **Zero on disposable Cloud VPS** (snapshot restore); **High on production machines** (bad pointer = instant kernel panic).

## L5 — Custom Compiled Linux Kernel (`7.4-rc6`, Full `Ring 0`) — *AgenticOS Active Target (Cloud VPS)*
- **Privilege:** Full ownership of the kernel binary (`vmlinuz` / `bzImage`).
- **Native Interfaces:**
  - Custom syscalls added directly to `arch/x86/entry/syscalls/syscall_64.tbl` (or `arm64`)
  - Custom **`sched_ext`** AI-aware CPU scheduler policies
  - Modified memory management (`mm/`), zero-copy AI IPC primitives built directly into the kernel core, stripped attack surface
- **Capabilities:** An actual **AI-Native OS Kernel** where the LLM daemon is a first-class kernel citizen.
- **Risk:** **Zero on Cloud VPS / QEMU** (keep fallback GRUB kernel entry).

## L6 — Bare-Metal Hypervisor (`Ring -1`), UEFI/SMM (`Ring -2`) & BMC/ME (`Ring -3`)
- **Privilege:** Below the Linux kernel — controls the CPU virtualization extensions, firmware, and out-of-band management processors.
- **Native Interfaces:**
  - **Ring -1 (`KVM`, `Xen`, or custom VT-x / AMD-V / ARM `EL2` Type-1 Hypervisor):** Extended Page Tables (`EPT`/`NPT`) memory introspection, VM-exit interception of any guest OS (Linux, Windows, Android) completely invisible to the guest kernel
  - **Ring -2 (`UEFI` DXE drivers, `ACPI` tables, `SMM` System Management Mode):** Pre-boot initialization, thermal/power control, firmware-level persistence
  - **Ring -3 (`OpenBMC` / IPMI / Intel ME / AMD PSP):** Out-of-band hardware power cycling, remote serial-over-LAN, bare-metal provisioning even when the host CPU is powered off
- **Capabilities:** Hypervisor-level multi-OS orchestration and total bare-metal lifecycle control.
- **Risk:** **High on physical servers** (firmware corruption requires SPI flash programmer recovery).

## L7 — Direct PCIe/DMA, FPGAs, JTAG/SWD & Analog/RF Hardware Bus — *AgenticOS Long-Term Research Horizon*
- **Privilege:** Raw electrical, digital-logic, and RF physical layer.
- **Native Interfaces:**
  - **`VFIO` / `UIO` / Direct PCIe BAR & DMA:** Userspace/kernel direct register programming of GPUs, NVMe drives, NICs, and custom PCIe cards
  - **FPGAs (Verilog / SystemVerilog / Yosys / Vivado):** LLM-synthesized hardware circuits flashed live onto FPGA fabric for nanosecond custom silicon execution
  - **JTAG / SWD / OpenOCD:** Direct silicon boundary-scan and CPU core halt/step/register inspection on external microcontrollers & SoCs
  - **SDR (Software-Defined Radio — HackRF / BladeRF / USRP) & Bus Interfaces (`SPI`, `I2C`, `UART`, `CAN`, `PWM`):** Direct RF spectrum analysis and physical robotics/sensor actuation
- **Capabilities:** Closing the loop from pure intelligence directly down to gates, electrons, radio waves, and physical machines.
- **Risk:** **Physical / Electrical / Regulatory** (requires dedicated hardware lab & RF compliance).
