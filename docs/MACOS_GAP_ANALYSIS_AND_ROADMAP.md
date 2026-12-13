# macOS L1 Gap Analysis, Apple 26/27 Research & Roadmap

## 1. Does Installing AgenticOS Require Disabling SIP?
**No.** macOS L1 operates in two clean modes:

| Mode | SIP Status | What Works | Who It's For |
| :--- | :--- | :--- | :--- |
| **Standard Mode (Default)** | **SIP ON** (Stock macOS) | Auto-start `launchd`, Menu Bar + Floating Siri HUD, On-Device Voice (STT/TTS), `AXUIElement` UI Tree, `CGEvent` mouse/keyboard, `ScreenCaptureKit` zero-copy `IOSurface`, `IOKit`/Mach telemetry, `arm64` JIT Code-as-Action | Everyday users, developers, business demos |
| **Deep Research Mode (Opt-in)** | **SIP OFF** + `sudo` | Everything above **plus** foreign-PID `task_for_pid` / `mach_vm_read` / `mach_vm_write` RAM patching and `dtrace` | Low-level OS/AI autonomy research |

---

## 2. Apple Official Documentation Research (macOS 26 / 27 — Darwin 27.3)
- **Voice Input (Modern On-Device Speech):**
  - macOS 26+ introduced **`SpeechAnalyzer` + `SpeechTranscriber` / `DictationTranscriber` + `AssetInventory`**, and macOS 27 added **`CaptureInputSequenceProvider`** for low-latency async live audio transcription.
  - **`SFSpeechRecognizer`** (`requiresOnDeviceRecognition = true` when `supportsOnDeviceRecognition == true`) provides universal on-device offline transcription with zero external dependencies.
- **Voice Output:** **`AVSpeechSynthesizer`** (`AVFoundation`) provides instant native spoken replies.
- **Zero-Copy Screen Capture:** **`ScreenCaptureKit`** (`SCStream` + `SCContentFilter`) delivers GPU-backed `CVPixelBuffer` → `IOSurface` frames with zero CPU copy (replacing deprecated `CGDisplayCreateImage`).
- **Siri / Spotlight-Style UI:**
  - **`NSPanel`** with `[.nonactivatingPanel, .hudWindow, .borderless]` + `NSVisualEffectView` + `collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]` floats cleanly over fullscreen apps **without stealing keyboard/mouse focus** from the app being controlled.
  - **`NSStatusItem`** + `LSUIElement = true` in `Info.plist` runs cleanly in the Menu Bar with zero Dock clutter.

---

## 3. Honest Gap Analysis (What's Built vs. What Was Missing)

| Component | Status | Notes |
| :--- | :--- | :--- |
| **Core Native C11 Body (`agenticd`, `agenticctl`, `test_l1_native`)** | **Done & ASan/UBSan Verified** | `kqueue`, lock-free `mmap` seqlock, 16-byte binary IPC, Mach VM read/write/regions, `AXUIElement`, `CGEvent`, `IOSurface`, `arm64` JIT (~76–120ms compile, 4µs exec), `shutdown.c`. |
| **Auto-Start (`launchd`) & 1-Command Uninstall** | **Done** | `scripts/install.sh` & `scripts/uninstall.sh`. |
| **Native Menu Bar + Floating Siri/Spotlight HUD + On-Device Voice (`AgenticOS.app`)** | **Built Now (`macos-host/ui/`)** | Native Swift `NSPanel` HUD + `NSStatusItem` + `SFSpeechRecognizer`/`AVAudioEngine` + `AVSpeechSynthesizer` wired directly to `/tmp/agenticos.sock` & `/tmp/agenticos_state.mmap`. |
| **Live `ScreenCaptureKit` → `IOSurface` Stream** | **Next (Phase 1.2)** | Needed for apps with no Accessibility tree (games, canvas, remote desktops). |
| **Provider Keychain Settings UI (OpenAI / Gemini / Ollama)** | **Next (Phase 1.2)** | Native macOS Keychain storage + one-click provider switcher inside the Menu Bar popover. |
| **Persistent Multi-Step Agent Memory Loop** | **Next (Phase 1.2)** | Multi-turn `Observe → Act → Verify` session state persisted locally. |
