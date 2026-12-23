import AppKit
import Metal
import os
import QuartzCore
import ScreenSaver

/// A `CAMetalLayer` that never reports a delegate.
///
/// wgpu-hal skips frame acquisition for a layer whose hosting window reports
/// an occluded state (gfx-rs/wgpu#8309). The screen saver's window does report
/// that state while the compositor still shows it, and the lookup walks
/// `delegate` up the layer chain, so a layer without a delegate has no window
/// to check. AppKit reassigns the delegate, so the getter always returns nil.
final class SurfaceLayer: CAMetalLayer {
    private let windowless = WindowlessDelegate()

    override var delegate: (any CALayerDelegate)? {
        get { windowless }
        set {}
    }
}

/// A layer delegate that reports no window.
///
/// The occlusion lookup asks the first delegate on the layer chain for its
/// `window`; answering `nil` makes the lookup stop before it reaches the
/// engine's window, whose occlusion state hides the saver's frames.
final class WindowlessDelegate: NSObject, CALayerDelegate {
    @objc var window: NSWindow? { nil }
}

/// The classic `.saver` view.
///
/// The system instantiates this class (via `NSPrincipalClass`) and drives it
/// through `startAnimation`/`stopAnimation`/`animateOneFrame`. The view is its
/// own Metal surface: its backing layer is the `CAMetalLayer` the Rust player
/// presents into. That layer must belong to the principal view — the engine
/// composites it, but not a `CAMetalLayer` inside a subview.
@MainActor
final class ScreensaverView: ScreenSaver.ScreenSaverView {
    /// The layer handed to the player as the presentation target.
    private var metalLayer: CAMetalLayer?
    /// The running player; nil between `stopAnimation` and the next start.
    private var host: AttractorPlayerHost?
    /// The sheet controller; its window is what the system presents.
    private var configureSheetController: ConfigureSheet?

    override var hasConfigureSheet: Bool { true }

    /// Build the sheet on first access.
    ///
    /// The system asks for it from the preview process, so the controller is
    /// kept here: AppKit does not retain a control's target. A reused sheet
    /// reloads the store first, so a cancelled edit is not shown as saved.
    override var configureSheet: NSWindow? {
        let store = SaverDefaults.store()
        let settings = SaverSettings.load(from: store)
        let catalogJSON = catalogJSON()
        if let configureSheetController {
            configureSheetController.reload(settings: settings, catalogJSON: catalogJSON)
            return configureSheetController.window
        }
        let sheet = ConfigureSheet(settings: settings, catalogJSON: catalogJSON) { settings in
            settings.save(to: store)
        }
        configureSheetController = sheet
        return sheet.window
    }

    /// The runnable catalog as exported by the C ABI, or nil when it cannot
    /// be built.
    private func catalogJSON() -> String? {
        guard let pointer = attractor_catalog_json() else { return nil }
        return String(cString: pointer)
    }

    override func startAnimation() {
        super.startAnimation()
        // Reuse a still-running player (re-entrant start); otherwise rebuild.
        guard host == nil else { return }
        tearDown()

        let layer = SurfaceLayer()
        layer.device = MTLCreateSystemDefaultDevice()
        layer.pixelFormat = .bgra8Unorm
        // The engine's compositor reads the drawable from another process,
        // which a framebuffer-only layer forbids.
        layer.framebufferOnly = false
        layer.isOpaque = true
        layer.contentsScale = window?.backingScaleFactor ?? NSScreen.main?.backingScaleFactor ?? 1
        wantsLayer = true
        self.layer = layer
        metalLayer = layer

        let host = AttractorPlayerHost(view: self, layer: layer)
        // A host without a player is dropped: caching it would make every later
        // `startAnimation` a no-op and leave a blank surface for the session.
        guard host.start() else {
            self.layer = nil
            metalLayer = nil
            return
        }
        self.host = host
    }

    override func stopAnimation() {
        tearDown()
        super.stopAnimation()
    }

    override func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        // The preview host never calls `stopAnimation()` and keeps every
        // `ScreensaverView` alive across preview launches. The only signal that
        // a preview ended is the view being detached, so release the player and
        // its GPU resources then; otherwise every launch would leak one player.
        if superview == nil {
            tearDown()
        }
    }

    /// The per-frame loop is driven by the host's timer, so the framework's
    /// callback stays empty.
    override func animateOneFrame() {}

    override func draw(_ dirtyRect: NSRect) {
        // The Metal layer covers `bounds`; nothing further to draw here.
    }

    private func tearDown() {
        host?.stop()
        host = nil
        metalLayer?.removeFromSuperlayer()
        metalLayer = nil
        layer = nil
    }
}
