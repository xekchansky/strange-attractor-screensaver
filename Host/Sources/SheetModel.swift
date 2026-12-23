import Foundation

/// One entry of the catalog the sheet lists.
struct CatalogChoice: Decodable, Equatable {
    let id: String
    let name: String
}

/// The sheet's decisions, kept out of AppKit.
///
/// The rules mirror `attractor-windows-saver`'s `dialog_model` and the shared
/// pool resolver: an absent, empty or stale pool means the whole catalog, and
/// nothing or everything checked saves no pool at all. The colour-mode values
/// are the stable names the catalog, the CLI and the web URL share.
enum SheetModel {
    static let colorModeEntries: [(value: String?, label: String)] = [
        (nil, "Attractor default"),
        ("trail", "Trail (rainbow along the trace)"),
        ("age", "Age (black to white fade)"),
        ("depth", "Depth (distance to camera)"),
        ("spatial", "Spatial (x/y/z as red/green/blue)"),
    ]

    /// Decode the catalog JSON the C ABI exports.
    static func choices(fromCatalogJSON json: String) -> [CatalogChoice]? {
        guard let data = json.data(using: .utf8) else { return nil }
        return try? JSONDecoder().decode([CatalogChoice].self, from: data)
    }

    /// Whether each catalog entry is checked in the pool list.
    static func checked(pool: [String], catalog: [CatalogChoice]) -> [Bool] {
        let named = normalized(pool)
        guard !named.isEmpty else {
            return Array(repeating: true, count: catalog.count)
        }
        let checks = catalog.map { named.contains($0.id) }
        if checks.contains(true) {
            return checks
        }
        return Array(repeating: true, count: catalog.count)
    }

    /// The pool to save from the check state; nil means the whole catalog.
    static func pool(checks: [Bool], catalog: [CatalogChoice]) -> [String]? {
        let checkedCount = checks.prefix(catalog.count).filter { $0 }.count
        guard checkedCount > 0, checkedCount < catalog.count else {
            return nil
        }
        return zip(catalog, checks).filter { $0.1 }.map { $0.0.id }
    }

    /// The colour-mode combo's index for a saved mode.
    static func colorModeIndex(for mode: String?) -> Int {
        colorModeEntries.firstIndex { $0.value == mode } ?? 0
    }

    /// The pin combo's entries, starting with the random choice.
    static func pinEntries(catalog: [CatalogChoice]) -> [(value: String?, label: String)] {
        [(nil, "Random each time")] + catalog.map { ($0.id, $0.name) }
    }

    /// Trim the pool the way the shared resolver does.
    private static func normalized(_ pool: [String]) -> Set<String> {
        Set(
            pool
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
        )
    }
}
