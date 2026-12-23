import AppKit
import os

/// A scroll document whose origin is the visual top, so the first attractor
/// sits at the top of the list.
private final class FlippedView: NSView {
    override var isFlipped: Bool { true }
}

/// The configure window System Settings runs as a sheet.
///
/// The system returns this window from `ScreensaverView.configureSheet`; both
/// OK and Cancel must end the modal session themselves. The rules — pool
/// checks, the saved pool and the colour-mode names — live in `SheetModel`;
/// this class only moves data between the controls and the model.
///
/// The window is reused across presentations, so `reload` repopulates every
/// control from the store first; otherwise a cancelled edit would still be on
/// screen and look as if it had been saved.
@MainActor
final class ConfigureSheet {
    static let windowSize = NSSize(width: 420, height: 380)

    private let logger = Logger(
        subsystem: "io.github.xekchansky.AttractorSaver",
        category: "sheet"
    )
    let window: NSWindow

    private let pinPopUp = NSPopUpButton(frame: NSRect(x: 92, y: 340, width: 308, height: 26))
    private let colorPopUp = NSPopUpButton(frame: NSRect(x: 92, y: 58, width: 308, height: 26))
    private let overlayButton = NSButton(
        checkboxWithTitle: "Show the formula overlay", target: nil, action: nil)
    private let okButton = NSButton(title: "OK", target: nil, action: nil)
    private let catalogErrorLabel = NSTextField(
        labelWithString: "The attractor catalog could not be read.")
    private let poolScroll = NSScrollView()
    private let poolDocument = FlippedView()
    private let selectAllButton = NSButton(title: "Select all", target: nil, action: nil)
    private let clearAllButton = NSButton(title: "Clear all", target: nil, action: nil)

    private var settings: SaverSettings
    private var catalog: [CatalogChoice] = []
    private var poolChecks: [NSButton] = []
    private let onSave: (SaverSettings) -> Void

    init(settings: SaverSettings, catalogJSON: String?, onSave: @escaping (SaverSettings) -> Void) {
        self.settings = settings
        self.onSave = onSave

        overlayButton.frame = NSRect(x: 20, y: 30, width: 280, height: 20)
        okButton.frame = NSRect(x: 324, y: 8, width: 76, height: 28)
        okButton.keyEquivalent = "\r"
        let cancelButton = NSButton(title: "Cancel", target: nil, action: nil)
        cancelButton.frame = NSRect(x: 236, y: 8, width: 76, height: 28)
        cancelButton.keyEquivalent = "\u{1b}"

        selectAllButton.frame = NSRect(x: 20, y: 96, width: 80, height: 24)
        clearAllButton.frame = NSRect(x: 108, y: 96, width: 80, height: 24)
        catalogErrorLabel.frame = NSRect(x: 20, y: 128, width: 380, height: 18)
        catalogErrorLabel.isHidden = true

        poolScroll.frame = NSRect(x: 20, y: 128, width: 380, height: 182)
        poolScroll.hasVerticalScroller = true
        poolScroll.drawsBackground = false
        poolScroll.documentView = poolDocument

        let attractorLabel = NSTextField(labelWithString: "Attractor:")
        attractorLabel.frame = NSRect(x: 20, y: 344, width: 70, height: 18)
        let poolLabel = NSTextField(labelWithString: "Attractors in the random pool:")
        poolLabel.frame = NSRect(x: 20, y: 314, width: 380, height: 18)
        let colorLabel = NSTextField(labelWithString: "Colour:")
        colorLabel.frame = NSRect(x: 20, y: 62, width: 70, height: 18)

        let content = NSView(frame: NSRect(origin: .zero, size: Self.windowSize))
        for view in [
            attractorLabel, pinPopUp, poolLabel, poolScroll, catalogErrorLabel,
            selectAllButton, clearAllButton, colorLabel, colorPopUp, overlayButton,
            cancelButton, okButton,
        ] {
            content.addSubview(view)
        }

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
        selectAllButton.target = self
        selectAllButton.action = #selector(selectAllPressed(_:))
        clearAllButton.target = self
        clearAllButton.action = #selector(clearAllPressed(_:))

        reload(settings: settings, catalogJSON: catalogJSON)
    }

