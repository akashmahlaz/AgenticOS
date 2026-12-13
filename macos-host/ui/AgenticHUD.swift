import Cocoa
import AVFoundation
import Speech
import Carbon

// MARK: - Global Hotkey Manager (Option + Space via Carbon RegisterEventHotKey)

private var gHotKeyCallback: (() -> Void)?

private func hotKeyHandler(
    _ nextHandler: EventHandlerCallRef?,
    _ theEvent: EventRef?,
    _ userData: UnsafeMutableRawPointer?
) -> OSStatus {
    DispatchQueue.main.async {
        gHotKeyCallback?()
    }
    return noErr
}

final class GlobalHotKey {
    private var hotKeyRef: EventHotKeyRef?

    func registerOptionSpace(onTrigger: @escaping () -> Void) {
        gHotKeyCallback = onTrigger
        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        InstallEventHandler(GetApplicationEventTarget(), hotKeyHandler, 1, &eventType, nil, nil)

        let hotKeyID = EventHotKeyID(signature: OSType(0x41474F53), id: 1) // 'AGOS'
        RegisterEventHotKey(
            UInt32(kVK_Space),
            UInt32(optionKey),
            hotKeyID,
            GetApplicationEventTarget(),
            0,
            &hotKeyRef
        )
    }
}

// MARK: - On-Device Siri Voice Engine (macOS 27 SpeechAnalyzer + CaptureInputSequenceProvider)

final class VoiceEngine: NSObject, @unchecked Sendable {
    private let synthesizer = AVSpeechSynthesizer()
    private var captureSession: AVCaptureSession?
    private var analyzerStorage: Any?
    private var listenTask: Task<Void, Never>?
    private var lastTranscript = ""
    private(set) var isListening = false
    var muted = false

    func requestPermissions(completion: @escaping (Bool) -> Void) {
        let micStatus = AVCaptureDevice.authorizationStatus(for: .audio)
        switch micStatus {
        case .authorized:
            completion(true)
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .audio) { granted in
                DispatchQueue.main.async { completion(granted) }
            }
        default:
            completion(false)
        }
    }

    func startListening(onTranscript: @escaping @Sendable (String, Bool) -> Void, onError: @escaping @Sendable (String) -> Void) {
        stopListening()
        guard #available(macOS 27.0, *) else {
            onError("SpeechAnalyzer requires macOS 27+")
            return
        }
        isListening = true
        lastTranscript = ""

        listenTask = Task { [weak self] in
            guard let self = self else { return }
            do {
                guard let mic = AVCaptureDevice.default(for: .audio) else {
                    self.stopListening()
                    onError("No microphone input device found")
                    return
                }

                let locale = await SpeechTranscriber.supportedLocale(equivalentTo: Locale.current) ?? Locale(identifier: "en_US")
                let transcriber = SpeechTranscriber(locale: locale, preset: .progressiveTranscription)

                let assetStatus = await AssetInventory.status(forModules: [transcriber])
                if assetStatus == .supported {
                    if let req = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
                        try await req.downloadAndInstall()
                    }
                }

                let provider = try await CaptureInputSequenceProvider.providerWithSession(
                    from: mic,
                    compatibleWith: [transcriber]
                )
                let speechAnalyzer = SpeechAnalyzer(modules: [transcriber])
                self.captureSession = provider.captureSession
                self.analyzerStorage = speechAnalyzer

                provider.captureSession.startRunning()
                try await speechAnalyzer.start(inputSequence: provider.analyzerInputs)

                var committed = ""
                for try await result in transcriber.results {
                    if Task.isCancelled { break }
                    let piece = String(result.text.characters)
                    let fullText = (committed + piece).trimmingCharacters(in: .whitespacesAndNewlines)
                    self.lastTranscript = fullText
                    if result.isFinal {
                        committed += piece
                        if !fullText.isEmpty {
                            onTranscript(fullText, true)
                            break
                        }
                    } else if !fullText.isEmpty {
                        onTranscript(fullText, false)
                    }
                }
            } catch {
                if !Task.isCancelled {
                    self.stopListening()
                    onError("SpeechAnalyzer error: \(error.localizedDescription)")
                }
            }
        }
    }

    @discardableResult
    func stopListening() -> String {
        let captured = lastTranscript
        isListening = false
        listenTask?.cancel()
        listenTask = nil
        captureSession?.stopRunning()
        captureSession = nil
        if #available(macOS 27.0, *), let activeAnalyzer = analyzerStorage as? SpeechAnalyzer {
            analyzerStorage = nil
            Task { await activeAnalyzer.cancelAndFinishNow() }
        } else {
            analyzerStorage = nil
        }
        return captured
    }

    /// Automatically picks the highest-quality installed Apple Siri / Neural voice (.premium > .enhanced > Siri > default)
    private lazy var preferredSiriVoice: AVSpeechSynthesisVoice? = {
        let voices = AVSpeechSynthesisVoice.speechVoices().filter { $0.language.hasPrefix("en") }
        if let premium = voices.first(where: { $0.quality == .premium && $0.identifier.localizedCaseInsensitiveContains("siri") }) {
            return premium
        }
        if let premiumAny = voices.first(where: { $0.quality == .premium }) {
            return premiumAny
        }
        if let enhancedSiri = voices.first(where: { $0.quality == .enhanced && $0.identifier.localizedCaseInsensitiveContains("siri") }) {
            return enhancedSiri
        }
        if let enhancedAny = voices.first(where: { $0.quality == .enhanced }) {
            return enhancedAny
        }
        return AVSpeechSynthesisVoice(language: "en-US")
    }()

    var activeVoiceName: String {
        guard let v = preferredSiriVoice else { return "System Default" }
        let q = (v.quality == .premium) ? "Premium" : (v.quality == .enhanced ? "Enhanced" : "Standard")
        return "\(v.name) (\(q))"
    }

    func speak(_ text: String) {
        guard !muted, !text.isEmpty else { return }
        if synthesizer.isSpeaking { synthesizer.stopSpeaking(at: .immediate) }
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = preferredSiriVoice
        utterance.rate = AVSpeechUtteranceDefaultSpeechRate * 1.02
        utterance.pitchMultiplier = 1.0
        synthesizer.speak(utterance)
    }
}

