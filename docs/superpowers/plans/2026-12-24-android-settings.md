# Android Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the Android live wallpaper the same pin, random pool, colour mode and overlay settings the desktop shells have, edited in the picker and applied when the engine starts.

**Architecture:** Kotlin owns storage (`SharedPreferences` under the JSON key names) and a pure `SettingsModel` for the picker rules and the storage mapping, tested with JUnit on the JVM. The four values cross JNI as typed arguments into a pure Rust `settings_from_fields` mapper, which builds the shared `Settings`; `create_player` applies overlay, colour mode and the pool as the restart catalog.

**Tech Stack:** Kotlin (AGP, JDK 17, minSdk 26), JUnit 4 (test-only), Rust `jni` 0.21, `attractor-shell::Settings`, `attractor-player`.

**Spec:** `docs/superpowers/specs/2026-12-24-android-settings-design.md`

## Global Constraints

- Settings keys are the JSON keys verbatim: `attractor`, `attractors`, `color_mode`, `show_overlay`; absent means the default (`None`, empty pool, `None`, `true`).
- Colour-mode values are `trail`, `age`, `depth`, `spatial` (`TraceColorMode::as_str`); any other stored value means "attractor default".
- Labels are English and copied from `dialog_model` / `SheetModel`; no localisation.
- `minSdk` 26, `targetSdk`/`compileSdk` 35, JDK 17, `jni` 0.21.
- The only new dependency is `junit:junit:4.13.2`, `testImplementation` only. No new Rust dependency, no Material, no layout XML.
- The six JNI entry points keep their names; only `create` gains parameters.
- An unavailable catalog disables Save; stored values are never reset by the picker.
- A wrong-typed stored value degrades that one field; it must never throw.

## Review Focus

1. **Unavailable catalog on Save** — opening the picker when `NativeBridge.catalog()` returns nothing must not reset the stored model; Save is disabled and Set as wallpaper skips saving.
2. **Wrong-typed / hand-edited prefs** — `getStringSet`/`getBoolean` type mix-ups must not throw `ClassCastException` in the picker or the render thread; each field falls back to its default.
3. **Stale pool after a catalog change** — a pool naming no current attractor must behave as the whole catalog: every row checked, random draw still works.
4. **Pin outside the pool** — the pin still wins, both in the picker's semantics and in `selection::choose` after `settings_from_fields`.
5. **Unknown or blank colour mode over JNI** — must fall back to the sampled mode while keeping the pin, the pool and the overlay.

## File Structure

| File | Responsibility |
| --- | --- |
| `rust/shells/android/app/src/main/kotlin/…/SettingsModel.kt` | Pure picker rules, colour-mode list, storage mapping |
| `rust/shells/android/app/src/test/kotlin/…/SettingsModelTest.kt` | JUnit tests for everything above |
| `rust/shells/android/app/src/main/kotlin/…/Preferences.kt` | `SharedPreferences` adapter over `SettingsModel` |
| `rust/shells/android/app/src/main/kotlin/…/SettingsActivity.kt` | Picker screen |
| `rust/shells/android/app/src/main/kotlin/…/NativeBridge.kt` | Kotlin half of the JNI contract |
| `rust/shells/android/app/src/main/kotlin/…/AttractorWallpaperService.kt` | Reads the model, calls `create` |
| `rust/shells/android/app/src/main/res/values/strings.xml` | The new labels |
| `rust/crates/attractor-ffi/src/android_support.rs` | `settings_from_fields`, host tests |
| `rust/crates/attractor-ffi/src/android.rs` | JNI `create`, `create_player`, string-array reader |
| `rust/crates/attractor-ffi/tests/android_bridge.rs` | Name drift plus the widened `create` contract |

---

### Before Task 1: commit the design and the plan

```bash
git add docs/superpowers/specs/2026-12-24-android-settings-design.md \
  docs/superpowers/plans/2026-12-24-android-settings.md
git commit -m "docs: add the Android settings design and plan"
```

This mirrors how the I24 iteration recorded its design and plan before coding.

---

### Task 1: Kotlin settings model, storage mapping, JUnit and CI

