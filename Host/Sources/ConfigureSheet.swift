import AppKit

/// The configure window System Settings runs as a sheet.
///
/// The system returns this window from `ScreensaverView.configureSheet`; both
/// OK and Cancel must end the modal session themselves. This first version
/// carries only the overlay switch, which is enough to prove that a write
/// made in the settings process reaches the sandboxed saver.
@MainActor
final class ConfigureSheet {
    static let windowSize = NSSize(width: 320, height: 120)

    let window: NSWindow
    private let overlayButton: NSButton
    private let settings: SaverSettings
    private let onSave: (SaverSettings) -> Void

    init(settings: SaverSettings, onSave: @escaping (SaverSettings) -> Void) {
        self.settings = settings
        self.onSave = onSave

        overlayButton = NSButton(
            checkboxWithTitle: "Show the formula overlay", target: nil, action: nil)
        overlayButton.state = settings.showOverlay ? .on : .off
        overlayButton.frame = NSRect(x: 20, y: 78, width: 280, height: 20)

        let cancelButton = NSButton(title: "Cancel", target: nil, action: nil)
        cancelButton.frame = NSRect(x: 146, y: 16, width: 76, height: 32)
        cancelButton.keyEquivalent = "\u{1b}"
        let okButton = NSButton(title: "OK", target: nil, action: nil)
        okButton.frame = NSRect(x: 228, y: 16, width: 76, height: 32)
        okButton.keyEquivalent = "\r"

        let content = NSView(frame: NSRect(origin: .zero, size: Self.windowSize))
        content.addSubview(overlayButton)
        content.addSubview(cancelButton)
        content.addSubview(okButton)

        window = NSWindow(
            contentRect: NSRect(origin: .zero, size: Self.windowSize),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        window.title = "Strange Attractor"
        window.contentView = content

        cancelButton.target = self
        cancelButton.action = #selector(cancelPressed(_:))
        okButton.target = self
        okButton.action = #selector(savePressed(_:))
    }

    @objc private func savePressed(_ sender: Any?) {
        var updated = settings
        updated.showOverlay = overlayButton.state == .on
        onSave(updated)
        dismiss()
    }

    @objc private func cancelPressed(_ sender: Any?) {
        dismiss()
    }

    private func dismiss() {
        NSApp.endSheet(window)
        window.orderOut(nil)
    }
}
