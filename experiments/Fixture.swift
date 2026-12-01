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
    window.makeKeyAndOrderFront(nil)
    if identifier == "user-minimised" { window.miniaturize(nil) }
    windows.append(window)
}
app.run()