// MARK: - Floating Non-Activating Siri/Spotlight HUD (NSPanel)

final class FloatingHUDPanel: NSPanel {
    init(contentRect: NSRect) {
        super.init(
            contentRect: contentRect,
            styleMask: [.nonactivatingPanel, .hudWindow, .borderless, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        self.isFloatingPanel = true
        self.level = .floating
        self.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        self.isOpaque = false
        self.backgroundColor = .clear
        self.hasShadow = true
        self.isMovableByWindowBackground = true
    }

    override var canBecomeKey: Bool { true }
}

// MARK: - AppDelegate

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSTextFieldDelegate {
    private var statusItem: NSStatusItem!
    private var hud: FloatingHUDPanel!
    private var settingsWindow: NSWindow?
    private var inputField: NSTextField!
    private var outputView: NSTextView!
    private var statusLabel: NSTextField!
    private var brainLabel: NSTextField!
    private var micButton: NSButton!
    private var wakeButton: NSButton!
    private var muteButton: NSButton!
    private var wakeModeEnabled = false

    private let voice = VoiceEngine()
    private let hotKey = GlobalHotKey()
    private var brain: AgenticBrainManager!

    func applicationDidFinishLaunching(_ notification: Notification) {
        OSActivityMonitor.shared.start()
        brain = AgenticBrainManager { [weak self] line in
            Task { @MainActor in
                self?.appendLog(line)
            }
        }
        setupMenuBar()
        setupFloatingHUD()
        hotKey.registerOptionSpace { [weak self] in
            self?.toggleHUD()
        }
        refreshTelemetry()
        Timer.scheduledTimer(withTimeInterval: 2.0, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.refreshTelemetry() }
        }
    }

    private func setupMenuBar() {
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        statusItem.button?.title = "⚡ AgenticOS"

        let menu = NSMenu()
        menu.addItem(NSMenuItem(title: "Toggle HUD (⌥ Space)", action: #selector(toggleHUD), keyEquivalent: " "))
        menu.addItem(NSMenuItem(title: "Reset Agent Memory", action: #selector(resetSession), keyEquivalent: "k"))
        menu.addItem(NSMenuItem(title: "Provider Settings (Keychain)...", action: #selector(openSettings), keyEquivalent: ","))
        menu.addItem(NSMenuItem.separator())
        menu.addItem(NSMenuItem(title: "Quit AgenticOS HUD", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
        statusItem.menu = menu
    }

    private func setupFloatingHUD() {
        let screenFrame = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let width: CGFloat = 740
        let height: CGFloat = 400
        let rect = NSRect(
            x: screenFrame.midX - width / 2,
            y: screenFrame.midY + 30,
            width: width,
            height: height
        )

        hud = FloatingHUDPanel(contentRect: rect)

        let visual = NSVisualEffectView(frame: NSRect(x: 0, y: 0, width: width, height: height))
        visual.material = .hudWindow
        visual.blendingMode = .behindWindow
        visual.state = .active
        visual.wantsLayer = true
        visual.layer?.cornerRadius = 16
        visual.layer?.masksToBounds = true

        brainLabel = NSTextField(labelWithString: "⚡ \(AgenticBrainManager.availabilityLabel())  •  ⌥ Space")
        brainLabel.frame = NSRect(x: 20, y: height - 28, width: width - 258, height: 18)
        brainLabel.font = NSFont.systemFont(ofSize: 11.5, weight: .semibold)
        brainLabel.textColor = NSColor.controlAccentColor
        visual.addSubview(brainLabel)

        wakeButton = NSButton(title: "🎧 Wake", target: self, action: #selector(toggleWakeMode))
        wakeButton.frame = NSRect(x: width - 236, y: height - 32, width: 66, height: 24)
        wakeButton.bezelStyle = .rounded
        wakeButton.font = NSFont.systemFont(ofSize: 10.5)
        visual.addSubview(wakeButton)

        let resetBtn = NSButton(title: "↺ Reset", target: self, action: #selector(resetSession))
        resetBtn.frame = NSRect(x: width - 165, y: height - 32, width: 62, height: 24)
        resetBtn.bezelStyle = .rounded
        resetBtn.font = NSFont.systemFont(ofSize: 10.5)
        visual.addSubview(resetBtn)

        muteButton = NSButton(title: "🔊", target: self, action: #selector(toggleMute))
        muteButton.frame = NSRect(x: width - 98, y: height - 32, width: 36, height: 24)
        muteButton.bezelStyle = .rounded
        visual.addSubview(muteButton)

        let cfgBtn = NSButton(title: "⚙", target: self, action: #selector(openSettings))
        cfgBtn.frame = NSRect(x: width - 58, y: height - 32, width: 38, height: 24)
        cfgBtn.bezelStyle = .rounded
        visual.addSubview(cfgBtn)

        statusLabel = NSTextField(labelWithString: "Reading zero-copy /tmp/agenticos_state.mmap...")
        statusLabel.frame = NSRect(x: 20, y: height - 50, width: width - 40, height: 18)
        statusLabel.font = NSFont.monospacedSystemFont(ofSize: 10.5, weight: .regular)
        statusLabel.textColor = NSColor.secondaryLabelColor
        visual.addSubview(statusLabel)

        inputField = NSTextField(frame: NSRect(x: 20, y: height - 90, width: width - 130, height: 32))
        inputField.placeholderString = "Speak, say 'Hey Agentic...', or type (e.g. 'Read my screen', 'Find invoice PDFs')"
        inputField.font = NSFont.systemFont(ofSize: 14, weight: .regular)
        inputField.bezelStyle = .roundedBezel
        inputField.delegate = self
        inputField.target = self
        inputField.action = #selector(runInputCommand)
        visual.addSubview(inputField)

        micButton = NSButton(title: "🎙 Speak", target: self, action: #selector(toggleVoice))
        micButton.frame = NSRect(x: width - 102, y: height - 91, width: 82, height: 34)
        micButton.bezelStyle = .rounded
        visual.addSubview(micButton)

        let scroll = NSScrollView(frame: NSRect(x: 20, y: 18, width: width - 40, height: height - 120))
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false

        outputView = NSTextView(frame: scroll.bounds)
        outputView.isEditable = false
        outputView.drawsBackground = false
        outputView.font = NSFont.monospacedSystemFont(ofSize: 12, weight: .regular)
        outputView.textColor = NSColor.labelColor
        outputView.string = "AgenticOS L1 Autonomous HUD Ready (⌥ Space • Voice: \(voice.activeVoiceName) • Siri AppIntents active).\n15 Native OS Tools: Zero-UI (AXPress, AXSetVal, Apple Events, silent launch, Clipboard, Spotlight, OS Activity), Neural Engine Screen OCR, mmap telemetry, arm64 JIT, Mach VM, CGEvent HID.\n"
        scroll.documentView = outputView
        visual.addSubview(scroll)

        hud.contentView = visual
        hud.makeKeyAndOrderFront(nil)
    }

    @objc private func toggleHUD() {
        if hud.isVisible {
            hud.orderOut(nil)
        } else {
            hud.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
            hud.makeFirstResponder(inputField)
        }
    }

    @objc private func toggleMute() {
        voice.muted.toggle()
        muteButton.title = voice.muted ? "🔇" : "🔊"
    }

    @objc private func resetSession() {
        brain.resetSession()
        outputView.string = "Session memory reset. Ready for a new multi-step task.\n"
    }

    @objc private func openSettings() {
        if let win = settingsWindow {
            win.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
            return
        }
        let win = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 460, height: 256),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: false
        )
        win.title = "AgenticOS Provider Settings (macOS Keychain)"
        win.center()

        let content = NSView(frame: win.contentView!.bounds)

        let info = NSTextField(labelWithString: "Default Brain: Apple FoundationModels (On-Device, Zero Setup).\nOptional external OpenAI-compatible provider stored in macOS Keychain:")
        info.frame = NSRect(x: 20, y: 198, width: 420, height: 38)
        info.font = NSFont.systemFont(ofSize: 11.5)
        content.addSubview(info)

        let urlField = NSTextField(frame: NSRect(x: 20, y: 160, width: 420, height: 24))
        urlField.placeholderString = "Endpoint URL (e.g. Ollama / OpenAI / Gemini chat completions)"
        content.addSubview(urlField)

        let modelField = NSTextField(frame: NSRect(x: 20, y: 126, width: 420, height: 24))
        modelField.placeholderString = "Model name (e.g. gemini-2.5-flash, gpt-4o, qwen2.5-coder:7b)"
        content.addSubview(modelField)

        let keyField = NSSecureTextField(frame: NSRect(x: 20, y: 92, width: 420, height: 24))
        keyField.placeholderString = "Provider Token (encrypted in macOS Keychain; optional for Ollama)"
        content.addSubview(keyField)

        let useExtCheck = NSButton(checkboxWithTitle: "Use this external provider instead of Apple FoundationModels", target: nil, action: nil)
        useExtCheck.frame = NSRect(x: 20, y: 58, width: 420, height: 22)
        content.addSubview(useExtCheck)

        // Load saved Keychain values off the main thread per Apple Security docs
        DispatchQueue.global(qos: .userInitiated).async {
            let savedUrl = KeychainStore.load(account: "endpoint") ?? ""
            let savedMod = KeychainStore.load(account: "model") ?? ""
            let savedKey = KeychainStore.load(account: "token") ?? ""
            let savedUse = (KeychainStore.load(account: "use_external") ?? "0") == "1"
            DispatchQueue.main.async {
                urlField.stringValue = savedUrl
                modelField.stringValue = savedMod
                keyField.stringValue = savedKey
                useExtCheck.state = savedUse ? .on : .off
            }
        }

        let saveBtn = NSButton(title: "Save to Keychain", target: nil, action: nil)
        saveBtn.frame = NSRect(x: 300, y: 16, width: 140, height: 28)
        saveBtn.bezelStyle = .rounded
        let saver = SettingsSaver(urlField: urlField, modelField: modelField, keyField: keyField, useExtCheck: useExtCheck) { [weak self] in
            self?.brain.resetSession()
            self?.brainLabel.stringValue = "⚡ \(AgenticBrainManager.availabilityLabel())  •  ⌥ Space"
            self?.appendLog("[Keychain] Provider settings saved. Active Brain: \(AgenticBrainManager.availabilityLabel())")
            win.close()
        }
        objc_setAssociatedObject(saveBtn, "saver", saver, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        saveBtn.target = saver
        saveBtn.action = #selector(SettingsSaver.save)
        content.addSubview(saveBtn)

        win.contentView = content
        win.isReleasedWhenClosed = false
        settingsWindow = win
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    @objc private func closeSettings() {
        settingsWindow?.close()
    }

    @objc private func refreshTelemetry() {
        if let tokens = BinaryIPC.readMmapTokens() {
            statusLabel.stringValue = tokens
            return
        }
        let rep = BinaryIPC.send(opcode: .getTokens)
        statusLabel.stringValue = (rep.status == 0) ? rep.body : "L1 Daemon: \(rep.body)"
    }

    @objc private func toggleWakeMode() {
        wakeModeEnabled.toggle()
        if wakeModeEnabled {
            wakeButton.title = "🟢 Wake"
            appendLog("[Wake Mode] Hands-free listening active — say 'Hey Agentic, <command>' or 'Agentic, <command>'.")
            startWakeListener()
        } else {
            wakeButton.title = "🎧 Wake"
            _ = voice.stopListening()
            micButton.title = "🎙 Speak"
            appendLog("[Wake Mode] Stopped.")
        }
    }

    private func startWakeListener() {
        guard wakeModeEnabled else { return }
        voice.requestPermissions { [weak self] ok in
            guard let self = self, ok, self.wakeModeEnabled else { return }
            self.voice.startListening(
                onTranscript: { [weak self] text, isFinal in
                    DispatchQueue.main.async {
                        guard let self = self, self.wakeModeEnabled else { return }
                        guard isFinal else { return }
                        let lower = text.lowercased()
                        var cmd: String? = nil
                        if let r = lower.range(of: "hey agentic") {
                            cmd = String(text[r.upperBound...]).trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(.punctuationCharacters))
                        } else if let r = lower.range(of: "agentic") {
                            cmd = String(text[r.upperBound...]).trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(.punctuationCharacters))
                        }
                        _ = self.voice.stopListening()
                        if let c = cmd, !c.isEmpty {
                            self.executeCommand(c)
                        }
                        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) {
                            self.startWakeListener()
                        }
                    }
                },
                onError: { [weak self] err in
                    DispatchQueue.main.async {
                        guard let self = self else { return }
                        if self.wakeModeEnabled {
                            self.appendLog("[Wake Mode] \(err)")
                            self.wakeModeEnabled = false
                            self.wakeButton.title = "🎧 Wake"
                        }
                    }
                }
            )
        }
    }

    @objc private func toggleVoice() {
        if wakeModeEnabled {
            wakeModeEnabled = false
            wakeButton.title = "🎧 Wake"
        }
        if voice.isListening {
            let captured = voice.stopListening()
            micButton.title = "🎙 Speak"
            if !captured.isEmpty {
                inputField.stringValue = ""
                executeCommand(captured)
            }
            return
        }
        voice.requestPermissions { [weak self] ok in
            guard let self = self else { return }
            guard ok else {
                self.appendLog("[Voice] Grant Microphone permission in System Settings.")
                return
            }
            self.micButton.title = "⏹ Stop"
            self.appendLog("[Voice] Listening on-device (SpeechAnalyzer)...")
            self.voice.startListening(
                onTranscript: { [weak self] text, isFinal in
                    DispatchQueue.main.async {
                        self?.inputField.stringValue = text
                        if isFinal {
                            _ = self?.voice.stopListening()
                            self?.micButton.title = "🎙 Speak"
                            self?.inputField.stringValue = ""
                            self?.executeCommand(text)
                        }
                    }
                },
                onError: { [weak self] err in
                    DispatchQueue.main.async {
                        self?.micButton.title = "🎙 Speak"
                        self?.appendLog("[Voice] \(err)")
                    }
                }
            )
        }
    }

    @objc private func runInputCommand() {
        let cmd = inputField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cmd.isEmpty else { return }
        executeCommand(cmd)
        inputField.stringValue = ""
    }

    private func executeCommand(_ raw: String) {
        appendLog("\n> \(raw)")
        let lower = raw.lowercased()

        // Fast-path direct debug commands
        if lower == "ping" {
            let rep = BinaryIPC.send(opcode: .ping)
            appendLog("[\(rep.status)] \(rep.body) (\(String(format: "%.2f", rep.elapsedMs))ms)")
            return
        }

        // Autonomous multi-step Brain (Apple FoundationModels or External Keychain Provider) with 12 native OS tools
        Task { @MainActor in
            if let reply = await brain.respond(to: raw) {
                self.appendLog("\nAgenticOS: \(reply)")
                self.voice.speak(reply)
            } else {
                self.appendLog("[Direct Mode] Apple FoundationModels unavailable. Enable Apple Intelligence or configure a provider in ⚙.")
            }
        }
    }

    private func appendLog(_ line: String) {
        outputView.string += line + "\n"
        outputView.scrollToEndOfDocument(nil)
    }
}

@MainActor
final class SettingsSaver: NSObject {
    let urlField: NSTextField
    let modelField: NSTextField
    let keyField: NSSecureTextField
    let useExtCheck: NSButton
    let onDone: () -> Void

    init(urlField: NSTextField, modelField: NSTextField, keyField: NSSecureTextField, useExtCheck: NSButton, onDone: @escaping () -> Void) {
        self.urlField = urlField
        self.modelField = modelField
        self.keyField = keyField
        self.useExtCheck = useExtCheck
        self.onDone = onDone
    }

    @objc func save() {
        let u = urlField.stringValue
        let m = modelField.stringValue
        let k = keyField.stringValue
        let useExt = (useExtCheck.state == .on) ? "1" : "0"
        DispatchQueue.global(qos: .userInitiated).async {
            _ = KeychainStore.save(account: "endpoint", value: u)
            _ = KeychainStore.save(account: "model", value: m)
            _ = KeychainStore.save(account: "token", value: k)
            _ = KeychainStore.save(account: "use_external", value: useExt)
            DispatchQueue.main.async {
                self.onDone()
            }
        }
    }
}

@main
@MainActor
enum AgenticOSAppMain {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let delegate = AppDelegate()
        app.delegate = delegate
        app.run()
    }
}
