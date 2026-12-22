# AgenticOS / GPHC — Master Progress & TODO Tracker

*Last updated: 2026-12-22*

## Track 1 — macOS Apple Silicon (`macos-host/`, Level 1: Privileged Userland)
*Strategy: Stay at L1 on daily M1 Mac (zero kernel panic / brick risk). Standard Mode works with **SIP ON**; Deep Research Mode (`mach_vm` foreign-PID RAM) is opt-in with **SIP OFF + `sudo`**.*

- [x] **Core Native C11 Body (`agenticd`, 58 KB):** Darwin `kqueue` event loop, 16-byte zero-MCP binary IPC (`/tmp/agenticos.sock`), lock-free `<stdatomic.h>` seqlock `mmap` (`/tmp/agenticos_state.mmap`), `SIGPIPE` guard, atomic `shutdown.c`.
- [x] **Mach + IOKit Telemetry (`mach_iokit_telemetry.c`):** Live CPU/VM/process/battery/chip/SIP/AX token stream.
- [x] **Mach VM Bridge (`mach_vm_bridge.c`):** `mach_vm_read_overwrite`, `mach_vm_write`, `mach_vm_region_recurse`.
- [x] **Native `arm64` JIT Code-as-Action (`jit_engine.c`):** On-the-fly `clang -O2 -shared -fPIC -arch arm64` + `dlopen`/`dlsym` (~76–130ms compile, 1–12µs exec).
- [x] **UI, HID & Zero-UI Headless Bridge (`hid_ui_bridge.c`):** `CGWindowListCopyWindowInfo`, recursive `AXUIElement` tree walker, `CGEvent` mouse/keyboard actuation, plus **Zero-UI background control** (`OP_AX_PRESS` via `AXUIElementPerformAction(kAXPressAction)` & `OP_AX_SET_VAL` via `AXUIElementSetAttributeValue(kAXValueAttribute)` — acts on background apps without moving the cursor or stealing window focus).
- [x] **Zero-Copy `IOSurface` Bridge (`iosurface_bridge.c`):** Unified-memory BGRA8 `IOSurfaceCreate` + global ID lookup.
- [x] **Pure C11 CLI & Test Suite (`agenticctl`, `test_l1_native`):** Verified under `-O2 -Wall -Wextra -Werror` AND `-fsanitize=address,undefined` (ASan + UBSan).
- [x] **Auto-Start & Clean Uninstall:** `scripts/install.sh` (`launchd` LaunchAgent, `RunAtLoad` + `KeepAlive`) & `scripts/uninstall.sh`.
- [x] **Native Swift Autonomous Siri HUD & Menu Bar App (`bin/AgenticOS.app`, 460 KB):**
  - [x] Modular architecture: `ui/AgenticIPC.swift`, `ui/AgenticBrain.swift`, `ui/AgenticIntents.swift`, `ui/AgenticHUD.swift`.
  - [x] Menu Bar icon (`⚡ AgenticOS`, `LSUIElement = true`) + Floating `.nonactivatingPanel` HUD (`NSPanel`) + Global Hotkey (**`Option + Space`**).
  - [x] Zero-copy Swift `mmap` reader (`/tmp/agenticos_state.mmap`) refreshing live hardware tokens every 2s.
  - [x] **Persistent Multi-Turn Brain (`Apple FoundationModels` + optional `ExternalProviderBrain` via Keychain)** with **15 native OS tools**:
    - *Zero-UI / Background-First:* `open_app` (silent `activates = false, hides = true`), `headless_press_button` (`OP_AX_PRESS`), `headless_set_value` (`OP_AX_SET_VAL`), `run_apple_event` (`NSAppleScript`), `clipboard_tool` (`NSPasteboard`), `spotlight_search` (`CoreServices MDQuery` APFS index), `os_activity_context` (`NSWorkspace` live app-switch ring buffer).
    - *Hardware, Neural Vision & Fallback HID:* `get_hardware_state`, `list_windows`, `inspect_ui_tree`, `capture_screen_iosurface` (**`ScreenCaptureKit` GPU `IOSurface` + Apple Neural Engine `Vision` `VNRecognizeTextRequest` OCR returning exact `(x,y)` screen pixel coordinates**), `run_native_c_jit`, `inspect_memory_regions`, `mouse_action`, `type_text`.
  - [x] **Siri-Grade Voice & System Siri Integration:**
    - [x] macOS 27 `SpeechAnalyzer` + `SpeechTranscriber(.progressiveTranscription)` + `CaptureInputSequenceProvider` (zero deprecation warnings).
    - [x] **Neural Siri Voice Auto-Selector** (`AVSpeechSynthesisVoice.speechVoices()` prioritizing `.premium` > `.enhanced` > Siri neural voice).
    - [x] **Hands-Free Wake Word Mode (`🎧 Wake`)** — continuous on-device listener for *"Hey Agentic, ..."* / *"Agentic, ..."*.
    - [x] **Native macOS `AppIntents` (`ui/AgenticIntents.swift`)** — `AskAgenticOSIntent`, `AgenticHardwareStatusIntent`, and `AgenticShortcuts` (`AppShortcutsProvider`) for system Siri, Shortcuts, and Spotlight (`openAppWhenRun = false`).
  - [x] Native **macOS Keychain** Provider Settings panel (`⚙`) with live toggle between Apple `FoundationModels` and external OpenAI / Gemini / Ollama providers.