**Files:**
- Create: `rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/SettingsModel.kt`
- Create: `rust/shells/android/app/src/test/kotlin/com/xekchansky/strangeattractor/SettingsModelTest.kt`
- Modify: `rust/shells/android/app/build.gradle.kts`
- Modify: `.github/workflows/ci.yml` (the `android` job's "Build and lint the APK" step)
- Modify: `AGENTS.md` (the Android `./gradlew` line)

**Interfaces:**
- Consumes: nothing.
- Produces:
  ```kotlin
  data class SaverSettings(
      val pin: String?,        // null = random each time
      val pool: List<String>,  // empty = the whole catalog
      val colorMode: String?,  // null = the attractor's own
      val showOverlay: Boolean,
  )

  object SettingsModel {
      fun colorModeValues(): List<String?>          // [null, "trail", "age", "depth", "spatial"]
      fun colorModeIndex(colorMode: String?): Int   // unknown → 0
      fun checked(pool: Collection<String>, ids: List<String>): List<Boolean>
      fun pool(checks: List<Boolean>, ids: List<String>): List<String>?
      fun canSave(ids: List<String>): Boolean
      fun fromStorage(values: Map<String, Any?>): SaverSettings
      fun toStorage(settings: SaverSettings): Map<String, Any>
  }
  ```

- [ ] **Step 1: Add the test dependency and source set**

In `rust/shells/android/app/build.gradle.kts`, inside `android { … }` next to the existing `main` source-set block add:

```kotlin
    // The Kotlin sources live in `src/main/kotlin`, the layout the rest of the
    // repository uses; the JVM unit tests follow the same layout.
    sourceSets.getByName("test") {
        java.srcDirs("src/test/kotlin")
    }
```

and after the `android { … }` block:

```kotlin
dependencies {
    // Test-only: the picker rules are pure Kotlin and run on the host JVM.
    testImplementation("junit:junit:4.13.2")
}
```

- [ ] **Step 2: Write the failing test**

Create `rust/shells/android/app/src/test/kotlin/com/xekchansky/strangeattractor/SettingsModelTest.kt`:

```kotlin
package com.xekchansky.strangeattractor

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsModelTest {
    private val ids = listOf("lorenz", "rossler", "aizawa")

    @Test
    fun checked_marks_every_row_when_the_pool_is_empty() {
        assertEquals(listOf(true, true, true), SettingsModel.checked(emptyList(), ids))
    }

    @Test
    fun checked_marks_every_row_when_the_pool_is_stale() {
        assertEquals(listOf(true, true, true), SettingsModel.checked(listOf("gone"), ids))
    }

    @Test
    fun checked_marks_the_named_rows_and_ignores_blanks_and_duplicates() {
        assertEquals(
            listOf(false, true, true),
            SettingsModel.checked(listOf(" aizawa ", "rossler", "aizawa", ""), ids),
        )
    }

    @Test
    fun pool_is_absent_when_nothing_is_checked() {
        assertNull(SettingsModel.pool(listOf(false, false, false), ids))
    }

    @Test
    fun pool_is_absent_when_everything_is_checked() {
        assertNull(SettingsModel.pool(listOf(true, true, true), ids))
    }

    @Test
    fun pool_lists_checked_ids_in_catalog_order() {
        assertEquals(listOf("rossler", "aizawa"), SettingsModel.pool(listOf(false, true, true), ids))
    }

    @Test
    fun a_short_check_list_is_padded_with_unchecked_rows() {
        assertEquals(listOf("lorenz"), SettingsModel.pool(listOf(true), ids))
    }

    @Test
    fun color_mode_values_start_with_the_attractor_default() {
        assertEquals(listOf(null, "trail", "age", "depth", "spatial"), SettingsModel.colorModeValues())
    }

    @Test
    fun color_mode_index_falls_back_to_the_default() {
        assertEquals(0, SettingsModel.colorModeIndex(null))
        assertEquals(0, SettingsModel.colorModeIndex("rainbow"))
        assertEquals(2, SettingsModel.colorModeIndex("age"))
    }

    @Test
    fun can_save_needs_at_least_one_row() {
        assertTrue(SettingsModel.canSave(ids))
        assertFalse(SettingsModel.canSave(emptyList()))
    }

    @Test
    fun from_storage_reads_the_four_keys() {
        val settings =
            SettingsModel.fromStorage(
                mapOf(
                    "attractor" to "lorenz",
                    "attractors" to setOf("lorenz", "aizawa"),
                    "color_mode" to "age",
                    "show_overlay" to false,
                ),
            )
        assertEquals(SaverSettings("lorenz", listOf("lorenz", "aizawa"), "age", false), settings)
    }

    @Test
    fun from_storage_ignores_wrong_types_and_missing_keys() {
        val settings =
            SettingsModel.fromStorage(
                mapOf(
                    "attractor" to 7,
                    "attractors" to "lorenz",
                    "color_mode" to 3,
                    "show_overlay" to "no",
                ),
            )
        assertEquals(SaverSettings(null, emptyList(), null, true), settings)
    }

    @Test
    fun from_storage_drops_a_blank_pin_an_unknown_mode_and_non_string_pool_entries() {
        val settings =
            SettingsModel.fromStorage(
                mapOf(
                    "attractor" to "   ",
                    "attractors" to setOf("lorenz", 5),
                    "color_mode" to "rainbow",
                ),
            )
        assertEquals(SaverSettings(null, listOf("lorenz"), null, true), settings)
    }

    @Test
    fun to_storage_writes_only_non_defaults() {
        assertEquals(
            emptyMap<String, Any>(),
            SettingsModel.toStorage(SaverSettings(null, emptyList(), null, true)),
        )
        assertEquals(
            mapOf(
                "attractor" to "lorenz",
                "attractors" to setOf("lorenz"),
                "color_mode" to "age",
                "show_overlay" to false,
            ),
            SettingsModel.toStorage(SaverSettings("lorenz", listOf("lorenz"), "age", false)),
        )
    }

    @Test
    fun storage_round_trips_through_the_model() {
        val settings = SaverSettings("aizawa", listOf("aizawa", "hadley"), "spatial", false)
        assertEquals(settings, SettingsModel.fromStorage(SettingsModel.toStorage(settings)))
    }
}
```

- [ ] **Step 3: Run the tests to verify they fail**

```bash
cd rust/shells/android
./gradlew testDebugUnitTest
```

Expected: compilation fails with unresolved references to `SettingsModel` / `SaverSettings`. If Gradle cannot resolve JUnit because the sandbox blocks Maven Central, note it and continue — CI is the gate (spec's risk note).

- [ ] **Step 4: Implement `SettingsModel.kt`**

Create `rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/SettingsModel.kt` with the `SaverSettings` data class and the `SettingsModel` object from the Interfaces block. Required behaviour:

- Keys as constants: `"attractor"`, `"attractors"`, `"color_mode"`, `"show_overlay"`.
- `checked`: trim the pool ids, drop blanks, dedup; an empty result or one disjoint from `ids` returns all `true`; otherwise each id is `true` iff named.
- `pool`: pad a short `checks` list with `false`; return `null` when none or all rows are checked; otherwise the checked ids in `ids` order.
- `colorModeValues`: a private `listOf(null, "trail", "age", "depth", "spatial")`; `colorModeIndex` uses `indexOf(…).coerceAtLeast(0)`.
- `canSave`: `ids.isNotEmpty()`.
- `fromStorage`: `"attractor"` as `String` trimmed, blank → `null`; `"attractors"` as `Set<*>` filtered with `filterIsInstance<String>()`, anything else → empty; `"color_mode"` as `String` only when it is one of the known values, else `null`; `"show_overlay"` as `Boolean`, else `true`.
- `toStorage`: only non-defaults — a non-null pin, a non-empty pool as `Set<String>`, a non-null mode, and `false` for the overlay.

- [ ] **Step 5: Run the tests to verify they pass**

```bash
cd rust/shells/android
./gradlew testDebugUnitTest
```

Expected: `BUILD SUCCESSFUL`, 15 tests, no failures.

- [ ] **Step 6: Add the CI step and the AGENTS line**

In `.github/workflows/ci.yml`, the `android` job's "Build and lint the APK" step becomes:

```yaml
      - name: Test, build and lint the APK
        working-directory: rust/shells/android
        run: ./gradlew testDebugUnitTest assembleDebug lint
```

In `AGENTS.md`, the Android recipe changes `./gradlew assembleDebug lint` to `./gradlew testDebugUnitTest assembleDebug lint`.

- [ ] **Step 7: Commit**

```bash
git add rust/shells/android/app/build.gradle.kts \
  rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/SettingsModel.kt \
  rust/shells/android/app/src/test/kotlin/com/xekchansky/strangeattractor/SettingsModelTest.kt \
  .github/workflows/ci.yml AGENTS.md
git commit -m "feat(android): model the wallpaper settings and test the picker rules"
```

---

### Task 2: Preferences adapter and the picker screen

**Files:**
- Modify: `rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/Preferences.kt`
- Modify: `rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/SettingsActivity.kt`
- Modify: `rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/AttractorWallpaperService.kt` (pin read only)
- Modify: `rust/shells/android/app/src/main/res/values/strings.xml`
- Modify: `rust/shells/android/README.md` (Settings section and manual checklist)
- Modify: `README.md` and `README.ru.md` (the "Android" install step's picker sentence)

**Interfaces:**
- Consumes: `SaverSettings`, `SettingsModel.fromStorage`, `SettingsModel.toStorage`, `SettingsModel.checked`, `SettingsModel.pool`, `SettingsModel.colorModeValues`, `SettingsModel.colorModeIndex`, `SettingsModel.canSave`.
- Produces: `Preferences.load(context: Context): SaverSettings`, `Preferences.save(context: Context, settings: SaverSettings)`.

- [ ] **Step 1: Rewrite `Preferences.kt`**

Replace the single-key object with the adapter:

- `load(context)` returns `SettingsModel.fromStorage(context.getSharedPreferences(FILE_NAME, MODE_PRIVATE).all)`.
- `save(context, settings)` opens an editor, removes all four known keys, then applies `SettingsModel.toStorage(settings)`: `String` → `putString`, `Boolean` → `putBoolean`, `Set<*>` → `putStringSet` with `filterIsInstance<String>().toSet()`, any other type → `error("unsupported settings value")`; finally `apply()`.

- [ ] **Step 2: Point the wallpaper service at the new loader**

In `AttractorWallpaperService.RenderThread.run`, replace `val attractor = Preferences.attractor(this@AttractorWallpaperService)` with `val settings = Preferences.load(this@AttractorWallpaperService)` and pass `settings.pin ?: ""` as the `attractor` argument. The `create` call stays otherwise unchanged until Task 3.

- [ ] **Step 3: Add the strings**

Add to `strings.xml` (keep `attractor_random`, replace `settings_intro`):

```xml
    <string name="settings_intro">Choose the attractor and the random pool, the colour mode and the formula overlay. The choice applies the next time the wallpaper starts.</string>
    <string name="settings_catalog_error">The attractor catalog is unavailable, so the settings cannot be changed.</string>
    <string name="pin_title">Attractor</string>
    <string name="pool_title">Random pool</string>
    <string name="select_all">Select all</string>
    <string name="clear_all">Clear all</string>
    <string name="color_mode_title">Colour mode</string>
    <string name="color_mode_default">Attractor default</string>
    <string name="color_mode_trail">Trail (rainbow along the trace)</string>
    <string name="color_mode_age">Age (black to white fade)</string>
    <string name="color_mode_depth">Depth (distance to camera)</string>
    <string name="color_mode_spatial">Spatial (x/y/z as red/green/blue)</string>
    <string name="overlay_title">Show the formula overlay</string>
```

- [ ] **Step 4: Rewrite `SettingsActivity`**

Build one `ScrollView` containing a vertical `LinearLayout` with a 24 dp padding:

1. intro `TextView`;
2. if `SettingsModel.canSave(ids)` is false: the catalog-error `TextView`, Save disabled, and Set as wallpaper launches without saving;
3. otherwise, in order: "Attractor" label + spinner (`R.string.attractor_random` at index 0, then catalog names; initial selection `stored.pin?.let { ids.indexOf(it).coerceAtLeast(0) } ?: 0`), "Random pool" label + one `CheckBox` per catalog entry (initial state from `SettingsModel.checked(stored.pool, ids)`) + a row with Select all / Clear all (set every checkbox), "Colour mode" label + spinner over `R.string.color_mode_*` labels with the index from `SettingsModel.colorModeIndex(stored.colorMode)`, "Show the formula overlay" label + `Switch` initialised from `stored.showOverlay`, Save, Set as wallpaper;
4. Save and Set as wallpaper both build a `SaverSettings(ids[pinIndex].ifEmpty { null }, SettingsModel.pool(checks, ids) ?: emptyList(), modeValues[modeIndex], overlay.isChecked)` and call `Preferences.save`; the existing Toast and the `WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER` intent stay as they are.

- [ ] **Step 5: Build and lint the APK**

```bash
cd rust/shells/android
./gradlew assembleDebug lint
```

Expected: `BUILD SUCCESSFUL` and lint reports `No issues found.`

- [ ] **Step 6: Update the Android README**

In `rust/shells/android/README.md`:

- The path table row for `Preferences.kt` becomes "The four settings values in `SharedPreferences`".
- The row for `SettingsActivity.kt` becomes "Pin, random pool, colour mode and overlay picker; also the system's live-wallpaper settings screen".
- The Settings section documents the four keys and their types, the absence-means-default rule, the "unavailable catalog disables Save" rule, and that a change applies on the next engine start.
- The manual checklist gains: a pool-restricted run shows only pooled attractors; a pin outside the pool still runs pinned; a colour mode of Age is grayscale and "Attractor default" varies; overlay off hides the corner text; a wrong-typed pref degrades the field without a crash.

- [ ] **Step 7: Update the root READMEs**

Both READMEs' Android install step currently says the picker "chooses the attractor (or *Random each time*)". Replace that sentence with one that lists the four controls, keeping the two documents in sync:

- `README.md`: "The picker inside the wallpaper preferences chooses the attractor (or *Random each time*), the random pool, the colour mode and whether the formula overlay is drawn."
- `README.ru.md`: "Пикер в настройках обоев выбирает аттрактор (или *Случайный каждый раз*), пул случайного выбора, режим цвета и показ формулы поверх картинки."

- [ ] **Step 8: Commit**

```bash
git add rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/{Preferences,SettingsActivity,AttractorWallpaperService}.kt \
  rust/shells/android/app/src/main/res/values/strings.xml \
  rust/shells/android/README.md README.md README.ru.md
git commit -m "feat(android): edit pin, pool, colour mode and overlay in the picker"
```

---

### Task 3: Rust settings mapping and the widened JNI `create`

**Files:**
- Modify: `rust/crates/attractor-ffi/src/android_support.rs`
- Modify: `rust/crates/attractor-ffi/src/android.rs`
- Modify: `rust/crates/attractor-ffi/tests/android_bridge.rs`
- Modify: `rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/NativeBridge.kt`
- Modify: `rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/AttractorWallpaperService.kt`
- Modify: `rust/shells/android/README.md` (bridge contract paragraph)

**Interfaces:**
- Consumes: `SaverSettings` (Task 1), `Preferences.load` (Task 2), `attractor_shell::{Settings, selection}`, `attractor_core::{SplitMix64, TraceColorMode}`.
- Produces:
  ```rust
  pub fn settings_from_fields(
      pin: &str, pool: &[String], color_mode: &str, show_overlay: bool,
  ) -> Settings
  ```
  and the Kotlin entry point
  ```kotlin
  external fun create(
      surface: Surface, width: Int, height: Int, seed: Long,
      attractor: String, pool: Array<String>, colorMode: String,
      showOverlay: Boolean, overlayScale: Float,
  ): Long
  ```

- [ ] **Step 1: Write the failing mapping tests**

In `android_support.rs`, replace the three `settings_from_id` tests with:

```rust
    #[test]
    fn a_blank_pin_means_random() {
        let settings = settings_from_fields("  ", &[], "", true);
        assert_eq!(settings.attractor, None);
        assert!(settings.attractors.is_empty());
        assert_eq!(settings.color_mode, None);
        assert!(settings.show_overlay);
    }

    #[test]
    fn a_pin_is_trimmed_and_kept() {
        assert_eq!(
            settings_from_fields(" lorenz ", &[], "", true)
                .attractor
                .as_deref(),
            Some("lorenz")
        );
    }

    #[test]
    fn the_pool_passes_through_as_written() {
        let settings = settings_from_fields("", &[" lorenz ".to_owned(), "aizawa".to_owned()], "", false);
        assert_eq!(settings.attractors, [" lorenz ", "aizawa"]);
        assert!(!settings.show_overlay);
    }

    #[test]
    fn a_known_colour_mode_is_parsed() {
        assert_eq!(
            settings_from_fields("", &[], "age", true).color_mode,
            Some(TraceColorMode::Age)
        );
    }

    #[test]
    fn an_unknown_colour_mode_falls_back_to_sampled_and_keeps_the_rest() {
        let settings = settings_from_fields("lorenz", &["lorenz".to_owned()], "rainbow", false);
        assert_eq!(settings.attractor.as_deref(), Some("lorenz"));
        assert_eq!(settings.attractors, ["lorenz"]);
        assert_eq!(settings.color_mode, None);
        assert!(!settings.show_overlay);
    }

    #[test]
    fn a_pin_outside_the_pool_still_wins() {
        let catalog = selection::validated_catalog().expect("the bundled catalog validates");
        let settings = settings_from_fields("hadley", &["lorenz".to_owned()], "", true);
        let mut rng = SplitMix64::new(3);
        let selection = selection::choose(&settings, &catalog, &mut rng).expect("the selection is built");
        assert_eq!(selection.descriptor.id, "hadley");
    }
```

Add `use attractor_core::{SplitMix64, TraceColorMode};` to the test module's imports.

- [ ] **Step 2: Run the tests to verify they fail**

```bash
cd rust
cargo test -p attractor-ffi --lib
```

Expected: compilation fails — `settings_from_fields` is not defined.

- [ ] **Step 3: Implement `settings_from_fields`**

Replace `settings_from_id` with `settings_from_fields` in `android_support.rs`:

- trim the pin; blank → `None`;
- `pool.to_vec()` as written (the resolver trims and orders later);
- trim the mode; blank → `None`; otherwise `TraceColorMode::from_name`, and when that is `None` log one `log::warn!` naming the ignored value;
- `show_overlay` copied through.

Update the module doc comment: an unknown mode drops only the mode (preferences are field-wise; the file's whole-model rule does not apply).

- [ ] **Step 4: Run the tests to verify they pass**

```bash
cd rust
cargo test -p attractor-ffi --lib
```

Expected: all `android_support` tests pass.

- [ ] **Step 5: Write the failing bridge-contract test**

Add to `tests/android_bridge.rs`:

```rust
/// The text of the Kotlin `create` declaration, up to its return type.
fn kotlin_create_signature() -> String {
    let rest = &NATIVE_BRIDGE_KT[NATIVE_BRIDGE_KT
        .find("external fun create(")
        .expect("Kotlin declares create")..];
    rest[..rest.find("): Long").expect("create returns Long")].to_owned()
}

/// The text of the Rust `create` declaration, up to its return type.
fn rust_create_signature() -> String {
    let rest = &ANDROID_RS[ANDROID_RS
        .find("NativeBridge_create(")
        .expect("Rust exports create")..];
    rest[..rest.find("-> jlong").expect("create returns jlong")].to_owned()
}

#[test]
fn the_create_contract_carries_the_settings_model() {
    let kotlin = kotlin_create_signature();
    for parameter in ["pool: Array<String>", "colorMode: String", "showOverlay: Boolean"] {
        assert!(kotlin.contains(parameter), "Kotlin create lacks `{parameter}`");
    }
    let rust = rust_create_signature();
    for parameter in ["pool: JObjectArray", "color_mode: JString", "show_overlay: jboolean"] {
        assert!(rust.contains(parameter), "Rust create lacks `{parameter}`");
    }
}
```

- [ ] **Step 6: Run it to verify it fails**

```bash
cd rust
cargo test -p attractor-ffi --test android_bridge
```

Expected: `the_create_contract_carries_the_settings_model` fails on the first missing Kotlin parameter.

- [ ] **Step 7: Widen the Rust bridge**

In `android.rs`:

- Import `jni::objects::{JObject, JObjectArray, JString}`, `jni::sys::jboolean`, and `attractor_shell::Settings` (keep `selection`).
- Change `create_player` to take `settings: &Settings` instead of `attractor: &str`; inside, compute `let restart_catalog = settings.resolve_pool(&catalog);` before `selection::choose(settings, &catalog, &mut rng)`, set `show_overlay: settings.show_overlay` and `color_mode: settings.color_mode` in `PlayerOptions`, and pass `restart_catalog` as `Player::new`'s catalog argument.
- Add a private reader:

  ```rust
  fn read_string_array(env: &JNIEnv<'_>, values: &JObjectArray<'_>) -> Result<Vec<String>, String>
  ```

  A null array is `Ok(Vec::new())`; otherwise read the length with `env.get_array_length(values)`, each element with `env.get_object_array_element`, and each string with `env.get_string(&JString::from(element))`, mapping every JNI error to a message naming the entry index.
- The JNI `create` entry takes the new parameters (`pool: JObjectArray`, `color_mode: JString`, `show_overlay: jboolean` before `overlay_scale`), reads both strings through the existing error path, calls `read_string_array`, builds `settings_from_fields(&attractor, &pool, &color_mode, show_overlay != 0)`, and passes `&settings` to `create_player`.
- Drop `settings_from_id` from the imports and the module; the doc comment keeps its six-entry-point statement.

- [ ] **Step 8: Update the Kotlin half**

`NativeBridge.create` gains `pool: Array<String>`, `colorMode: String`, `showOverlay: Boolean` in the order the contract test expects, with doc lines: blank `attractor` draws randomly, an empty `pool` is the whole catalog, blank `colorMode` keeps the attractor's own, `showOverlay` draws the formula.

In `AttractorWallpaperService`, pass `settings.pool.toTypedArray()`, `settings.colorMode ?: ""` and `settings.showOverlay` after `settings.pin ?: ""`.

- [ ] **Step 9: Run the tests, the formatter and the cross-clippy**

```bash
cd rust
cargo fmt --check
cargo test -p attractor-ffi
cargo clippy -p attractor-ffi -p attractor-gpu --target aarch64-linux-android --all-targets -- -D warnings
```

Expected: the bridge tests pass on the host, and the Android-target clippy is clean. If `fmt --check` fails, run `cargo fmt` and repeat.

- [ ] **Step 10: Update the README bridge paragraph**

In `rust/shells/android/README.md`, the JNI paragraph states the `create` arguments including the pool array, the colour-mode name and the overlay flag, and that `settings_from_fields` logs and ignores an unknown mode.

- [ ] **Step 11: Commit**

```bash
git add rust/crates/attractor-ffi/src/{android,android_support}.rs \
  rust/crates/attractor-ffi/tests/android_bridge.rs \
  rust/shells/android/app/src/main/kotlin/com/xekchansky/strangeattractor/{NativeBridge,AttractorWallpaperService}.kt \
  rust/shells/android/README.md
git commit -m "feat(android): carry the settings model across JNI"
```

---

### Task 4: Record the iteration and run the full gate

**Files:**
- Modify: `docs/roadmap.md`
- Modify: `rust/STATUS.md`

**Interfaces:**
- Consumes: everything above.
- Produces: the iteration record; no code.

- [ ] **Step 1: Mark roadmap item 5 delivered**

In `docs/roadmap.md`: item 5's heading becomes "delivered"; its "Current state" says the picker stores the four values in `SharedPreferences` under the JSON keys and carries them as typed JNI arguments, applying them on the next engine start; the "Suggested order" list drops it; the transport open question is answered ("one array plus two typed values and a flag; the Kotlin and Rust halves ship in one APK, so the C ABI's hand-written struct was not needed").

- [ ] **Step 2: Add the `rust/STATUS.md` entry**

After the I24 entry, add an iteration entry (date 2026-12-24) naming: the Kotlin `SettingsModel` and its JUnit tests, the four prefs keys, the picker controls, the widened `create` contract, `settings_from_fields`, the unknown-mode ruling (drops only the mode), the restart-catalog fix, `canSave` + per-field type tolerance and their rulings, the CI step, and the manual checklist as pending with the reviewer.

- [ ] **Step 3: Run the workspace gate**

```bash
cd rust
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: all three clean; GPU-backed tests may skip with a printed reason in the sandbox.

- [ ] **Step 4: Run the Android gate**

```bash
cd rust/shells/android
./gradlew testDebugUnitTest assembleDebug lint
```

Expected: tests pass, APK assembles, lint reports `No issues found.` If the sandbox blocks JUnit resolution, record that and rely on the CI `android` job.

- [ ] **Step 5: Commit**

```bash
git add docs/roadmap.md rust/STATUS.md
git commit -m "docs: record the Android settings iteration"
```

---

## Self-Review Notes

- Spec coverage: goals map to Tasks 1–3, the restart-catalog fix to Task 3, tests/CI to Tasks 1 and 4, documentation to Tasks 2, 3 and 4, and both builder-check calls to Tasks 1 (`canSave`, `fromStorage`) and 2 (the disabled-Save branch).
- The manual emulator/phone pass is deliberately not a plan task: it needs a device and the reviewer, and `rust/STATUS.md` records it as pending.
