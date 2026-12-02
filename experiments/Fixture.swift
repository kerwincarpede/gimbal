import AppKit
import Foundation

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let commandPath = ProcessInfo.processInfo.environment["NIMBLE_FIXTURE_COMMAND_FILE"]
var windows = [NSWindow]()
func emit(_ value: [String: Any]) {
    if let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]) {
        FileHandle.standardOutput.write(data + Data("\n".utf8))
    }
}
for (index, identifier) in ["fixture-a", "fixture-b", "user-minimised"].enumerated() {
    let window = NSWindow(contentRect: NSRect(x: 60 + 50 * index, y: 90 + 40 * index, width: 320, height: 200),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
    window.title = "Desk recovery fixture"
    window.setAccessibilityIdentifier(identifier)
    window.collectionBehavior = [.fullScreenPrimary]
    let label = NSTextField(labelWithString: identifier)
    label.frame.origin = NSPoint(x: 24, y: 24)
    window.contentView?.addSubview(label)
    window.makeKeyAndOrderFront(nil)
    if identifier == "user-minimised" { window.miniaturize(nil) }
    windows.append(window)
}
func snapshot() -> [[String: Any]] {
    windows.map { window in
        ["id": window.accessibilityIdentifier(), "bounds": [window.frame.origin.x, window.frame.origin.y, window.frame.width, window.frame.height],
         "minimised": window.isMiniaturized, "fullscreen": window.styleMask.contains(.fullScreen), "visible": window.isVisible]
    }
}
var last = ""
let observer = Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { _ in
    if let commandPath, let data = FileManager.default.contents(atPath: commandPath),
       let command = String(data: data, encoding: .utf8) {
        try? FileManager.default.removeItem(atPath: commandPath)
        let first = windows[0]
        if command == "fullscreen-on" && !first.styleMask.contains(.fullScreen) {
            first.makeKeyAndOrderFront(nil)
            app.activate(ignoringOtherApps: true)
            first.toggleFullScreen(nil)
        } else if command == "fullscreen-off" && first.styleMask.contains(.fullScreen) {
            first.toggleFullScreen(nil)
        }
        emit(["event": "command", "command": command])
    }
    let current = snapshot()
    let encoded = String(data: (try? JSONSerialization.data(withJSONObject: current, options: [.sortedKeys])) ?? Data(), encoding: .utf8) ?? ""
    if encoded != last {
        emit(["event": "geometry", "windows": current])
        last = encoded
    }
}
for name in [NSWorkspace.willSleepNotification, NSWorkspace.didWakeNotification, NSWorkspace.screensDidSleepNotification, NSWorkspace.screensDidWakeNotification] {
    NSWorkspace.shared.notificationCenter.addObserver(forName: name, object: nil, queue: .main) { notification in
        emit(["event": "power", "name": notification.name.rawValue, "windows": snapshot()])
    }
}
app.run()
