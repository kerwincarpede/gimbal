import AppKit
import ApplicationServices
import Foundation

// Disposable lab executable. Only explicitly identified fixture windows are eligible.
struct ProbeError: Error, CustomStringConvertible { let description: String }
func fail(_ message: String) -> ProbeError { ProbeError(description: message) }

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
    var size = CGSize.zero
    guard CFGetTypeID(raw) == AXValueGetTypeID(),
          AXValueGetValue(raw as! AXValue, .cgSize, &size) else { throw fail("Unreadable size") }
    return size
}

struct Journal: Codable {
    let bundle: String
    let identifier: String
    let bounds: CGRect
}

func run() throws {
    let args = Array(CommandLine.arguments.dropFirst())
    if args == ["preflight"] {
        print("AX trusted:", AXIsProcessTrusted(), "Screen Recording granted:", CGPreflightScreenCaptureAccess())
        return
    }
    guard args.count == 5, ["park","restore"].contains(args[0]), let pid = Int32(args[1]),
          let app = NSRunningApplication(processIdentifier: pid),
          let bundle = app.bundleIdentifier, bundle == "org.nimble.DeskProbeFixture",
          !args[2].isEmpty, args[4] == "--controlled-session",
          AXIsProcessTrusted(), !CGPreflightScreenCaptureAccess() else {
        throw fail("Use preflight, or park|restore FIXTURE_PID AX_IDENTIFIER JOURNAL --controlled-session with AX granted and Screen Recording disabled")
    }
    let windows = try attribute(AXUIElementCreateApplication(pid), kAXWindowsAttribute) as? [AXUIElement] ?? []
    let matches = windows.filter { (try? attribute($0, kAXIdentifierAttribute) as? String) == args[2] }
    guard matches.count == 1, let window = matches.first,
          try attribute(window, kAXMinimizedAttribute) as? Bool == false else {
        throw fail("Missing, ambiguous or minimised window")
    }
    let journal = URL(fileURLWithPath: args[3])
    var target: CGPoint
    if args[0] == "park" {
        let bounds = CGRect(origin: try position(window), size: try size(window))
        let main = CGDisplayBounds(CGMainDisplayID())
        guard main.contains(bounds) else { throw fail("Fixture must begin on main display") }
        try JSONEncoder().encode(Journal(bundle: bundle, identifier: args[2], bounds: bounds))
            .write(to: journal, options: .withoutOverwriting)
        target = CGPoint(x: main.minX - bounds.width - 64, y: bounds.minY)
    } else {
        let record = try JSONDecoder().decode(Journal.self, from: Data(contentsOf: journal))
        guard record.identifier == args[2], record.bundle == bundle else { throw fail("Journal mismatch") }
        let main = CGDisplayBounds(CGMainDisplayID())
        target = main.contains(record.bounds) ? record.bounds.origin : CGPoint(x: main.minX + 32, y: main.minY + 64)
    }
    let expected = target
    guard let value = AXValueCreate(.cgPoint, &target),
          AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, value) == .success,
          try position(window) == expected else { throw fail("Move not confirmed. Retain journal for recovery.") }
    print("Observed position:", expected)
}

do { try run() } catch { FileHandle.standardError.write(Data("\(error)\n".utf8)); exit(1) }
