import Foundation
import AppIntents

// MARK: - Native macOS Siri, Shortcuts & Spotlight AppIntents Integration

@available(macOS 13.0, *)
struct AskAgenticOSIntent: AppIntent {
    static var title: LocalizedStringResource = "Ask AgenticOS"
    static var description = IntentDescription("Run an autonomous Zero-UI hardware or app command through AgenticOS on your Mac.")
    static var openAppWhenRun: Bool = false

    @Parameter(title: "Command", description: "What you want AgenticOS to do on your Mac")
    var command: String

    func perform() async throws -> some IntentResult & ReturnsValue<String> & ProvidesDialog {
        let brain = AgenticBrainManager { _ in }
        let reply = await brain.respond(to: command)
            ?? "AgenticOS daemon is running, but no language model is currently active."
        return .result(value: reply, dialog: IntentDialog(stringLiteral: reply))
    }
}

@available(macOS 13.0, *)
struct AgenticHardwareStatusIntent: AppIntent {
    static var title: LocalizedStringResource = "Check Mac Hardware Status"
    static var description = IntentDescription("Reads live zero-copy Apple Silicon CPU, RAM, SIP, and process telemetry from AgenticOS mmap.")
    static var openAppWhenRun: Bool = false

    func perform() async throws -> some IntentResult & ReturnsValue<String> & ProvidesDialog {
        let tokens = BinaryIPC.readMmapTokens() ?? BinaryIPC.send(opcode: .getTokens).body
        return .result(value: tokens, dialog: IntentDialog(stringLiteral: tokens))
    }
}

@available(macOS 13.0, *)
struct AgenticShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: AskAgenticOSIntent(),
            phrases: [
                "Ask \(.applicationName)",
                "Run command in \(.applicationName)",
                "Control Mac with \(.applicationName)"
            ],
            shortTitle: "Ask AgenticOS",
            systemImageName: "bolt.fill"
        )
        AppShortcut(
            intent: AgenticHardwareStatusIntent(),
            phrases: [
                "Check Mac hardware with \(.applicationName)",
                "Hardware status in \(.applicationName)"
            ],
            shortTitle: "Mac Hardware Status",
            systemImageName: "cpu"
        )
    }
}
