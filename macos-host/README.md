# AgenticOS — macOS Apple Silicon Host (`L1: Privileged Userland`)

Pure C11, zero-Python, zero-MCP native runtime for Apple Silicon Macs (`arm64`).

## Binaries
- `bin/agenticd` (~57 KB): Darwin `kqueue` event-driven daemon exposing `/tmp/agenticos.sock` (16-byte binary IPC) and `/tmp/agenticos_state.mmap` (lock-free `<stdatomic.h>` seqlock state page).
- `bin/agenticctl` (~34 KB): Native C11 CLI client for inspecting live hardware state and dispatching binary opcodes.
- `bin/test_l1_native` (~58 KB): Self-contained C11 native verification suite.

## Build & Run
```bash
cd /Users/apple/work/AgenticOS/macos-host
make clean && make test
```

### Start the Daemon
```bash
# Standard L1 (telemetry, windows, JIT, IOSurface, self-PID Mach VM)
./bin/agenticd

# Full L1 (after `csrutil disable` in Recovery Mode — unlocks foreign-PID Mach VM RAM read/write)
sudo ./bin/agenticd
```

### CLI Examples (`agenticctl`)
```bash
./bin/agenticctl ping                        # Binary IPC health check
./bin/agenticctl shm                         # Zero-copy mmap hardware token stream
./bin/agenticctl windows                     # Live CoreGraphics window list
./bin/agenticctl regions <pid>               # Mach VM memory map (rwx regions)
./bin/agenticctl ax <pid> 3                  # Semantic AXUIElement UI tree
./bin/agenticctl mouse click 500 300         # Hardware-speed CGEvent click
./bin/agenticctl key "Hello AgenticOS"       # Hardware-speed CGEvent typing
./bin/agenticctl surface                     # Allocate zero-copy BGRA8 IOSurface ID
./bin/agenticctl jit 'int agentic_action(char *o, unsigned long c){...}'
./bin/agenticctl kill                        # Clean atomic shutdown
```

## Permissions
- **Accessibility (`AXUIElement` + `CGEvent`):** Grant your Terminal app access in *System Settings → Privacy & Security → Accessibility*.
- **Full Cross-Process RAM (`task_for_pid` / `mach_vm_read` / `mach_vm_write`):** Boot into Recovery Mode → Terminal → `csrutil disable` → reboot and run `sudo ./bin/agenticd`.
