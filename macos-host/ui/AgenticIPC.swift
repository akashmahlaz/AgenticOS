import Foundation
import Cocoa
@preconcurrency import ScreenCaptureKit
import Vision
import CoreServices
import CoreVideo
import CoreMedia
import IOSurface
import Security
import Darwin

// MARK: - Zero-MCP Binary IPC & Zero-Copy mmap Reader (matches include/agentic_shm.h)

let kAgenticSockPath = "/tmp/agenticos.sock"
let kAgenticShmPath  = "/tmp/agenticos_state.mmap"
let kAgenticIpcMagic: UInt32 = 0x41474950 // "AGIP"
let kAgenticShmMagic: UInt64 = 0x41474E544F533031 // "AGNTOS01"

enum AgenticOpcode: UInt16 {
    case ping        = 0x01
    case getTokens   = 0x03
    case listWindows = 0x04
    case memRead     = 0x05
    case jitExec     = 0x06
    case memWrite    = 0x07
    case memRegions  = 0x08
    case axTree      = 0x09
    case hidMouse    = 0x0A
    case hidKey      = 0x0B
    case surface     = 0x0C
    case axPress     = 0x0D
    case axSetVal    = 0x0E
    case shutdown    = 0xFF
}

enum HidMouseAction: UInt32 {
    case move       = 1
    case leftClick  = 2
    case rightClick = 3
    case dblClick   = 4
}

struct BinaryIPC {
    /// Zero-copy read of the compact token stream from /tmp/agenticos_state.mmap
    static func readMmapTokens() -> String? {
        let fd = Darwin.open(kAgenticShmPath, O_RDONLY)
        guard fd >= 0 else { return nil }
        defer { Darwin.close(fd) }

        var st = stat()
        guard fstat(fd, &st) == 0, st.st_size >= 1024 else { return nil }
        let mapSize = Int(st.st_size)

        guard let raw = Darwin.mmap(nil, mapSize, PROT_READ, MAP_SHARED, fd, 0),
              raw != MAP_FAILED else { return nil }
        defer { Darwin.munmap(raw, mapSize) }

        let magic = raw.load(fromByteOffset: 0, as: UInt64.self)
        guard magic == kAgenticShmMagic else { return nil }

        // token_stream is the final 1024-byte char array in AgenticSharedState
        let tokenOffset = mapSize - 1024
        guard tokenOffset > 0 else { return nil }
        let ptr = raw.advanced(by: tokenOffset).assumingMemoryBound(to: CChar.self)
        let str = String(cString: ptr)
        return str.isEmpty ? nil : str
    }

    static func send(opcode: AgenticOpcode, payload: Data = Data()) -> (status: UInt16, body: String, elapsedMs: Double) {
        let t0 = CFAbsoluteTimeGetCurrent()
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { return (6, "socket() failed", 0) }
        defer { Darwin.close(fd) }

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let pathBytes = Array(kAgenticSockPath.utf8CString)
        withUnsafeMutablePointer(to: &addr.sun_path.0) { ptr in
            pathBytes.withUnsafeBufferPointer { buf in
                ptr.initialize(from: buf.baseAddress!, count: min(buf.count, 104))
            }
        }

        let connectRes = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard connectRes == 0 else {
            return (6, "agenticd offline (run ./scripts/install.sh)", 0)
        }

        var hdr = Data(capacity: 16)
        var magic = kAgenticIpcMagic.littleEndian
        var op    = opcode.rawValue.littleEndian
        var st: UInt16 = 0
        var plen  = UInt32(payload.count).littleEndian
        var resv: UInt32 = 0
        hdr.append(Data(bytes: &magic, count: 4))
        hdr.append(Data(bytes: &op, count: 2))
        hdr.append(Data(bytes: &st, count: 2))
        hdr.append(Data(bytes: &plen, count: 4))
        hdr.append(Data(bytes: &resv, count: 4))

        _ = hdr.withUnsafeBytes { Darwin.write(fd, $0.baseAddress!, 16) }
        if !payload.isEmpty {
            _ = payload.withUnsafeBytes { Darwin.write(fd, $0.baseAddress!, payload.count) }
        }

        var repHdr = [UInt8](repeating: 0, count: 16)
        guard Darwin.read(fd, &repHdr, 16) == 16 else { return (6, "short IPC header", 0) }

        let repStatus = repHdr.withUnsafeBytes { $0.load(fromByteOffset: 6, as: UInt16.self).littleEndian }
        let repLen    = Int(repHdr.withUnsafeBytes { $0.load(fromByteOffset: 8, as: UInt32.self).littleEndian })
        let elapsed   = (CFAbsoluteTimeGetCurrent() - t0) * 1000.0
        guard repLen > 0, repLen <= 65536 else { return (repStatus, "", elapsed) }

        var buf = [UInt8](repeating: 0, count: repLen)
        var got = 0
        while got < repLen {
            let r = Darwin.read(fd, &buf[got], repLen - got)
            if r <= 0 { break }
            got += r
        }
        let text = String(bytes: buf[0..<got], encoding: .utf8) ?? "<binary \(got) bytes>"
        return (repStatus, text, elapsed)
    }

