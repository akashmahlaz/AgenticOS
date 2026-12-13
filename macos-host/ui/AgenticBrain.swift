import Foundation
import Cocoa

#if canImport(FoundationModels)
import FoundationModels
#endif

// MARK: - Live Tool Trace Callback

typealias ToolTraceHandler = @Sendable (String) -> Void

#if canImport(FoundationModels)
@available(macOS 26.0, *)
private func makeSchema(name: String, props: [(String, String, DynamicGenerationSchema)]) -> GenerationSchema {
    let properties = props.map { (pName, pDesc, pSchema) in
        DynamicGenerationSchema.Property(name: pName, description: pDesc, schema: pSchema)
    }
    let root = DynamicGenerationSchema(name: name, properties: properties)
    return try! GenerationSchema(root: root, dependencies: [])
}

@available(macOS 26.0, *)
struct HardwareStateTool: Tool {
    let name = "get_hardware_state"
    let description = "Reads live Apple Silicon CPU, RAM, process count, SIP, and Accessibility telemetry from zero-copy mmap."
    let parameters = makeSchema(name: "EmptyArgs", props: [])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        if let tokens = BinaryIPC.readMmapTokens() {
            trace("⚡ [mmap <0.01ms] \(tokens)")
            return tokens
        }
        let rep = BinaryIPC.send(opcode: .getTokens)
        trace("⚡ [ipc \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body)")
        return rep.body
    }
}

@available(macOS 26.0, *)
struct ListWindowsTool: Tool {
    let name = "list_windows"
    let description = "Lists all visible on-screen macOS windows with their window ID, PID, app name, title, and pixel rectangle."
    let parameters = makeSchema(name: "EmptyArgs", props: [])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let rep = BinaryIPC.send(opcode: .listWindows)
        let lines = rep.body.split(separator: "\n").count
        trace("⚡ [list_windows \(String(format: "%.1f", rep.elapsedMs))ms] \(lines) window(s)")
        return String(rep.body.prefix(3500))
    }
}