    /// Repopulate every control from the store before the sheet is shown.
    func reload(settings newSettings: SaverSettings, catalogJSON: String?) {
        settings = newSettings
        let decoded = catalogJSON.flatMap { SheetModel.choices(fromCatalogJSON: $0) }
        let available = !(decoded ?? []).isEmpty
        catalog = decoded ?? []
        catalogErrorLabel.isHidden = available
        poolScroll.isHidden = !available
        selectAllButton.isHidden = !available
        clearAllButton.isHidden = !available
        okButton.isEnabled = available

        rebuildPinPopUp()
        rebuildPool()
        rebuildColorPopUp()
        overlayButton.state = newSettings.showOverlay ? .on : .off
    }

    private func rebuildPinPopUp() {
        pinPopUp.removeAllItems()
        pinPopUp.addItems(withTitles: SheetModel.pinEntries(catalog: catalog).map { $0.label })
        let index = catalog.firstIndex { $0.id == settings.pin }
        pinPopUp.selectItem(at: index.map { $0 + 1 } ?? 0)
    }

    private func rebuildPool() {
        for button in poolChecks {
            button.removeFromSuperview()
        }
        poolChecks = []
        let checks = SheetModel.checked(pool: settings.pool, catalog: catalog)
        let rowHeight: CGFloat = 22
        for (index, choice) in catalog.enumerated() {
            let button = NSButton(checkboxWithTitle: choice.name, target: nil, action: nil)
            button.tag = index
            button.state = checks[index] ? .on : .off
            button.frame = NSRect(
                x: 0, y: CGFloat(index) * rowHeight, width: 360, height: 20)
            poolDocument.addSubview(button)
            poolChecks.append(button)
        }
        let height = max(CGFloat(catalog.count) * rowHeight, poolScroll.contentSize.height)
        poolDocument.frame = NSRect(
            x: 0, y: 0, width: poolScroll.contentSize.width, height: height)
    }

    private func rebuildColorPopUp() {
        colorPopUp.removeAllItems()
        colorPopUp.addItems(withTitles: SheetModel.colorModeEntries.map { $0.label })
        colorPopUp.selectItem(at: SheetModel.colorModeIndex(for: settings.colorMode))
    }

    @objc private func selectAllPressed(_ sender: Any?) {
        for button in poolChecks {
            button.state = .on
        }
    }

    @objc private func clearAllPressed(_ sender: Any?) {
        for button in poolChecks {
            button.state = .off
        }
    }

    @objc private func savePressed(_ sender: Any?) {
        let checks = poolChecks.map { $0.state == .on }
        let pinIndex = pinPopUp.indexOfSelectedItem
        let pin = pinIndex > 0 && pinIndex <= catalog.count ? catalog[pinIndex - 1].id : nil
        let colorIndex = max(colorPopUp.indexOfSelectedItem, 0)
        let colorMode = SheetModel.colorModeEntries.indices.contains(colorIndex)
            ? SheetModel.colorModeEntries[colorIndex].value
            : nil
        let updated = SaverSettings(
            pin: pin,
            pool: SheetModel.pool(checks: checks, catalog: catalog) ?? [],
            colorMode: colorMode,
            showOverlay: overlayButton.state == .on
        )
        logger.info(
            "sheet saved (pin: \(updated.pin ?? "random", privacy: .public) pool: \(updated.pool.count, privacy: .public) mode: \(updated.colorMode ?? "attractor", privacy: .public) overlay: \(updated.showOverlay, privacy: .public))"
        )
        onSave(updated)
        dismiss()
    }

    @objc private func cancelPressed(_ sender: Any?) {
        dismiss()
    }

    private func dismiss() {
        // A sheet begun with `beginSheet` must be ended by its parent, while
        // the classic modal session must be ended through NSApp. Covering
        // both keeps a later presentation from waiting on a session nobody
        // closed.
        if let parent = window.sheetParent {
            parent.endSheet(window)
        } else {
            NSApp.endSheet(window)
        }
        window.orderOut(nil)
    }
}
