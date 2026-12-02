import AppKit
import ApplicationServices
import Foundation

// Disposable experiment only. Never enumerates or moves an unrelated app's windows.
struct ProbeError: Error, CustomStringConvertible { let description: String }
func fail(_ message: String) -> ProbeError { ProbeError(description: message) }
func emit(_ value: [String: Any]) {
    if let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]) {
        FileHandle.standardOutput.write(data + Data("\n".utf8))
    }
}
func attribute(_ element: AXUIElement, _ name: String) throws -> CFTypeRef {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success,
          let value else { throw fail("Unreadable attribute: " + name) }
    return value
}
func position(_ window: AXUIElement) throws -> CGPoint {
    let raw = try attribute(window, kAXPositionAttribute)
    var point = CGPoint.zero
    guard CFGetTypeID(raw) == AXValueGetTypeID(),
          AXValueGetValue(raw as! AXValue, .cgPoint, &point) else { throw fail("Unreadable position") }
    return point
}
func size(_ window: AXUIElement) throws -> CGSize {
    let raw = try attribute(window, kAXSizeAttribute)
    var value = CGSize.zero
    guard CFGetTypeID(raw) == AXValueGetTypeID(),
          AXValueGetValue(raw as! AXValue, .cgSize, &value) else { throw fail("Unreadable size") }
    return value
}
func setPosition(_ window: AXUIElement, _ point: CGPoint) -> AXError {
    var point = point
    guard let value = AXValueCreate(.cgPoint, &point) else { return .failure }
    return AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, value)
}
func setSize(_ window: AXUIElement, _ size: CGSize) -> AXError {
    var size = size
    guard let value = AXValueCreate(.cgSize, &size) else { return .failure }
    return AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, value)
}
func windows(_ pid: Int32) throws -> [AXUIElement] {
    guard let app = NSRunningApplication(processIdentifier: pid),
          app.bundleIdentifier == "org.nimble.DeskProbeFixture" else { throw fail("Not the disposable fixture") }
    guard AXIsProcessTrusted(), !CGPreflightScreenCaptureAccess() else {
        throw fail("Require Accessibility granted and Screen Recording denied")
    }
    return try attribute(AXUIElementCreateApplication(pid), kAXWindowsAttribute) as? [AXUIElement] ?? []
}
func find(_ windows: [AXUIElement], _ identifier: String) throws -> AXUIElement {
    let matches = windows.filter { (try? attribute($0, kAXIdentifierAttribute) as? String) == identifier }
    guard matches.count == 1, let window = matches.first else { throw fail("Missing or ambiguous fixture identifier: " + identifier) }
    return window
}
func minimised(_ window: AXUIElement) throws -> Bool {
    guard let value = try attribute(window, kAXMinimizedAttribute) as? Bool else { throw fail("Unreadable minimised state") }
    return value
}
func inspect(_ windows: [AXUIElement]) throws -> [[String: Any]] {
    try ["fixture-a", "fixture-b", "user-minimised"].map { identifier in
        let window = try find(windows, identifier)
        let point = try position(window), size = try size(window)
        return ["id": identifier, "title": try attribute(window, kAXTitleAttribute) as? String ?? "",
                "bounds": [point.x, point.y, size.width, size.height], "minimised": try minimised(window)]
    }
}
struct Journal: Codable {
    let bundle: String
    let fixturePid: Int32
    let identifier: String
    let bounds: CGRect
    let display: UInt32
}
func run() throws {
    let args = Array(CommandLine.arguments.dropFirst())
    if args == ["preflight"] || args == ["request-access"] {
        if args[0] == "request-access" {
            let options = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
            _ = AXIsProcessTrustedWithOptions(options)
        }
        emit(["event": "preflight", "ax": AXIsProcessTrusted(), "screenRecording": CGPreflightScreenCaptureAccess(), "pid": ProcessInfo.processInfo.processIdentifier])
        return
    }
    guard args.count == 4, let pid = Int32(args[1]), args[3] == "--controlled-session",
          ["parkhold", "restoreall", "inspect"].contains(args[0]) else {
        throw fail("Use preflight|request-access, or parkhold|restoreall|inspect FIXTURE_PID JOURNAL_DIRECTORY --controlled-session")
    }
    let session = URL(fileURLWithPath: args[2], isDirectory: true)
    let all = try windows(pid)
    emit(["event": "before", "windows": try inspect(all)])
    guard try minimised(find(all, "user-minimised")) else { throw fail("Third fixture must remain user-minimised") }
    if args[0] == "inspect" { return }
    let display = CGMainDisplayID(), main = CGDisplayBounds(display)
    if args[0] == "parkhold" {
        try FileManager.default.createDirectory(at: session, withIntermediateDirectories: false)
        // Journal both visible windows before attempting either move.
        for id in ["fixture-a", "fixture-b"] {
            let window = try find(all, id)
            guard try !minimised(window) else { throw fail("Refusing to move a minimised fixture") }
            let bounds = CGRect(origin: try position(window), size: try size(window))
            guard main.contains(bounds) else { throw fail("Fixture must begin on the main display") }
            let record = Journal(bundle: "org.nimble.DeskProbeFixture", fixturePid: pid, identifier: id, bounds: bounds, display: display)
            try JSONEncoder().encode(record).write(to: session.appendingPathComponent(id + ".json"), options: .withoutOverwriting)
        }
        for id in ["fixture-a", "fixture-b"] {
            let window = try find(all, id), bounds = CGRect(origin: try position(window), size: try size(window))
            let target = CGPoint(x: main.minX - bounds.width - 64, y: bounds.minY)
            let result = setPosition(window, target)
            Thread.sleep(forTimeInterval: 0.2)
            let observed = try position(window)
            emit(["event": "park-attempt", "id": id, "requested": [target.x, target.y], "observed": [observed.x, observed.y], "axResult": result.rawValue, "confirmed": observed == target])
        }
        emit(["event": "holding", "windows": try inspect(all), "pid": ProcessInfo.processInfo.processIdentifier])
        try Data("\(ProcessInfo.processInfo.processIdentifier)".utf8).write(to: session.appendingPathComponent("holding.pid"))
        // A real live manager process can now be force-quit. Journals survive SIGKILL.
        while true { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.2)) }
    }
    var confirmed = true
    for id in ["fixture-a", "fixture-b"] {
        let record = try JSONDecoder().decode(Journal.self, from: Data(contentsOf: session.appendingPathComponent(id + ".json")))
        guard record.fixturePid == pid, record.identifier == id, record.bundle == "org.nimble.DeskProbeFixture" else { throw fail("Journal identity mismatch") }
        let window = try find(all, id)
        guard try !minimised(window) else { throw fail("Refusing to change a user-minimised window") }
        let target = main.contains(record.bounds) ? record.bounds.origin : CGPoint(x: main.minX + 32, y: main.minY + 64)
        let resizeResult = setSize(window, record.bounds.size)
        let moveResult = setPosition(window, target)
        Thread.sleep(forTimeInterval: 0.2)
        let observed = try position(window), observedSize = try size(window)
        let exact = moveResult == .success && resizeResult == .success && observed == target && observedSize == record.bounds.size
        confirmed = confirmed && exact
        emit(["event": "restore", "id": id, "requested": [target.x, target.y], "observed": [observed.x, observed.y], "size": [observedSize.width, observedSize.height], "moveResult": moveResult.rawValue, "resizeResult": resizeResult.rawValue, "confirmed": exact, "fallback": target != record.bounds.origin])
    }
    emit(["event": "after", "windows": try inspect(all)])
    guard confirmed else { throw fail("Restore not confirmed. Retain journals; fixture remains disposable.") }
}
do { try run() } catch { emit(["event": "error", "message": String(describing: error)]); exit(1) }