@available(macOS 26.0, *)
struct InspectUITreeTool: Tool {
    let name = "inspect_ui_tree"
    let description = "Walks the native macOS AXUIElement Accessibility tree of a running app PID to find exact buttons, text fields, and coordinates without screenshots."
    let parameters = makeSchema(name: "AxTreeArgs", props: [
        ("pid", "Target macOS process ID (PID) from list_windows", DynamicGenerationSchema(type: Int.self)),
        ("depth", "Maximum tree depth between 1 and 5", DynamicGenerationSchema(type: Int.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let pid = (try? arguments.value(Int.self, forProperty: "pid")) ?? 0
        let depth = (try? arguments.value(Int.self, forProperty: "depth")) ?? 3
        let d = UInt32(max(1, min(5, depth)))
        let rep = BinaryIPC.axTree(pid: Int32(pid), depth: d)
        trace("⚡ [ax_tree pid=\(pid) \(String(format: "%.1f", rep.elapsedMs))ms] status=\(rep.status)")
        return String(rep.body.prefix(3500))
    }
}

@available(macOS 26.0, *)
struct HeadlessPressTool: Tool {
    let name = "headless_press_button"
    let description = "Presses a button or control inside ANY background or foreground macOS app by title/description via AXUIElementPerformAction without moving the mouse or stealing focus."
    let parameters = makeSchema(name: "HeadlessPressArgs", props: [
        ("pid", "Target process ID (PID) from list_windows", DynamicGenerationSchema(type: Int.self)),
        ("target", "Button title or accessibility description substring (e.g. Export, Save, Equal, Clear)", DynamicGenerationSchema(type: String.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let pid = (try? arguments.value(Int.self, forProperty: "pid")) ?? 0
        let target = (try? arguments.value(String.self, forProperty: "target")) ?? ""
        let rep = BinaryIPC.axPress(pid: Int32(pid), target: target)
        trace("⚡ [headless_press pid=\(pid) '\(target)' \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body)")
        return rep.body
    }
}

@available(macOS 26.0, *)
struct HeadlessSetValueTool: Tool {
    let name = "headless_set_value"
    let description = "Injects text or value directly into a field of a background macOS app via AXUIElementSetAttributeValue without typing or stealing keyboard focus."
    let parameters = makeSchema(name: "HeadlessSetValArgs", props: [
        ("pid", "Target process ID (PID) from list_windows", DynamicGenerationSchema(type: Int.self)),
        ("target", "Text field title, description, or role (e.g. AXTextField, Search)", DynamicGenerationSchema(type: String.self)),
        ("value", "Exact text value to inject into the field", DynamicGenerationSchema(type: String.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let pid = (try? arguments.value(Int.self, forProperty: "pid")) ?? 0
        let target = (try? arguments.value(String.self, forProperty: "target")) ?? ""
        let val = (try? arguments.value(String.self, forProperty: "value")) ?? ""
        let rep = BinaryIPC.axSetValue(pid: Int32(pid), target: target, value: val)
        trace("⚡ [headless_set_val pid=\(pid) '\(target)' \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body)")
        return rep.body
    }
}

@available(macOS 26.0, *)
struct AppleEventTool: Tool {
    let name = "run_apple_event"
    let description = "Executes native macOS Apple Events (AppleScript) directly inside apps like Notes, Mail, Finder, Safari, Calendar, or Music 100% headlessly without touching UI."
    let parameters = makeSchema(name: "AppleEventArgs", props: [
        ("script", "Concise AppleScript command (e.g. 'tell application \"Finder\" to get name of every disk')", DynamicGenerationSchema(type: String.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let src = (try? arguments.value(String.self, forProperty: "script")) ?? ""
        let t0 = CFAbsoluteTimeGetCurrent()
        let output: String = await MainActor.run {
            var errDict: NSDictionary?
            guard let script = NSAppleScript(source: src) else { return "Invalid AppleEvent script" }
            let res = script.executeAndReturnError(&errDict)
            if let err = errDict { return "AppleEvent error: \(err)" }
            return res.stringValue ?? "OK"
        }
        let ms = (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
        trace("⚡ [apple_event \(String(format: "%.1f", ms))ms] \(output.prefix(120))")
        return String(output.prefix(3000))
    }
}

@available(macOS 26.0, *)
struct MouseActionTool: Tool {
    let name = "mouse_action"
    let description = "Moves or clicks the macOS cursor at exact screen pixel coordinates using hardware-speed CGEvent."
    let parameters = makeSchema(name: "MouseArgs", props: [
        ("action", "Action: move, click, rclick, or dblclick", DynamicGenerationSchema(type: String.self)),
        ("x", "Horizontal screen X coordinate in pixels", DynamicGenerationSchema(type: Double.self)),
        ("y", "Vertical screen Y coordinate in pixels", DynamicGenerationSchema(type: Double.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let action = (try? arguments.value(String.self, forProperty: "action")) ?? "move"
        let x = (try? arguments.value(Double.self, forProperty: "x")) ?? 0.0
        let y = (try? arguments.value(Double.self, forProperty: "y")) ?? 0.0
        let act: HidMouseAction
        switch action.lowercased() {
        case "click":    act = .leftClick
        case "rclick":   act = .rightClick
        case "dblclick": act = .dblClick
        default:         act = .move
        }
        let rep = BinaryIPC.hidMouse(action: act, x: x, y: y)
        trace("⚡ [mouse \(action) (\(Int(x)),\(Int(y))) \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body)")
        return rep.body
    }
}

@available(macOS 26.0, *)
struct TypeTextTool: Tool {
    let name = "type_text"
    let description = "Types a short text string into the currently focused macOS app using hardware-speed CGEvent."
    let parameters = makeSchema(name: "TypeTextArgs", props: [
        ("text", "Text to type into the active app", DynamicGenerationSchema(type: String.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let text = (try? arguments.value(String.self, forProperty: "text")) ?? ""
        let rep = BinaryIPC.hidKey(text: text)
        trace("⚡ [type_text \(String(format: "%.1f", rep.elapsedMs))ms] \"\(text.prefix(40))\" -> \(rep.body)")
        return rep.body
    }
}

@available(macOS 26.0, *)
struct OpenAppTool: Tool {
    let name = "open_app"
    let description = "Launches a macOS application by name. Set background=true to launch silently without stealing focus or showing UI."
    let parameters = makeSchema(name: "OpenAppArgs", props: [
        ("appName", "Application name without .app, such as Safari, Notes, Calculator, or Terminal", DynamicGenerationSchema(type: String.self)),
        ("background", "If true, launches hidden in the background without activating UI", DynamicGenerationSchema(type: Bool.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let name = (try? arguments.value(String.self, forProperty: "appName")) ?? ""
        let bg = (try? arguments.value(Bool.self, forProperty: "background")) ?? false
        let result: String = await MainActor.run {
            let candidates = [
                "/System/Applications/\(name).app",
                "/System/Applications/Utilities/\(name).app",
                "/Applications/\(name).app"
            ]
            for path in candidates where FileManager.default.fileExists(atPath: path) {
                let url = URL(fileURLWithPath: path)
                let cfg = NSWorkspace.OpenConfiguration()
                cfg.activates = !bg
                cfg.hides = bg
                NSWorkspace.shared.openApplication(at: url, configuration: cfg)
                return bg ? "Launched \(name) silently in background" : "Opened \(name) (\(path))"
            }
            return "App '\(name)' not found in standard macOS Applications folders."
        }
        trace("⚡ [open_app bg=\(bg)] \(result)")
        return result
    }
}

@available(macOS 26.0, *)
struct JitExecTool: Tool {
    let name = "run_native_c_jit"
    let description = "Compiles and runs a pure C11 snippet natively on Apple Silicon arm64 via clang + dlopen (~100ms compile, microsecond execution). Code must define: int agentic_action(char *out, size_t cap)."
    let parameters = makeSchema(name: "JitArgs", props: [
        ("cSource", "Complete C11 source code defining int agentic_action(char *out, size_t cap) returning 0 on success.", DynamicGenerationSchema(type: String.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let src = (try? arguments.value(String.self, forProperty: "cSource")) ?? ""
        let rep = BinaryIPC.jitExec(cSource: src)
        trace("⚡ [arm64_jit \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body.prefix(120))")
        return rep.body
    }
}

@available(macOS 26.0, *)
struct MemoryRegionsTool: Tool {
    let name = "inspect_memory_regions"
    let description = "Lists Mach VM mapped memory regions (address ranges and rwx permissions) for a target PID."
    let parameters = makeSchema(name: "MemRegionsArgs", props: [
        ("pid", "Process ID (PID) to inspect, or 0 for agenticd itself", DynamicGenerationSchema(type: Int.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let pid = (try? arguments.value(Int.self, forProperty: "pid")) ?? 0
        let rep = BinaryIPC.memRegions(pid: Int32(pid))
        trace("⚡ [mach_vm_regions pid=\(pid) \(String(format: "%.1f", rep.elapsedMs))ms] status=\(rep.status)")
        return String(rep.body.prefix(2500))
    }
}

@available(macOS 26.0, *)
struct ScreenCaptureTool: Tool {
    let name = "capture_screen_iosurface"
    let description = "Captures a live zero-copy GPU IOSurface frame via ScreenCaptureKit and runs Apple Neural Engine Vision OCR to return on-screen text with exact (x,y) screen pixel coordinates."
    let parameters = makeSchema(name: "EmptyArgs", props: [])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let res = await ScreenCaptureBridge.captureDisplaySummaryAndSurface(withOCR: true)
        trace("⚡ [ScreenCaptureKit+NeuralOCR] \(res.prefix(120))")
        return String(res.prefix(3500))
    }
}

@available(macOS 26.0, *)
struct ClipboardTool: Tool {
    let name = "clipboard_tool"
    let description = "Reads or writes the macOS system clipboard (NSPasteboard) instantaneously with zero UI."
    let parameters = makeSchema(name: "ClipboardArgs", props: [
        ("mode", "Either read or write", DynamicGenerationSchema(type: String.self)),
        ("text", "Text to copy when mode=write (ignored for read)", DynamicGenerationSchema(type: String.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let mode = (try? arguments.value(String.self, forProperty: "mode")) ?? "read"
        let text = (try? arguments.value(String.self, forProperty: "text")) ?? ""
        let res: String = await MainActor.run {
            let pb = NSPasteboard.general
            if mode.lowercased() == "write" {
                pb.clearContents()
                pb.setString(text, forType: .string)
                return "Copied \(text.count) chars to clipboard."
            }
            return pb.string(forType: .string) ?? "<clipboard empty>"
        }
        trace("⚡ [clipboard \(mode)] \(res.prefix(100))")
        return String(res.prefix(3000))
    }
}

@available(macOS 26.0, *)
struct SpotlightSearchTool: Tool {
    let name = "spotlight_search"
    let description = "Searches the Mac's native APFS Spotlight index (MDQuery) in milliseconds without opening Finder."
    let parameters = makeSchema(name: "SpotlightArgs", props: [
        ("query", "Filename or content keyword to search for", DynamicGenerationSchema(type: String.self))
    ])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let q = (try? arguments.value(String.self, forProperty: "query")) ?? ""
        let res = SpotlightBridge.search(query: q)
        trace("⚡ [spotlight '\(q)'] \(res.split(separator: "\n").count) match(es)")
        return String(res.prefix(3000))
    }
}

@available(macOS 26.0, *)
struct OSActivityTool: Tool {
    let name = "os_activity_context"
    let description = "Returns the live ring buffer of recent macOS app activations and launches so you know what app the user was just using."
    let parameters = makeSchema(name: "EmptyArgs", props: [])
    let trace: ToolTraceHandler

    func call(arguments: GeneratedContent) async throws -> String {
        let snap = OSActivityMonitor.shared.snapshot()
        trace("⚡ [os_activity] \(snap.split(separator: "\n").count) event(s)")
        return snap
    }
}
#endif

// MARK: - External OpenAI-Compatible Provider Brain (Ollama / LM Studio / Cloud via Keychain)

final class ExternalProviderBrain: @unchecked Sendable {
    private var messages: [[String: Any]] = []
    private let trace: ToolTraceHandler

    private static let systemPrompt = """
    You are AgenticOS, an OS-native autonomous hardware controller running on Apple Silicon macOS.
    Prefer ZERO-UI background actions first (run_apple_event, headless_press_button, headless_set_value, open_app with background=true, run_native_c_jit) so you act in milliseconds without disturbing the user's mouse or active window.
    Use mouse_action and type_text only when an app lacks Accessibility or Apple Event support.
    Keep your final spoken answer concise, clear, and grounded in exact tool output.
    """

    init(trace: @escaping ToolTraceHandler) {
        self.trace = trace
        reset()
    }

    func reset() {
        messages = [["role": "system", "content": Self.systemPrompt]]
    }

    private func toolDefinitions() -> [[String: Any]] {
        func fn(_ name: String, _ desc: String, _ props: [String: [String: Any]], _ req: [String]) -> [String: Any] {
            return [
                "type": "function",
                "function": [
                    "name": name,
                    "description": desc,
                    "parameters": [
                        "type": "object",
                        "properties": props,
                        "required": req
                    ]
                ]
            ]
        }
        return [
            fn("get_hardware_state", "Reads live Apple Silicon CPU, RAM, process count, SIP, and Accessibility telemetry from zero-copy mmap.", [:], []),
            fn("list_windows", "Lists all visible on-screen macOS windows with window ID, PID, app name, title, and pixel rectangle.", [:], []),
            fn("inspect_ui_tree", "Walks the native macOS AXUIElement Accessibility tree of a running app PID.", [
                "pid": ["type": "integer", "description": "Target macOS PID"],
                "depth": ["type": "integer", "description": "Tree depth 1..5"]
            ], ["pid"]),
            fn("headless_press_button", "Presses a button inside any background or foreground app via AXUIElementPerformAction without moving the mouse.", [
                "pid": ["type": "integer", "description": "Target macOS PID"],
                "target": ["type": "string", "description": "Button title or description substring"]
            ], ["pid", "target"]),
            fn("headless_set_value", "Injects text directly into a field of a background app via AXUIElementSetAttributeValue without stealing focus.", [
                "pid": ["type": "integer", "description": "Target macOS PID"],
                "target": ["type": "string", "description": "Field title, description, or role"],
                "value": ["type": "string", "description": "Text value to set"]
            ], ["pid", "target", "value"]),
            fn("run_apple_event", "Executes native macOS Apple Events (AppleScript) inside Finder, Notes, Mail, Safari, Calendar, Music headlessly.", [
                "script": ["type": "string", "description": "AppleScript command"]
            ], ["script"]),
            fn("open_app", "Launches a macOS app. Set background=true to launch hidden without stealing focus.", [
                "appName": ["type": "string", "description": "App name without .app"],
                "background": ["type": "boolean", "description": "Launch hidden in background"]
            ], ["appName"]),
            fn("mouse_action", "Moves or clicks cursor at screen pixel coordinates via CGEvent.", [
                "action": ["type": "string", "description": "move, click, rclick, or dblclick"],
                "x": ["type": "number"],
                "y": ["type": "number"]
            ], ["action", "x", "y"]),
            fn("type_text", "Types text into focused app via CGEvent.", [
                "text": ["type": "string"]
            ], ["text"]),
            fn("run_native_c_jit", "Compiles and runs pure C11 natively on Apple Silicon arm64. Must define: int agentic_action(char *out, size_t cap).", [
                "cSource": ["type": "string"]
            ], ["cSource"]),
            fn("inspect_memory_regions", "Lists Mach VM memory regions for a target PID (0 for agenticd).", [
                "pid": ["type": "integer"]
            ], ["pid"]),
            fn("capture_screen_iosurface", "Captures a zero-copy GPU IOSurface frame via ScreenCaptureKit + Apple Neural Engine Vision OCR with (x,y) screen coordinates.", [:], []),
            fn("clipboard_tool", "Reads or writes the macOS clipboard (NSPasteboard) with zero UI.", [
                "mode": ["type": "string", "description": "read or write"],
                "text": ["type": "string", "description": "Text when mode=write"]
            ], ["mode"]),
            fn("spotlight_search", "Searches the Mac APFS Spotlight index (MDQuery) in milliseconds without Finder.", [
                "query": ["type": "string"]
            ], ["query"]),
            fn("os_activity_context", "Returns recent macOS app switches and launches.", [:], [])
        ]
    }

    private func executeTool(name: String, args: [String: Any]) async -> String {
        switch name {
        case "get_hardware_state":
            if let tokens = BinaryIPC.readMmapTokens() {
                trace("⚡ [mmap <0.01ms] \(tokens)")
                return tokens
            }
            let rep = BinaryIPC.send(opcode: .getTokens)
            trace("⚡ [ipc \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body)")
            return rep.body

        case "list_windows":
            let rep = BinaryIPC.send(opcode: .listWindows)
            trace("⚡ [list_windows \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body.split(separator: "\n").count) window(s)")
            return String(rep.body.prefix(3500))

        case "inspect_ui_tree":
            let pid = (args["pid"] as? Int) ?? 0
            let depth = UInt32(max(1, min(5, (args["depth"] as? Int) ?? 3)))
            let rep = BinaryIPC.axTree(pid: Int32(pid), depth: depth)
            trace("⚡ [ax_tree pid=\(pid) \(String(format: "%.1f", rep.elapsedMs))ms] status=\(rep.status)")
            return String(rep.body.prefix(3500))

        case "headless_press_button":
            let pid = (args["pid"] as? Int) ?? 0
            let target = (args["target"] as? String) ?? ""
            let rep = BinaryIPC.axPress(pid: Int32(pid), target: target)
            trace("⚡ [headless_press pid=\(pid) '\(target)' \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body)")
            return rep.body

        case "headless_set_value":
            let pid = (args["pid"] as? Int) ?? 0
            let target = (args["target"] as? String) ?? ""
            let val = (args["value"] as? String) ?? ""
            let rep = BinaryIPC.axSetValue(pid: Int32(pid), target: target, value: val)
            trace("⚡ [headless_set_val pid=\(pid) '\(target)' \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body)")
            return rep.body

        case "run_apple_event":
            let src = (args["script"] as? String) ?? ""
            let t0 = CFAbsoluteTimeGetCurrent()
            let output: String = await MainActor.run {
                var errDict: NSDictionary?
                guard let script = NSAppleScript(source: src) else { return "Invalid AppleEvent script" }
                let res = script.executeAndReturnError(&errDict)
                if let err = errDict { return "AppleEvent error: \(err)" }
                return res.stringValue ?? "OK"
            }
            let ms = (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
            trace("⚡ [apple_event \(String(format: "%.1f", ms))ms] \(output.prefix(120))")
            return String(output.prefix(3000))

        case "open_app":
            let appName = (args["appName"] as? String) ?? ""
            let bg = (args["background"] as? Bool) ?? false
            let result: String = await MainActor.run {
                let candidates = [
                    "/System/Applications/\(appName).app",
                    "/System/Applications/Utilities/\(appName).app",
                    "/Applications/\(appName).app"
                ]
                for path in candidates where FileManager.default.fileExists(atPath: path) {
                    let url = URL(fileURLWithPath: path)
                    let cfg = NSWorkspace.OpenConfiguration()
                    cfg.activates = !bg
                    cfg.hides = bg
                    NSWorkspace.shared.openApplication(at: url, configuration: cfg)
                    return bg ? "Launched \(appName) silently in background" : "Opened \(appName) (\(path))"
                }
                return "App '\(appName)' not found."
            }
            trace("⚡ [open_app bg=\(bg)] \(result)")
            return result

        case "mouse_action":
            let action = (args["action"] as? String) ?? "move"
            let x = (args["x"] as? Double) ?? Double((args["x"] as? Int) ?? 0)
            let y = (args["y"] as? Double) ?? Double((args["y"] as? Int) ?? 0)
            let act: HidMouseAction
            switch action.lowercased() {
            case "click":    act = .leftClick
            case "rclick":   act = .rightClick
            case "dblclick": act = .dblClick
            default:         act = .move
            }
            let rep = BinaryIPC.hidMouse(action: act, x: x, y: y)
            trace("⚡ [mouse \(action) (\(Int(x)),\(Int(y))) \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body)")
            return rep.body

        case "type_text":
            let text = (args["text"] as? String) ?? ""
            let rep = BinaryIPC.hidKey(text: text)
            trace("⚡ [type_text \(String(format: "%.1f", rep.elapsedMs))ms] \"\(text.prefix(40))\" -> \(rep.body)")
            return rep.body

        case "run_native_c_jit":
            let src = (args["cSource"] as? String) ?? ""
            let rep = BinaryIPC.jitExec(cSource: src)
            trace("⚡ [arm64_jit \(String(format: "%.1f", rep.elapsedMs))ms] \(rep.body.prefix(120))")
            return rep.body

        case "inspect_memory_regions":
            let pid = (args["pid"] as? Int) ?? 0
            let rep = BinaryIPC.memRegions(pid: Int32(pid))
            trace("⚡ [mach_vm_regions pid=\(pid) \(String(format: "%.1f", rep.elapsedMs))ms] status=\(rep.status)")
            return String(rep.body.prefix(2500))

        case "capture_screen_iosurface":
            let res = await ScreenCaptureBridge.captureDisplaySummaryAndSurface(withOCR: true)
            trace("⚡ [ScreenCaptureKit+NeuralOCR] \(res.prefix(120))")
            return String(res.prefix(3500))

        case "clipboard_tool":
            let mode = (args["mode"] as? String) ?? "read"
            let text = (args["text"] as? String) ?? ""
            let res: String = await MainActor.run {
                let pb = NSPasteboard.general
                if mode.lowercased() == "write" {
                    pb.clearContents()
                    pb.setString(text, forType: .string)
                    return "Copied \(text.count) chars to clipboard."
                }
                return pb.string(forType: .string) ?? "<clipboard empty>"
            }
            trace("⚡ [clipboard \(mode)] \(res.prefix(100))")
            return String(res.prefix(3000))

        case "spotlight_search":
            let q = (args["query"] as? String) ?? ""
            let res = SpotlightBridge.search(query: q)
            trace("⚡ [spotlight '\(q)'] \(res.split(separator: "\n").count) match(es)")
            return String(res.prefix(3000))

        case "os_activity_context":
            let snap = OSActivityMonitor.shared.snapshot()
            trace("⚡ [os_activity] \(snap.split(separator: "\n").count) event(s)")
            return snap

        default:
            return "Unknown tool: \(name)"
        }
    }

    func respond(to prompt: String, endpoint: String, model: String, token: String) async -> String {
        guard let url = URL(string: endpoint) else {
            return "Invalid provider endpoint URL in Keychain Settings."
        }
        messages.append(["role": "user", "content": prompt])

        for _ in 0..<6 {
            var req = URLRequest(url: url)
            req.httpMethod = "POST"
            req.timeoutInterval = 45
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            if !token.isEmpty {
                req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
            }
            let payload: [String: Any] = [
                "model": model,
                "messages": messages,
                "tools": toolDefinitions(),
                "tool_choice": "auto"
            ]
            guard let bodyData = try? JSONSerialization.data(withJSONObject: payload) else {
                return "Failed to encode request payload."
            }
            req.httpBody = bodyData

            do {
                let (data, response) = try await URLSession.shared.data(for: req)
                if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                    let errTxt = String(data: data, encoding: .utf8) ?? "HTTP \(http.statusCode)"
                    return "Provider HTTP \(http.statusCode): \(errTxt.prefix(240))"
                }
                guard let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let choices = root["choices"] as? [[String: Any]],
                      let first = choices.first,
                      let msg = first["message"] as? [String: Any] else {
                    return "Unexpected provider response format."
                }

                if let toolCalls = msg["tool_calls"] as? [[String: Any]], !toolCalls.isEmpty {
                    messages.append(msg)
                    for tc in toolCalls {
                        let tcId = (tc["id"] as? String) ?? UUID().uuidString
                        let fnObj = (tc["function"] as? [String: Any]) ?? [:]
                        let fnName = (fnObj["name"] as? String) ?? ""
                        var fnArgs: [String: Any] = [:]
                        if let argStr = fnObj["arguments"] as? String,
                           let argData = argStr.data(using: .utf8),
                           let parsed = try? JSONSerialization.jsonObject(with: argData) as? [String: Any] {
                            fnArgs = parsed
                        }
                        let toolResult = await executeTool(name: fnName, args: fnArgs)
                        messages.append([
                            "role": "tool",
                            "tool_call_id": tcId,
                            "content": toolResult
                        ])
                    }
                    continue
                }

                let text = (msg["content"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                messages.append(["role": "assistant", "content": text])
                return text.isEmpty ? "Done." : text
            } catch {
                return "Provider network error: \(error.localizedDescription)"
            }
        }
        return "Completed tool steps."
    }
}

// MARK: - Persistent Autonomous Brain Manager

final class AgenticBrainManager: @unchecked Sendable {
    #if canImport(FoundationModels)
    @available(macOS 26.0, *)
    private var sessionStorage: Any?
    #endif
    private let externalBrain: ExternalProviderBrain
    private let trace: ToolTraceHandler

    init(trace: @escaping ToolTraceHandler) {
        self.trace = trace
        self.externalBrain = ExternalProviderBrain(trace: trace)
        resetSession()
    }

    static func loadExternalConfig() -> (enabled: Bool, endpoint: String, model: String, token: String) {
        let ep = (KeychainStore.load(account: "endpoint") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let mod = (KeychainStore.load(account: "model") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let tok = (KeychainStore.load(account: "token") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let useExt = (KeychainStore.load(account: "use_external") ?? "0") == "1"
        return (useExt && !ep.isEmpty && !mod.isEmpty, ep, mod, tok)
    }

    static func availabilityLabel() -> String {
        let ext = loadExternalConfig()
        if ext.enabled {
            return "External Provider (\(ext.model) • 15 Native Tools)"
        }
        #if canImport(FoundationModels)
        if #available(macOS 26.0, *) {
            if case .available = SystemLanguageModel.default.availability {
                return "Apple FoundationModels (On-Device • 15 Native Tools)"
            }
        }
        #endif
        if !ext.endpoint.isEmpty && !ext.model.isEmpty {
            return "Fallback Provider (\(ext.model) • 15 Native Tools)"
        }
        return "Direct Native Mode"
    }

    func resetSession() {
        externalBrain.reset()
        #if canImport(FoundationModels)
        if #available(macOS 26.0, *) {
            guard case .available = SystemLanguageModel.default.availability else {
                sessionStorage = nil
                return
            }
            let tools: [any Tool] = [
                HardwareStateTool(trace: trace),
                ListWindowsTool(trace: trace),
                InspectUITreeTool(trace: trace),
                HeadlessPressTool(trace: trace),
                HeadlessSetValueTool(trace: trace),
                AppleEventTool(trace: trace),
                MouseActionTool(trace: trace),
                TypeTextTool(trace: trace),
                OpenAppTool(trace: trace),
                JitExecTool(trace: trace),
                MemoryRegionsTool(trace: trace),
                ScreenCaptureTool(trace: trace),
                ClipboardTool(trace: trace),
                SpotlightSearchTool(trace: trace),
                OSActivityTool(trace: trace)
            ]
            let instructions = """
            You are AgenticOS, an OS-native autonomous hardware controller running on Apple Silicon macOS.
            Prefer ZERO-UI background actions first (run_apple_event, headless_press_button, headless_set_value, open_app with background=true, run_native_c_jit) so you act in milliseconds without disturbing the user's mouse or active window.
            Use mouse_action and type_text only when an app lacks Accessibility or Apple Event support.
            Keep your final spoken answer concise, clear, and grounded in exact tool output.
            """
            let sess = LanguageModelSession(tools: tools, instructions: instructions)
            sess.prewarm()
            sessionStorage = sess
        }
        #endif
    }

    func respond(to prompt: String) async -> String? {
        let ext = await Task.detached(priority: .userInitiated) {
            Self.loadExternalConfig()
        }.value

        if ext.enabled {
            return await externalBrain.respond(to: prompt, endpoint: ext.endpoint, model: ext.model, token: ext.token)
        }

        #if canImport(FoundationModels)
        if #available(macOS 26.0, *) {
            if sessionStorage == nil { resetSession() }
            if let sess = sessionStorage as? LanguageModelSession {
                do {
                    let reply = try await sess.respond(to: prompt)
                    return reply.content.trimmingCharacters(in: .whitespacesAndNewlines)
                } catch {
                    resetSession()
                    return "Session refreshed after error: \(error.localizedDescription)"
                }
            }
        }
        #endif

        if !ext.endpoint.isEmpty && !ext.model.isEmpty {
            return await externalBrain.respond(to: prompt, endpoint: ext.endpoint, model: ext.model, token: ext.token)
        }
        return nil
    }
}
