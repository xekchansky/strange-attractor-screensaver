import XCTest

final class SheetModelTests: XCTestCase {
    private let catalog = [
        CatalogChoice(id: "lorenz", name: "Lorenz"),
        CatalogChoice(id: "aizawa", name: "Aizawa"),
        CatalogChoice(id: "hadley", name: "Hadley"),
    ]

    func testAnEmptyStaleOrAbsentPoolChecksEveryRow() {
        XCTAssertEqual(SheetModel.checked(pool: [], catalog: catalog), [true, true, true])
        XCTAssertEqual(SheetModel.checked(pool: ["gone"], catalog: catalog), [true, true, true])
        XCTAssertEqual(
            SheetModel.checked(pool: [" hadley ", "hadley", ""], catalog: catalog),
            [false, false, true])
    }

    func testNothingOrEverythingCheckedSavesNoPool() {
        XCTAssertNil(SheetModel.pool(checks: [false, false, false], catalog: catalog))
        XCTAssertNil(SheetModel.pool(checks: [true, true, true], catalog: catalog))
    }

    func testASubsetSavesInCatalogOrder() {
        XCTAssertEqual(
            SheetModel.pool(checks: [false, true, true], catalog: catalog),
            ["aizawa", "hadley"])
    }

    func testTheColourEntriesStartWithTheAttractorsOwnMode() {
        let entries = SheetModel.colorModeEntries
        XCTAssertEqual(entries.count, 5)
        XCTAssertNil(entries[0].value)
        XCTAssertEqual(entries[0].label, "Attractor default")
        XCTAssertEqual(entries[4].label, "Spatial (x/y/z as red/green/blue)")
        XCTAssertEqual(SheetModel.colorModeIndex(for: "age"), 2)
        XCTAssertEqual(SheetModel.colorModeIndex(for: "rainbow"), 0)
        XCTAssertEqual(SheetModel.colorModeIndex(for: nil), 0)
    }

    func testThePinEntriesStartWithTheRandomChoice() {
        let entries = SheetModel.pinEntries(catalog: catalog)
        XCTAssertEqual(entries.count, 4)
        XCTAssertNil(entries[0].value)
        XCTAssertEqual(entries[0].label, "Random each time")
        XCTAssertEqual(entries[1].value, "lorenz")
        XCTAssertEqual(entries[1].label, "Lorenz")
    }

    func testMalformedCatalogJSONIsRejected() {
        XCTAssertNil(SheetModel.choices(fromCatalogJSON: "{not json}"))
        XCTAssertNil(SheetModel.choices(fromCatalogJSON: "{}"))
        XCTAssertEqual(
            SheetModel.choices(fromCatalogJSON: #"[{"id":"lorenz","name":"Lorenz"}]"#),
            [CatalogChoice(id: "lorenz", name: "Lorenz")])
    }
}
