import Foundation
import ScreenSaver
import os

/// The saver's own preferences domain.
///
/// The system hosts the animation in a sandboxed extension and the configure
/// sheet in another process, so `UserDefaults.standard` would name the host
/// app — a different domain in each process. `ScreenSaverDefaults` keys the
/// domain on the saver's bundle id, which is the only store both processes
/// agree on. When the framework factory is unavailable the saver runs on the
/// defaults and reports the reason rather than reading a foreign domain.
enum SaverDefaults {
    private static let logger = Logger(
        subsystem: "io.github.xekchansky.AttractorSaver",
        category: "settings"
    )

    /// The bundle identifier the domain is keyed on.
    static var moduleName: String? {
        Bundle(for: ScreensaverView.self).bundleIdentifier
    }

    /// The store the saver and the configure sheet share, when the framework
    /// hands one out.
    static func store() -> UserDefaults? {
        guard let moduleName else {
            logger.error("the saver bundle has no identifier; settings are not persisted")
            return nil
        }
        guard let store = ScreenSaverDefaults(forModuleWithName: moduleName) as UserDefaults? else {
            logger.error("ScreenSaverDefaults is unavailable; settings are not persisted")
            return nil
        }
        return store
    }

    /// The stored model, or the defaults when there is no store.
    static func load() -> SaverSettings {
        SaverSettings.load(from: store())
    }

    /// Write the model when there is a store to write to.
    static func save(_ settings: SaverSettings) {
        guard let store = store() else { return }
        settings.save(to: store)
    }
}
