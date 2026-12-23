# macOS Native Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the macOS `.saver` read its configuration from `ScreenSaverDefaults` and edit it through a System Settings configure sheet, with the same four controls the Windows dialog has.

**Architecture:** The Swift host reads `ScreenSaverDefaults` into a small Foundation-only model and hands it to Rust as a plain C struct; Rust maps it to the existing `Settings` and keeps owning pin/pool/selection semantics. The configure sheet writes the same keys back. The macOS JSON file path is removed from the shared settings crate — Windows and Linux keep it unchanged.

**Tech Stack:** Rust (edition 2024) with `serde_json`; hand-maintained C ABI (`rust/crates/attractor-ffi`); Swift 6 + AppKit + `ScreenSaver.framework`; XCTest; xcodegen; GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-21-macos-native-settings-design.md`

## Global Constraints

- Comments and identifiers in English; user-facing docs updated in English and Russian where they change.
- No new Rust crates and no new host dependencies.
- Settings keys are exactly `attractor`, `attractors`, `color_mode`, `show_overlay` (the JSON keys).
- Colour-mode values are exactly `trail`, `age`, `depth`, `spatial` (`TraceColorMode::as_str`).
- Sheet labels are identical to `attractor-windows-saver/src/dialog_model.rs`.
- The C header `rust/crates/attractor-ffi/include/attractor.h` is hand-maintained; `tests/header.rs` must stay green.
- Attractors are data: no attractor id is hard-coded in Rust or Swift.
- Gates, from `rust/`: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, plus the Windows, Linux, Android and wasm cross-clippy commands from `AGENTS.md`.
- The macOS gate: `cd Host && xcodegen generate`, `xcodebuild -project AttractorHost.xcodeproj -scheme AttractorSaver -configuration Release -derivedDataPath "$TMPDIR/host-dd" ARCHS=arm64 build`, and `xcodebuild test -project AttractorHost.xcodeproj -scheme AttractorHostTests -destination 'platform=macOS' -derivedDataPath "$TMPDIR/host-tests" ARCHS=arm64`.
- Commits: conventional style, English, no attribution lines.

## Review Focus

1. **First run on a clean container.** No keys present must mean overlay on, no pin, whole catalog; nothing may crash or read past the store. Pinned by `testAnEmptyStoreIsTheDefaultModel` (Task 4) and the checkpoint (Task 5).
2. **Hand-edited and stale values.** Unknown pin, stale pool ids, unknown `color_mode`, wrong value types and blank strings must degrade exactly like the JSON loader does. Pinned by Tasks 3, 4 and 6 tests.
3. **Unrunnable catalog entries.** The sheet must offer exactly the validated catalog, so it cannot show an attractor the player would refuse. Pinned by `the_export_matches_the_validated_catalog` (Task 2).
4. **Host-supplied C strings.** NULL pointers, empty strings and non-UTF-8 bytes must yield the default model without undefined behaviour. Pinned by the `settings_from_c` matrix (Task 3).
5. **Cancel and repeated presentations.** Opening the sheet twice reloads the store, and Cancel must leave it untouched. Pinned by the sheet reload in Task 7 and its manual checklist.

---

### Task 1: macOS leaves the settings file

**Files:**
- Modify: `rust/crates/attractor-shell/src/settings.rs:1-110, 377-393`
- Test: `rust/crates/attractor-shell/src/settings.rs` (unit tests)

**Interfaces:**
- Consumes: nothing new.
- Produces: `Settings::environment_path()` returns `None` on macOS; `Settings::apple_config_root` is gone; `DIRECTORY_NAME` is `"StrangeAttractor"` only on Windows.

- [ ] **Step 1: Add the failing macOS test**

Add at the end of the test module in `settings.rs`:

```rust
#[cfg(target_os = "macos")]
#[test]
fn macos_has_no_settings_file() {
    assert!(Settings::environment_path().is_none());
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test -p attractor-shell macos_has_no_settings_file`
Expected: FAIL — `assertion failed` because the macOS branch still returns Application Support.

- [ ] **Step 3: Remove the macOS file path**

In `Settings::environment_config_root`, replace the macOS branch with `None` and a one-line comment that macOS uses `ScreenSaverDefaults` (read by the host, not this crate). Update the module doc comment the same way. Delete `apple_config_root` and the test `the_macos_root_is_application_support`. Change the `DIRECTORY_NAME` cfgs from `any(windows, macos)` / `not(any(...))` to `windows` / `not(windows)`. Rename and re-gate the shared-name test:

```rust
#[cfg(target_os = "windows")]
#[test]
fn windows_uses_the_shared_directory_name() {
    assert_eq!(DIRECTORY_NAME, "StrangeAttractor");
}
```

- [ ] **Step 4: Run the crate tests**

Run: `cargo test -p attractor-shell`
Expected: PASS on macOS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-shell/src/settings.rs
git commit -m "refactor(settings): serve the macOS saver from ScreenSaverDefaults"
```

---

### Task 2: Platform-neutral catalog export and its C entry point

**Files:**
- Create: `rust/crates/attractor-ffi/src/catalog_export.rs`
- Modify: `rust/crates/attractor-ffi/src/lib.rs` (module list and exports)
- Modify: `rust/crates/attractor-ffi/src/android_support.rs:43-72`
- Modify: `rust/crates/attractor-ffi/include/attractor.h`
- Test: `catalog_export.rs` (moved Android tests), `rust/crates/attractor-ffi/src/lib.rs` (unit test for the C export)

**Interfaces:**
- Consumes: `attractor_shell::selection::validated_catalog()`.
- Produces:
  - `catalog_export::CatalogChoice<'a> { pub id: &'a str, pub name: &'a str }`
  - `catalog_export::catalog_json() -> Result<String, CatalogExportError>`
  - C: `const char *attractor_catalog_json(void)` — process-lifetime NUL-terminated JSON, NULL on failure.

- [ ] **Step 1: Write the failing test**

Create `catalog_export.rs` with the test module first:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use attractor_shell::selection;

    #[test]
    fn the_export_matches_the_validated_catalog() {
        let catalog = selection::validated_catalog().expect("the bundled catalog is runnable");
        let choices: Vec<CatalogChoice<'_>> =
            serde_json::from_str(&catalog_json().expect("the catalog exports")).expect("decodes");
        let expected: Vec<(&str, &str)> = catalog
            .iter()
            .map(|descriptor| (descriptor.id.as_str(), descriptor.name.as_str()))
            .collect();
        let actual: Vec<(&str, &str)> = choices
            .iter()
            .map(|choice| (choice.id, choice.name))
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn the_export_is_an_id_name_array() {
        let value: serde_json::Value =
            serde_json::from_str(&catalog_json().expect("the catalog exports")).expect("decodes");
        let first = &value.as_array().expect("an array")[0];
        assert!(first["id"].is_string());
        assert!(first["name"].is_string());
    }
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test -p attractor-ffi the_export_matches_the_validated_catalog`
Expected: FAIL — `catalog_json` is not defined.

- [ ] **Step 3: Implement the module and delegate from Android**

Move `CatalogChoice` and the body of `android_support::catalog_json` into `catalog_export.rs`, with:

```rust
pub enum CatalogExportError {
    Catalog(SelectionError),
    Encode(serde_json::Error),
}

pub fn catalog_json() -> Result<String, CatalogExportError>;
```

Implement `Display` and `Error` (`source` maps both variants). In `android_support.rs`, keep `catalog_json()`'s signature and map `CatalogExportError` into the existing `BridgeError::{Catalog, Encode}`. In `lib.rs`, add `pub mod catalog_export;` and the C export:

```rust
static CATALOG_JSON: OnceLock<Option<CString>> = OnceLock::new();

#[unsafe(no_mangle)]
pub extern "C" fn attractor_catalog_json() -> *const c_char {
    CATALOG_JSON
        .get_or_init(|| match catalog_export::catalog_json() {
            Ok(json) => CString::new(json).ok(),
            Err(error) => {
                log::warn!("cannot export the catalog: {error}");
                None
            }
        })
        .as_ref()
        .map_or(std::ptr::null(), |json| json.as_ptr())
}
```

- [ ] **Step 4: Add the header declaration**

In `attractor.h`, next to the status codes:

```c
/* The runnable catalog as process-lifetime NUL-terminated JSON:
 * [{"id","name"}, …] in catalog order, or NULL when it cannot be built.
 * The pointer stays valid for the process lifetime. */
const char *attractor_catalog_json(void);
```

- [ ] **Step 5: Add the C-export unit test**

In `lib.rs` tests:

```rust
#[test]
fn the_catalog_export_is_valid_json() {
    let pointer = attractor_catalog_json();
    assert!(!pointer.is_null());
    let json = unsafe { std::ffi::CStr::from_ptr(pointer) }
        .to_str()
        .expect("the export is UTF-8");
    assert!(serde_json::from_str::<serde_json::Value>(json).is_ok());
}
```

- [ ] **Step 6: Run the FFI tests and the drift test**

Run: `cargo test -p attractor-ffi`
Expected: PASS, including `header.rs`.

- [ ] **Step 7: Commit**

```bash
git add rust/crates/attractor-ffi
git commit -m "feat(ffi): export the runnable catalog for native settings"
```

---

### Task 3: Settings through the C ABI

**Files:**
- Modify: `rust/crates/attractor-ffi/src/lib.rs` (new struct, parsing, create path)
- Modify: `rust/crates/attractor-ffi/include/attractor.h`
- Modify: `rust/crates/attractor-ffi/tests/c_api.rs`
- Test: `rust/crates/attractor-ffi/src/lib.rs` (unit tests)

**Interfaces:**
- Consumes: `Settings`, `selection::choose`, `Settings::resolve_pool`; `attractor_core::TraceColorMode::from_name`.
- Produces:
  - `#[repr(C)] pub struct AttractorPlayerSettings { pub attractor: *const c_char, pub pool: *const *const c_char, pub pool_len: usize, pub color_mode: *const c_char, pub show_overlay: u32 }`
  - `unsafe extern "C" fn attractor_player_create_with_settings(options: *const AttractorPlayerOptions, settings: *const AttractorPlayerSettings) -> *mut AttractorPlayer`
  - internal `fn settings_from_c(settings: *const AttractorPlayerSettings) -> Settings`
  - internal `fn create_player(options: &AttractorPlayerOptions, settings: &Settings) -> Result<AttractorPlayer, CreateError>`

- [ ] **Step 1: Write the failing mapping tests**

In the `lib.rs` test module add helpers and the matrix:

```rust
fn c_settings(
    pin: Option<&CStr>,
    pool: &[&CStr],
    mode: Option<&CStr>,
    overlay: bool,
) -> (AttractorPlayerSettings, Vec<*const c_char>) {
    let pool_pointers: Vec<*const c_char> = pool.iter().map(|id| id.as_ptr()).collect();
    let settings = AttractorPlayerSettings {
        attractor: pin.map_or(std::ptr::null(), CStr::as_ptr),
        pool: pool_pointers.as_ptr(),
        pool_len: pool_pointers.len(),
        color_mode: mode.map_or(std::ptr::null(), CStr::as_ptr),
        show_overlay: u32::from(overlay),
    };
    (settings, pool_pointers)
}

#[test]
fn a_null_settings_pointer_is_the_default_model() {
    assert_eq!(unsafe { settings_from_c(std::ptr::null()) }, Settings::default());
}

#[test]
fn the_c_struct_maps_to_the_settings_model() {
    let pin = c"lorenz";
    let pool = [c"lorenz", c" hadley "];
    let mode = c"age";
    let (settings, _keep) = c_settings(Some(pin), &pool, Some(mode), false);
    let mapped = unsafe { settings_from_c(&settings) };
    assert_eq!(mapped.attractor.as_deref(), Some("lorenz"));
    assert_eq!(mapped.attractors, ["lorenz", " hadley "]);
    assert_eq!(mapped.color_mode, Some(TraceColorMode::Age));
    assert!(!mapped.show_overlay);
}

#[test]
fn a_blank_pin_is_no_pin() {
    let (settings, _keep) = c_settings(Some(c"   "), &[], None, true);
    assert_eq!(unsafe { settings_from_c(&settings) }.attractor, None);
}

#[test]
fn an_unknown_colour_mode_makes_the_whole_store_unreadable() {
    let (settings, _keep) = c_settings(Some(c"lorenz"), &[], Some(c"rainbow"), true);
    assert_eq!(unsafe { settings_from_c(&settings) }, Settings::default());
}

#[test]
fn a_non_utf8_string_falls_back_to_defaults() {
    let bytes = [0xFFu8, 0x00];
    let bad = unsafe { CStr::from_bytes_with_nul_unchecked(&bytes) };
    let (settings, _keep) = c_settings(Some(bad), &[], None, true);
    assert_eq!(unsafe { settings_from_c(&settings) }, Settings::default());
}
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p attractor-ffi settings_from_c`
Expected: FAIL — `settings_from_c` and the struct do not exist.

- [ ] **Step 3: Implement the struct, the mapping and the split create path**

Rules, all mirroring the JSON loader:
- NULL `settings`, a field pointer that is NULL, or an empty string → absent value (`Settings::default()` pieces).
- Invalid UTF-8 in any field → the whole model falls back to `Settings::default()` with one `log::warn!`.
- Pin is trimmed; blank means `None`.
- Pool entries are copied as written (trimming is `resolve_pool`'s job); a NULL `pool` with `pool_len == 0` is an empty pool.
- `color_mode`: absent/blank → `None`; `TraceColorMode::from_name` hit → that mode; anything else → whole model defaults with one warning.
- `show_overlay`: `!= 0`.
- `create_player(options, settings)` takes the model; `attractor_player_create` loads the platform store (`load_settings(Settings::environment_path())`) and delegates; `attractor_player_create_with_settings` calls `settings_from_c` and delegates. Both keep the existing null-options/error-handle behaviour.

- [ ] **Step 4: Update the header**

```c
/* The native configuration for one player; a NULL pointer to
 * attractor_player_create_with_settings means the plain defaults. */
typedef struct AttractorPlayerSettings {
    const char *attractor;   /* NULL or "" means random */
    const char *const *pool; /* NULL or pool_len 0 means the whole catalog */
    size_t pool_len;
    const char *color_mode;  /* NULL or "" keeps the attractor's mode */
    uint32_t show_overlay;   /* non-zero draws the overlay */
} AttractorPlayerSettings;

AttractorPlayer *attractor_player_create_with_settings(
    const AttractorPlayerOptions *options,
    const AttractorPlayerSettings *settings);
```

Amend `attractor_player_create`'s comment: it uses the platform store (the settings file on Windows/Linux, defaults on macOS).

- [ ] **Step 5: Add the noop C test**

In `tests/c_api.rs`, create a player through the new entry with a pinned id and noop backend, assert `attractor_player_width` matches the requested width and destroy it; follow the existing noop test's construction.

- [ ] **Step 6: Run the FFI tests**

Run: `cargo test -p attractor-ffi`
Expected: PASS, header drift included.

- [ ] **Step 7: Commit**

```bash
git add rust/crates/attractor-ffi
git commit -m "feat(ffi): accept the macOS settings model in the C ABI"
```

---

### Task 4: Swift settings model, host wiring and the XCTest target

**Files:**
- Create: `Host/Sources/SaverSettings.swift`
- Create: `Host/Tests/SaverSettingsTests.swift`
- Modify: `Host/project.yml` (test target and scheme)
- Modify: `Host/Sources/AttractorPlayerHost.swift:39-70`

**Interfaces:**
- Consumes: `AttractorPlayerSettings` and `attractor_player_create_with_settings` from the header.
- Produces:
  - `struct SaverSettings: Equatable { var pin: String?; var pool: [String]; var colorMode: String?; var showOverlay: Bool }`
  - `static var defaultModel: SaverSettings`
  - `static func load(from defaults: UserDefaults) -> SaverSettings`
  - `func save(to defaults: UserDefaults)`
  - `static func store(moduleName: String) -> UserDefaults`
  - `static let colorModeNames: [String]`

- [ ] **Step 1: Add the test target and scheme to `project.yml`**

```yaml
  AttractorHostTests:
    type: bundle.unit-test
    platform: macOS
    sources:
      - path: Sources/SaverSettings.swift
      - path: Tests
    settings:
      base:
        PRODUCT_BUNDLE_IDENTIFIER: io.github.xekchansky.AttractorHostTests
        GENERATE_INFOPLIST_FILE: "YES"
        SWIFT_VERSION: "6.0"
        MACOSX_DEPLOYMENT_TARGET: "13.0"
```

and under `schemes:`:

```yaml
  AttractorHostTests:
    build:
      targets:
        AttractorHostTests: all
    test:
      config: Debug
      targets: [AttractorHostTests]
```

- [ ] **Step 2: Write the failing tests**

`Host/Tests/SaverSettingsTests.swift`:

```swift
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
```

- [ ] **Step 3: Run to verify they fail**

Run: `cd Host && xcodegen generate && xcodebuild test -project AttractorHost.xcodeproj -scheme AttractorHostTests -destination 'platform=macOS' -derivedDataPath "$TMPDIR/host-tests" ARCHS=arm64`
Expected: FAIL — `SaverSettings` is unknown.

- [ ] **Step 4: Implement `SaverSettings.swift`**

Foundation only. `load` reads each key through `object(forKey:)`, requires the documented type (`String`, `[String]`, `Bool`), trims strings, drops blanks, and returns `defaultModel` with one `print`/`NSLog` warning on any type mismatch or unknown `color_mode`. `save` removes default-valued keys and writes the rest, then calls `synchronize()` (the classic saver guidance for cross-process visibility). `store(moduleName:)` returns `ScreenSaverDefaults(forModuleWithName: moduleName) as UserDefaults? ?? UserDefaults.standard`.

- [ ] **Step 5: Run the tests**

Run the command from Step 3.
Expected: PASS.

- [ ] **Step 6: Wire the host**

In `AttractorPlayerHost.start()`: build the store from `Bundle(for: ScreensaverView.self).bundleIdentifier ?? "io.github.xekchansky.AttractorSaver"`, load `SaverSettings`, log the four values with `privacy: .public`, build `AttractorPlayerSettings` (strdup the strings, pass `pool.withUnsafeBufferPointer`, free after the call) and call `attractor_player_create_with_settings`. Keep the nil-handle error path unchanged.

- [ ] **Step 7: Build the bundle**

Run: `ARCHS=arm64 ./scripts/package_release.sh "$TMPDIR/dist"`
Expected: the script prints the signature check and the zip size.

- [ ] **Step 8: Commit**

```bash
git add Host/project.yml Host/Sources/SaverSettings.swift Host/Sources/AttractorPlayerHost.swift Host/Tests/SaverSettingsTests.swift
git commit -m "feat(host): read the macOS saver settings from ScreenSaverDefaults"
```

---

### Task 5: Checkpoint — the minimal sheet and the cross-process round-trip

**Files:**
- Create: `Host/Sources/ConfigureSheet.swift`
- Modify: `Host/Sources/ScreensaverView.swift`

**Interfaces:**
- Consumes: `SaverSettings`, `SaverSettings.store(moduleName:)`.
- Produces: `@MainActor final class ConfigureSheet { init(settings: SaverSettings, onSave: @escaping (SaverSettings) -> Void); let window: NSWindow }`, extended by Task 7.

- [ ] **Step 1: Implement the minimal sheet**

A plain `NSWindow` (titled, closable, not resizable, ~320x140) with a checkbox "Show the formula overlay" initialised from `settings.showOverlay`, and OK / Cancel buttons. OK builds `var updated = settings; updated.showOverlay = checkbox.state == .on`, calls `onSave(updated)`, ends the modal session with `NSApp.endSheet(window)` and orders the window out; Cancel only dismisses.

- [ ] **Step 2: Wire `ScreensaverView`**

Override `hasConfigureSheet` to return `true`. Override `configureSheet`: on first access build a `ConfigureSheet` whose `onSave` writes to `SaverSettings.store(moduleName:)`, cache and return its window. Annotate with `@MainActor` as the rest of the class is.

- [ ] **Step 3: Build the bundle**

Run: `ARCHS=arm64 ./scripts/package_release.sh "$TMPDIR/dist"`
Expected: build and signature verification pass.

- [ ] **Step 4: STOP — ask the human partner for the checkpoint**

Give them the exact steps and wait for the answer:

```bash
killall ScreenSaverEngine legacyScreenSaver 2>/dev/null || true
rm -rf ~/Library/Screen\ Savers/AttractorSaver.saver
cp -R "$TMPDIR/dist/AttractorSaver.saver" ~/Library/Screen\ Savers/
open -b com.apple.systempreferences
```

Checklist: System Settings → Screen Saver shows **Options** for Strange Attractor; the sheet opens; unticking the overlay and pressing OK makes the next saver start draw no overlay text; ticking it back restores the text; Cancel changes nothing.

If Options is missing or the overlay does not follow the checkbox, **stop**: report the finding and the transport options from the spec's open questions; do not start Task 6.

- [ ] **Step 5: Commit**

```bash
git add Host/Sources/ConfigureSheet.swift Host/Sources/ScreensaverView.swift
git commit -m "feat(host): present the macOS configure sheet"
```

---

### Task 6: Sheet rules as a tested model

**Files:**
- Create: `Host/Sources/SheetModel.swift`
- Create: `Host/Tests/SheetModelTests.swift`
- Modify: `Host/project.yml` (add `Sources/SheetModel.swift` to the test target)

**Interfaces:**
- Consumes: nothing at runtime; mirrors `dialog_model` and `Settings::resolve_pool`.
- Produces:
  - `struct CatalogChoice: Decodable, Equatable { let id: String; let name: String }`
  - `enum SheetModel` with `choices(fromCatalogJSON: String) -> [CatalogChoice]?`, `checked(pool: [String], catalog: [CatalogChoice]) -> [Bool]`, `pool(checks: [Bool], catalog: [CatalogChoice]) -> [String]?`, `colorModeEntries: [(value: String?, label: String)]`, `colorModeIndex(for: String?) -> Int`, `pinEntries(catalog: [CatalogChoice]) -> [(value: String?, label: String)]`

- [ ] **Step 1: Write the failing tests**

`SheetModelTests.swift`:

```swift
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
```

- [ ] **Step 2: Run to verify they fail**

Add `Sources/SheetModel.swift` to the test target's sources in `project.yml`, run `xcodegen generate`, then run the test command from Task 4 Step 3. Expected: FAIL to compile, naming `SheetModel`.

- [ ] **Step 3: Implement `SheetModel.swift`**

Mirror the rules: `checked` trims/dedupes the pool, treats an empty or stale pool as every row; `pool` returns `nil` for none/all and catalog order otherwise; labels are copied from `dialog_model::color_mode_entries`; values are `TraceColorMode::as_str` names in the same order (`trail`, `age`, `depth`, `spatial`).

- [ ] **Step 4: Run the tests**

Run the Task 4 Step 3 command.
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add Host/project.yml Host/Sources/SheetModel.swift Host/Tests/SheetModelTests.swift
git commit -m "feat(host): mirror the native settings rules for the macOS sheet"
```

---

### Task 7: The full configure sheet

**Files:**
- Modify: `Host/Sources/ConfigureSheet.swift`
- Modify: `Host/Sources/ScreensaverView.swift`

**Interfaces:**
- Consumes: `SaverSettings`, `SheetModel`, `attractor_catalog_json()`.
- Produces: the final `ConfigureSheet` — same initializer plus `func reload(settings: SaverSettings, catalogJSON: String?)`.

- [ ] **Step 1: Extend the sheet UI**

Add a pin `NSPopUpButton`, an `NSScrollView` holding an `NSStackView` of checkbox `NSButton`s (titles from the catalog names), a colour-mode `NSPopUpButton` (five entries from `SheetModel.colorModeEntries`), keep the overlay checkbox, and add Select all / Clear all next to the list. Layout with Auto Layout in a fixed-size window; no xib. `reload` repopulates every control. If `catalogJSON` is `nil` or fails to decode, show a label "The attractor catalog could not be read" and disable OK.

- [ ] **Step 2: Save the full model on OK**

Build `SaverSettings(pin: selectedPin, pool: SheetModel.pool(checks:catalog:), colorMode: selectedMode, showOverlay: checkbox)`, call `onSave`, dismiss. `selectedPin` is `nil` for "Random each time".

- [ ] **Step 3: Reload on every presentation, supply the catalog**

In `ScreensaverView.configureSheet`, before returning the cached window, call `reload(settings: SaverSettings.load(from: store), catalogJSON: catalogJSON())`. Read the catalog once through `attractor_catalog_json()` and decode with `String(cString:)`. Cancel must not touch the store.

- [ ] **Step 4: Run the tests and build**

Run the Task 4 Step 3 test command and `ARCHS=arm64 ./scripts/package_release.sh "$TMPDIR/dist"`.
Expected: tests PASS, bundle builds and signs.

- [ ] **Step 5: Manual checklist with the human partner**

Reinstall the bundle (Task 5 Step 4 commands) and verify: the pin persists and a pinned attractor runs; the pool persists and only pooled attractors appear over several launches; each colour mode is visible; overlay off/on works; Cancel leaves everything unchanged; opening the sheet again shows the saved state.

- [ ] **Step 6: Commit**

```bash
git add Host/Sources/ConfigureSheet.swift Host/Sources/ScreensaverView.swift
git commit -m "feat(host): edit pin, pool, colour mode and overlay in the macOS sheet"
```

---

### Task 8: CI, documentation and the iteration record

**Files:**
- Modify: `.github/workflows/ci.yml` (`macos` job)
- Modify: `AGENTS.md` (build and test section)
- Modify: `README.md`, `README.ru.md` (macOS section)
- Modify: `docs/roadmap.md` (item 3)
- Modify: `rust/STATUS.md` (new iteration entry, current state, next iteration)

**Interfaces:** none.

- [ ] **Step 1: Run the host tests in CI**

Append to the `macos` job after the bundle build:

```yaml
      - name: Run the host tests
        run: |
          cd Host
          xcodegen generate
          xcodebuild test -project AttractorHost.xcodeproj -scheme AttractorHostTests \
            -configuration Debug -destination 'platform=macOS' \
            -derivedDataPath "$RUNNER_TEMP/host-tests" ARCHS="$(uname -m)"
```

- [ ] **Step 2: Document the test command in `AGENTS.md`**

Add the `xcodebuild test` line next to the existing bundle-build block, with one sentence that the target compiles the Foundation-only settings and sheet model.

- [ ] **Step 3: Update the READMEs**

In the macOS section of `README.md` and `README.ru.md`, add one sentence: the saver is configured through **Options** in System Settings → Screen Saver, which sets the attractor, the random pool, the colour mode and the overlay. Do not describe a JSON file for macOS. If the manual pass recorded the store's path, add it to macOS troubleshooting.

- [ ] **Step 4: Update the roadmap**

Mark item 3's macOS slice delivered: storage in `ScreenSaverDefaults`, sheet with the four controls, settings apply on the next start. Record the answered Options question and the remaining Linux front-end.

- [ ] **Step 5: Record the iteration in `rust/STATUS.md`**

Add the iteration entry (files, C ABI additions, the macOS file-path removal, checkpoint result, manual checklist state, deferred items) and update **Current state** with the date and the next item.

- [ ] **Step 6: Run the full gates**

```bash
cd rust
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo clippy -p attractor-windows-saver -p attractor-gpu \
  --target x86_64-pc-windows-gnu --all-targets -- -D warnings
cargo clippy -p attractor-linux-saver -p attractor-gpu \
  --target x86_64-unknown-linux-gnu --all-targets -- -D warnings
cargo clippy -p attractor-ffi -p attractor-gpu \
  --target aarch64-linux-android --all-targets -- -D warnings
cargo clippy -p attractor-wasm --target wasm32-unknown-unknown --all-targets -- -D warnings
```

Then, from the repository root:

```bash
cd Host && xcodegen generate && cd ..
ARCHS=arm64 ./scripts/package_release.sh "$TMPDIR/dist-final"
cd Host && xcodebuild test -project AttractorHost.xcodeproj -scheme AttractorHostTests \
  -destination 'platform=macOS' -derivedDataPath "$TMPDIR/host-tests-final" ARCHS=arm64
```

Expected: all green. GPU-backed Rust tests may skip with a printed reason inside the agent sandbox; record that honestly rather than claiming they ran.

- [ ] **Step 7: Commit**

```bash
git add .github/workflows/ci.yml AGENTS.md README.md README.ru.md docs/roadmap.md rust/STATUS.md
git commit -m "docs: record the macOS native settings iteration"
```

---

## Self-review notes

- Spec coverage: storage (Tasks 1, 3, 4), C ABI (Tasks 2, 3), sheet (Tasks 5-7), tests (Tasks 2-4, 6, 8), docs (Task 8), checkpoint (Task 5).
- Type consistency: `SaverSettings` fields are used identically in Tasks 4-7; `SheetModel` signatures match between Task 6 and Task 7; C struct field names match `lib.rs` and the header.
- The checkpoint gate is explicit and stops the plan before the full UI if the transport does not work.
