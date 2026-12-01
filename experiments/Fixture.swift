import AppKit

let app = NSApplication.shared
app.setActivationPolicy(.regular)
var windows = [NSWindow]()
for (index, identifier) in ["fixture-a", "fixture-b", "user-minimised"].enumerated() {
    let window = NSWindow(contentRect: NSRect(x: 60 + 50 * index, y: 90 + 40 * index,
                                               width: 320, height: 200),
                          styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
    window.title = "Desk recovery fixture"
    window.setAccessibilityIdentifier(identifier)
    let label = NSTextField(labelWithString: identifier)
    label.frame.origin = NSPoint(x: 24, y: 24)
    window.contentView?.addSubview(label)
    window.makeKeyAndOrderFront(nil)
    if identifier == "user-minimised" { window.miniaturize(nil) }
    windows.append(window)
}
// Log this fixture's own geometry so the observer does not need Screen Recording.
var lastObservation = ""
let observer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { _ in
    let observation = windows.map { window in
        "\(window.accessibilityIdentifier()): frame=\(window.frame) minimised=\(window.isMiniaturized)"
    }.joined(separator: "\n")
    if observation != lastObservation {
        FileHandle.standardOutput.write(Data((observation + "\n").utf8))
        lastObservation = observation
    }
}
app.run()
