import Foundation
import ScreenSaver

/// The saver's own preferences domain.
///
/// The system hosts the animation in a sandboxed extension and the configure
/// sheet in another process, so `UserDefaults.standard` would name the host
/// app. `ScreenSaverDefaults` keys the domain on the saver's bundle id, which
/// is the only store both processes agree on.
enum SaverDefaults {
    /// The bundle identifier the domain is keyed on.
    static var moduleName: String {
        Bundle(for: ScreensaverView.self).bundleIdentifier
            ?? "io.github.xekchansky.AttractorSaver"
    }

    /// The store the saver and the configure sheet share.
    static func store() -> UserDefaults {
        ScreenSaverDefaults(forModuleWithName: moduleName) as UserDefaults? ?? .standard
    }
}
