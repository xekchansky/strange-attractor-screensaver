import Foundation

/// The native model the macOS saver reads and the configure sheet writes.
///
/// The keys are the JSON settings file's keys, so a `defaults read` of the
/// domain looks like the shared file. `UserDefaults` is the abstraction: the
/// saver passes `ScreenSaverDefaults`, the tests pass a throwaway suite.
struct SaverSettings: Equatable {
    /// The colour-mode names the shared model accepts.
    static let colorModeNames = ["trail", "age", "depth", "spatial"]
    static let pinKey = "attractor"
    static let poolKey = "attractors"
    static let colorModeKey = "color_mode"
    static let overlayKey = "show_overlay"

    /// Attractor id to pin; nil draws a random one.
    var pin: String?
    /// Attractors the random draw may choose; empty means the whole catalog.
    var pool: [String]
    /// Colour-mode name; nil keeps the mode sampled with the attractor.
    var colorMode: String?
    /// Draw the formula overlay; on unless the user turns it off.
    var showOverlay: Bool

    /// The model an absent or unreadable store resolves to.
    static var defaultModel: SaverSettings {
        SaverSettings(pin: nil, pool: [], colorMode: nil, showOverlay: true)
    }

    /// Read the store when there is one; a missing store means the defaults.
    static func load(from store: UserDefaults?) -> SaverSettings {
        store.map { load(from: $0) } ?? .defaultModel
    }

    /// Read the store, defaulting when it is absent.
    ///
    /// A value of the wrong type or an unknown colour mode makes the whole
    /// store unreadable — the same rule the JSON file has — so the sheet can
    /// only ever show values the saver will actually run.
    static func load(from defaults: UserDefaults) -> SaverSettings {
        var pin: String?
        if let raw = defaults.object(forKey: pinKey) {
            guard let text = raw as? String else { return unreadable("attractor") }
            let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
            pin = trimmed.isEmpty ? nil : trimmed
        }

        var pool: [String] = []
        if let raw = defaults.object(forKey: poolKey) {
            guard let entries = raw as? [String] else { return unreadable("attractors") }
            pool = entries
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
        }

        var colorMode: String?
        if let raw = defaults.object(forKey: colorModeKey) {
            guard let text = raw as? String else { return unreadable("color_mode") }
            let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                guard colorModeNames.contains(trimmed) else {
                    return unreadable("color_mode")
                }
                colorMode = trimmed
            }
        }

        var showOverlay = true
        if let raw = defaults.object(forKey: overlayKey) {
            guard let enabled = raw as? Bool else { return unreadable("show_overlay") }
            showOverlay = enabled
        }

        return SaverSettings(
            pin: pin, pool: pool, colorMode: colorMode, showOverlay: showOverlay)
    }

    /// Write the model, removing the keys whose value is the default.
    func save(to defaults: UserDefaults) {
        if let pin {
            defaults.set(pin, forKey: Self.pinKey)
        } else {
            defaults.removeObject(forKey: Self.pinKey)
        }
        if pool.isEmpty {
            defaults.removeObject(forKey: Self.poolKey)
        } else {
            defaults.set(pool, forKey: Self.poolKey)
        }
        if let colorMode {
            defaults.set(colorMode, forKey: Self.colorModeKey)
        } else {
            defaults.removeObject(forKey: Self.colorModeKey)
        }
        if showOverlay {
            defaults.removeObject(forKey: Self.overlayKey)
        } else {
            defaults.set(false, forKey: Self.overlayKey)
        }
        // ScreenSaverDefaults hands the values to another process, so flush
        // before the saver restarts.
        defaults.synchronize()
    }

    /// Map an unreadable store to the defaults, leaving a diagnostic.
    private static func unreadable(_ key: String) -> SaverSettings {
        NSLog("SaverSettings: the value for '%@' is unreadable; using the defaults", key)
        return .defaultModel
    }
}