    static func axTree(pid: Int32, depth: UInt32 = 3) -> (status: UInt16, body: String, elapsedMs: Double) {
        var payload = Data()
        var p = pid.littleEndian
        var d = depth.littleEndian
        payload.append(Data(bytes: &p, count: 4))
        payload.append(Data(bytes: &d, count: 4))
        return send(opcode: .axTree, payload: payload)
    }

    static func memRegions(pid: Int32, maxRegions: UInt32 = 32) -> (status: UInt16, body: String, elapsedMs: Double) {
        var payload = Data()
        var p = pid.littleEndian
        var m = maxRegions.littleEndian
        payload.append(Data(bytes: &p, count: 4))
        payload.append(Data(bytes: &m, count: 4))
        return send(opcode: .memRegions, payload: payload)
    }

    static func hidMouse(action: HidMouseAction, x: Double, y: Double) -> (status: UInt16, body: String, elapsedMs: Double) {
        var payload = Data(capacity: 24)
        var act = action.rawValue.littleEndian
        var resv: UInt32 = 0
        var xv = x
        var yv = y
        payload.append(Data(bytes: &act, count: 4))
        payload.append(Data(bytes: &resv, count: 4))
        payload.append(Data(bytes: &xv, count: 8))
        payload.append(Data(bytes: &yv, count: 8))
        return send(opcode: .hidMouse, payload: payload)
    }

    static func hidKey(text: String) -> (status: UInt16, body: String, elapsedMs: Double) {
        let bytes = Array(text.utf8.prefix(128))
        var payload = Data(capacity: 16 + bytes.count)
        var keycode: UInt16 = 0
        var tlen = UInt16(bytes.count).littleEndian
        var resv: UInt32 = 0
        var flags: UInt64 = 0
        payload.append(Data(bytes: &keycode, count: 2))
        payload.append(Data(bytes: &tlen, count: 2))
        payload.append(Data(bytes: &resv, count: 4))
        payload.append(Data(bytes: &flags, count: 8))
        payload.append(contentsOf: bytes)
        return send(opcode: .hidKey, payload: payload)
    }

    static func jitExec(cSource: String) -> (status: UInt16, body: String, elapsedMs: Double) {
        return send(opcode: .jitExec, payload: Data(cSource.utf8))
    }

    static func axPress(pid: Int32, target: String) -> (status: UInt16, body: String, elapsedMs: Double) {
        var payload = Data(capacity: 132)
        var p = pid.littleEndian
        payload.append(Data(bytes: &p, count: 4))
        var tbuf = [UInt8](repeating: 0, count: 128)
        let tb = Array(target.utf8.prefix(127))
        for i in 0..<tb.count { tbuf[i] = tb[i] }
        payload.append(contentsOf: tbuf)
        return send(opcode: .axPress, payload: payload)
    }

    static func axSetValue(pid: Int32, target: String, value: String) -> (status: UInt16, body: String, elapsedMs: Double) {
        var payload = Data(capacity: 388)
        var p = pid.littleEndian
        payload.append(Data(bytes: &p, count: 4))
        var tbuf = [UInt8](repeating: 0, count: 128)
        let tb = Array(target.utf8.prefix(127))
        for i in 0..<tb.count { tbuf[i] = tb[i] }
        var vbuf = [UInt8](repeating: 0, count: 256)
        let vb = Array(value.utf8.prefix(255))
        for i in 0..<vb.count { vbuf[i] = vb[i] }
        payload.append(contentsOf: tbuf)
        payload.append(contentsOf: vbuf)
        return send(opcode: .axSetVal, payload: payload)
    }
}

// MARK: - Live ScreenCaptureKit Zero-Copy IOSurface + Apple Neural Engine Vision OCR

