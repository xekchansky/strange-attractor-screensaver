import XCTest

final class SaverSettingsTests: XCTestCase {
    private var suiteName = ""
    private var defaults: UserDefaults!

    override func setUp() {
        super.setUp()
        suiteName = "SaverSettingsTests-\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suiteName)
    }

    override func tearDown() {
        defaults.removePersistentDomain(forName: suiteName)
        super.tearDown()
    }

    func testAMissingStoreIsTheDefaultModel() {
        XCTAssertEqual(SaverSettings.load(from: nil as UserDefaults?), .defaultModel)
    }

    func testAnEmptyStoreIsTheDefaultModel() {
        XCTAssertEqual(SaverSettings.load(from: defaults), .defaultModel)
        XCTAssertEqual(SaverSettings.defaultModel.showOverlay, true)
        XCTAssertEqual(SaverSettings.defaultModel.pool, [])
        XCTAssertNil(SaverSettings.defaultModel.pin)
        XCTAssertNil(SaverSettings.defaultModel.colorMode)
    }

    func testAChoiceRoundTrips() {
        let settings = SaverSettings(
            pin: "lorenz", pool: ["lorenz", "aizawa"], colorMode: "age", showOverlay: false)
        settings.save(to: defaults)
        XCTAssertEqual(SaverSettings.load(from: defaults), settings)
    }

    func testSavingTheDefaultsRemovesEveryKey() {
        SaverSettings.defaultModel.save(to: defaults)
        for key in ["attractor", "attractors", "color_mode", "show_overlay"] {
            XCTAssertNil(defaults.object(forKey: key))
        }
    }

    func testABlankPinAndBlankPoolIdsAreDropped() {
        defaults.set("   ", forKey: "attractor")
        defaults.set([" lorenz ", "", "  "], forKey: "attractors")
        let settings = SaverSettings.load(from: defaults)
        XCTAssertNil(settings.pin)
        XCTAssertEqual(settings.pool, ["lorenz"])
    }

    func testAnUnknownColourModeMakesTheWholeStoreUnreadable() {
        defaults.set("lorenz", forKey: "attractor")
        defaults.set(false, forKey: "show_overlay")
        defaults.set("rainbow", forKey: "color_mode")
        XCTAssertEqual(SaverSettings.load(from: defaults), .defaultModel)
    }

    func testAWronglyTypedValueMakesTheWholeStoreUnreadable() {
        defaults.set("yes", forKey: "show_overlay")
        XCTAssertEqual(SaverSettings.load(from: defaults), .defaultModel)
    }
}