- [ ] **Phase 1.4 Next Frontier (Optional macOS Enhancements):**
  - [ ] `FSEvents` real-time folder watcher daemon (`~/Downloads` / `~/Desktop` reactive autonomous rules).
  - [ ] `CoreSpotlight` (`CSSearchableIndex`) indexing of AgenticOS saved workflows & memories.
  - [ ] Bundled `.app` code-signing (`codesign --deep --force --sign -`) + `AppIntents` metadata extraction note for Shortcuts discovery.

---

## Track 2 — Android (`Android/`, Level 3–5 on AVD → Level 3–4 on Physical Phone)
- [x] Created `Android/` folder, L3–L5 architecture README, and wire-compatible 16-byte binary ABI (`Android/include/llmd_abi.h`).
- [ ] Build pure C/C++ `llmd` root daemon (`epoll`, `/dev/uinput` hardware touch/swipe/key, `/proc/<pid>/maps` + `/proc/<pid>/mem`, thermal/battery telemetry).
- [ ] Build NDK cross-compilation `Makefile` + native C test harness (`llmd-ctl`, `test_llmd`).
- [ ] Test on AOSP AVD (`-writable-system`, `adb root`, `setenforce 0`).
- [ ] Phase 2 (L4): Zygisk (`libllm_agent.so`) + LSPlant/Dobby + eBPF hooks.

---

## Track 3 — Linux Cloud VPS (`linux-vps/`, Linux `7.4-rc6` Beta, Level 1–3 Full Ring-0)
- [x] **L1 engine v0.1 (`linux-vps/agenticd/`):** Rust daemon run by systemd as root; takes a task, works on a repo with `bash`/`read_file`/`write_file`, records every step in an ordered event log; zero system prompt; provider-agnostic (OpenAI- and Anthropic-format endpoints, any custom URL) managed from the built-in web panel or `agenticctl`; keys kept in the 0600 state folder.
- [ ] Run one real client task end to end on the VM with a real provider.
- [ ] D-Bus control of system services and settings.
- [ ] Create `linux-vps/` pure C11 daemon using raw `io_uring` + `process_vm_readv/writev` + `/dev/uinput`.
- [ ] Add eBPF (`BPF_PROG_TYPE_LSM` + `kprobes` + `XDP`) live kernel telemetry & syscall/packet hooks.
- [ ] Add Linux `7.4-rc6` LKM (`gphc_kmod.c` exposing `/dev/gphc0` + `mmap` page) and Cloud OS build script.

---

## Documentation
- [x] `docs/ARCHITECTURE_AND_VISION.md` — Founder philosophy, zero-MCP/zero-Python standards, 3-platform risk split.
- [x] `docs/EXPLAINER_AND_SIMULATIONS.md` — Pitches for non-technical, business/investor, and developer audiences + 5 real-world simulations.
- [x] `docs/MACOS_GAP_ANALYSIS_AND_ROADMAP.md` — Apple macOS 26/27 docs research, SIP ON vs. OFF split, gap checklist.
- [x] `macos-host/README.md` & `Android/README.md` — Quickstarts and CLI references.
- [x] `TODO.md` — Master progress tracker (this file).