struct ScreenCaptureBridge {
    static func captureDisplaySummaryAndSurface(withOCR: Bool = true) async -> String {
        do {
            let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
            guard let display = content.displays.first else {
                return "ScreenCaptureKit: no active display found"
            }
            let filter = SCContentFilter(display: display, excludingWindows: [])
            let cfg = SCStreamConfiguration()
            cfg.width = Int(display.width)
            cfg.height = Int(display.height)
            cfg.pixelFormat = kCVPixelFormatType_32BGRA

            let sample = try await SCScreenshotManager.captureSampleBuffer(contentFilter: filter, configuration: cfg)
            var surfaceDesc = "no_surface"
            var ocrLines: [String] = []

            if let pb = CMSampleBufferGetImageBuffer(sample) {
                if let surfRef = CVPixelBufferGetIOSurface(pb)?.takeUnretainedValue() {
                    let sid = IOSurfaceGetID(surfRef)
                    let w = IOSurfaceGetWidth(surfRef)
                    let h = IOSurfaceGetHeight(surfRef)
                    surfaceDesc = "IOSurfaceID=\(sid) (\(w)x\(h) BGRA zero-copy)"
                }

                if withOCR {
                    let dispW = Double(display.width)
                    let dispH = Double(display.height)
                    let req = VNRecognizeTextRequest()
                    req.recognitionLevel = .fast
                    req.usesLanguageCorrection = false
                    let handler = VNImageRequestHandler(cvPixelBuffer: pb, orientation: .up, options: [:])
                    try? handler.perform([req])
                    if let results = req.results {
                        for obs in results.prefix(40) {
                            if let top = obs.topCandidates(1).first {
                                let box = obs.boundingBox
                                let cx = Int(box.midX * dispW)
                                let cy = Int((1.0 - box.midY) * dispH)
                                ocrLines.append("(\(cx),\(cy)) \(top.string)")
                            }
                        }
                    }
                }
            }

            let header = "Displays=\(content.displays.count) | Apps=\(content.applications.count) | Windows=\(content.windows.count) | \(surfaceDesc)"
            if ocrLines.isEmpty {
                return header
            }
            return "\(header)\n--- Neural OCR (x,y text) ---\n" + ocrLines.joined(separator: "\n")
        } catch {
            return "ScreenCaptureKit error: \(error.localizedDescription) (Grant Screen Recording in System Settings)"
        }
    }
}

// MARK: - Native Zero-UI Spotlight Index Search (CoreServices MDQuery)

struct SpotlightBridge {
    static func search(query: String, limit: Int = 15) -> String {
        let escaped = query.replacingOccurrences(of: "\"", with: "\\\"")
        let mdExpr = "kMDItemDisplayName == \"*\(escaped)*\"cd || kMDItemTextContent == \"*\(escaped)*\"cd"
        guard let mdQuery = MDQueryCreate(kCFAllocatorDefault, mdExpr as CFString, nil, nil) else {
            return "Spotlight query creation failed"
        }
        MDQuerySetMaxCount(mdQuery, limit)
        MDQueryExecute(mdQuery, CFOptionFlags(kMDQuerySynchronous.rawValue))
        let count = min(MDQueryGetResultCount(mdQuery), limit)
        if count == 0 {
            return "No Spotlight matches for '\(query)'"
        }
        var paths: [String] = []
        for i in 0..<count {
            guard let rawPtr = MDQueryGetResultAtIndex(mdQuery, i) else { continue }
            let item = Unmanaged<MDItem>.fromOpaque(rawPtr).takeUnretainedValue()
            if let path = MDItemCopyAttribute(item, kMDItemPath) as? String {
                paths.append(path)
            }
        }
        return paths.joined(separator: "\n")
    }
}

// MARK: - Live macOS Activity Monitor (App Switch & Launch Ring Buffer)

final class OSActivityMonitor: @unchecked Sendable {
    static let shared = OSActivityMonitor()
    private let lock = NSLock()
    private var events: [String] = []
    private var started = false

    func start() {
        lock.lock()
        if started { lock.unlock(); return }
        started = true
        lock.unlock()

        let nc = NSWorkspace.shared.notificationCenter
        nc.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { [weak self] note in
            if let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication {
                let name = app.localizedName ?? "Unknown"
                self?.record("ACTIVATED \(name) (pid=\(app.processIdentifier))")
            }
        }
        nc.addObserver(forName: NSWorkspace.didLaunchApplicationNotification, object: nil, queue: .main) { [weak self] note in
            if let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication {
                let name = app.localizedName ?? "Unknown"
                self?.record("LAUNCHED \(name) (pid=\(app.processIdentifier))")
            }
        }
    }

    private func record(_ entry: String) {
        let df = DateFormatter()
        df.dateFormat = "HH:mm:ss"
        let line = "[\(df.string(from: Date()))] \(entry)"
        lock.lock()
        events.append(line)
        if events.count > 12 { events.removeFirst(events.count - 12) }
        lock.unlock()
    }

    func snapshot() -> String {
        lock.lock()
        let copy = events
        lock.unlock()
        if copy.isEmpty {
            if let front = NSWorkspace.shared.frontmostApplication {
                return "Frontmost: \(front.localizedName ?? "Unknown") (pid=\(front.processIdentifier))"
            }
            return "No recent app events recorded yet."
        }
        return copy.joined(separator: "\n")
    }
}

// MARK: - Native macOS Keychain Provider Store (Off-Main-Thread Safe)

struct KeychainStore {
    private static let service = "com.agenticos.provider"

    static func save(account: String, value: String) -> Bool {
        let data = Data(value.utf8)
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account
        ]
        SecItemDelete(query as CFDictionary)
        guard !value.isEmpty else { return true }
        var addQuery = query
        addQuery[kSecValueData as String] = data
        return SecItemAdd(addQuery as CFDictionary, nil) == errSecSuccess
    }

    static func load(account: String) -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        guard status == errSecSuccess, let data = item as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }
}
