# Android settings — design

Date: 2026-12-24
Status: draft for approval
Predecessor: I23 (`2026-12-20-native-settings-design.md`), the macOS native
settings iteration (`2026-12-21-macos-native-settings-design.md`) and item 5 of
`docs/roadmap.md`.

## Intent

The desktop shells already let the user choose the pinned attractor, the
random pool, the colour mode and the formula overlay; Android still has only
the pin. The live wallpaper is therefore the last shell where a user cannot
say "draw from these six attractors, always in grayscale, without the corner
text". The roadmap's item 5 asks for parity, and the shared model, the pool
resolver and the rules the two desktop front-ends implement already exist —
this iteration moves them onto Android rather than inventing anything new.

## Goals

- The wallpaper applies pin, pool, colour mode and overlay, stored in
  `SharedPreferences` under the same keys `settings.json` uses.
- The picker edits exactly that model: the pin spinner, a checklist of the
  random pool with Select all / Clear all, a colour-mode spinner and an
  overlay switch — the same shape as the Windows dialog and the macOS sheet.
- The picker lists exactly the attractors the player can run (the validated
  catalog), and the colour-mode values are the stable names the catalog, CLI
  and web URL share.
- The picker never saves a model it cannot display: when the catalog cannot
  be listed, Save is unavailable and the stored values stay untouched, the
  same rule as the macOS sheet.
- The pure Kotlin rules (checks from the pool, pool from checks, colour-mode
  index) are covered by JVM unit tests the Android CI job runs.
- The player's restart catalog on Android becomes the pool, closing the I23
  parity gap (`android.rs` passes the full catalog today).
- No behaviour change on macOS, Windows, Linux or the web; no new Rust
  dependency.

## Non-goals

- Pushing an edit into an already running engine. Like every other shell, a
  change applies when the wallpaper next starts (re-apply, lock/unlock).
- Roadmap item 4 — making "Attractor default" mean a fixed per-attractor
  scheme. Android inherits the current meaning: the mode sampled with the
  selection.
- Roadmap item 1 (named palettes) and item 3 (Linux settings UI).
- Localisation: labels stay English, like the Windows dialog and macOS sheet.
- New settings keys, or migrating anything.

## Constraints

- `jni` 0.21; `minSdk` 26, `targetSdk`/`compileSdk` 35, JDK 17.
- JNI names are spelled on both sides; `tests/android_bridge.rs` fails on
  drift. A signature change is invisible to that test, so the widened `create`
  contract gets its own pinned test.
- The Kotlin and Rust halves ship in one APK, so widening `create` is cheap —
  unlike the hand-maintained C ABI, where Swift and Rust build separately.
- The picker has no layout XML today; views are built in code. The Android
  Gradle project has no test dependencies yet.
- `SharedPreferences` `getStringSet` returns a set the caller must not mutate;
  the pool is a set of ids whose order is irrelevant because
  `Settings::resolve_pool` keeps catalog order.

## Approaches considered

### Transport of the settings across JNI

**A1 — typed arguments (chosen).** `create` gains `pool: Array<String>`,
`colorMode: String` (blank = attractor default) and `showOverlay: Boolean`.
Rust maps the fields into `Settings` in a pure, host-tested
`android_support` function; Kotlin stores the pool as a `StringSet` and the
other values as a `String`/`Boolean`. No JSON in Kotlin, and the mapping
rules live where `cargo test` reaches them.

**A2 — one JSON string deserialised with serde.** Reuses the file contract
verbatim and never needs another signature change, but Kotlin must build the
JSON through `org.json`, which is a stub in JVM unit tests, so the assembly
would sit untested in the Activity, and "tolerant parsing" would be split
across two languages.

**A3 — the whole model as four flattened strings.** Rejected: the pool would
need a separator, reintroducing escaping by hand.

### Where the picker rules live

**B1 — a pure Kotlin `SettingsModel.kt` with JUnit tests (chosen).** Mirrors
`dialog_model` (Windows) and `SheetModel` (macOS): the same three rules,
tested on the host JVM, with the Activity only moving data. Adds one
test-only dependency, `junit:junit:4.13.2`, and one CI step.

**B2 — no Kotlin tests.** Cheaper, but makes the Android rules the only
untested mirror of the resolver, which is exactly what the project avoids
elsewhere.

**B3 — the rules in Rust behind extra JNI functions.** One source of truth
with Windows, but the boundary would carry boolean arrays and string arrays
in both directions for ~20 lines of logic.

### The pool UI

**C1 — inline checklist in a `ScrollView` with Select all / Clear all
(chosen).** One-to-one with the Windows dialog, so the rules transfer
literally; 22 rows scroll, and the screen keeps the activity's
programmatic-view style.

**C2 — a multi-choice `AlertDialog` behind a "Random pool" button.**
Compact, but dialog state, Select all/Clear all inside it and a summary line
add logic no other shell has.

## Design

### Storage (Kotlin)

`Preferences.kt` keeps one `SharedPreferences` file and the JSON key names:

| Key | Type | Absent means |
| --- | --- | --- |
| `attractor` | `String` | random each time |
| `attractors` | `StringSet` | the whole catalog |
| `color_mode` | `String` | the mode sampled with the selection |
| `show_overlay` | `Boolean` | `true` |

Load returns a `SaverSettings(pin: String?, pool: List<String>,
colorMode: String?, showOverlay: Boolean)`; save writes only non-default
values and removes the keys that hold defaults, mirroring the file's `{}`.
Blank pin and blank mode are stored as absent keys, so the vocabulary matches
the desktop shells.

The type tolerance lives in the pure model, not in the adapter: `Preferences`
hands `prefs.all` to `SettingsModel.fromStorage(Map<String, Any?>)`, which
accepts only the expected Kotlin type per key and falls back to that field's
default otherwise, logging once — a hand-edited or older-typed value must
neither crash the picker nor crash the rendering thread. `toStorage(settings)`
returns only the non-default entries; `Preferences` removes the four known
keys and writes that map. Both functions are JVM-testable without Robolectric.

### Picker rules (Kotlin)

`SettingsModel.kt` (new, no Android imports) holds:

- `checked(pool, ids)` — a blank/empty pool, or one whose ids all fall
  outside the catalog, checks every row; otherwise each row is checked iff
  its id is in the trimmed pool. Duplicates and blanks are ignored.
- `pool(checks, ids)` — nothing or everything checked returns `null` (no
  pool, the whole catalog); otherwise the checked ids in catalog order.
- `colorModeValues()` and `colorModeIndex(mode)` — `null` first ("Attractor
  default"), then `trail`, `age`, `depth`, `spatial`; an unknown stored value
  falls back to index 0 without losing the other fields.
- `canSave(ids)` — false when the catalog list is empty, so the Activity
  cannot persist a model it has no rows to display.

JUnit 4 tests cover stale/empty/subset/all/none pools, duplicate and blank
ids, catalog order, the mode index, the unknown mode, wrong-typed and absent
storage entries, the non-default-only storage map, and `canSave`.

### Picker screen

`SettingsActivity` becomes a `ScrollView` with one vertical `LinearLayout`:

1. intro text (updated to mention the pool, the mode and the overlay);
2. "Attractor" label + spinner (Random each time + catalog names);
3. "Random pool" label + one checkbox per catalog entry + Select all /
   Clear all;
4. "Colour mode" label + spinner (the five entries);
5. "Show the formula overlay" switch;
6. Save and Set as wallpaper.

The screen reads the stored model on create (checks through `checked`, mode
through `colorModeIndex`) and writes it on Save through `Preferences`; Set as
wallpaper saves first, as today. `strings.xml` gains the labels and the five
mode labels copied from `dialog_model`; the attractor count is not printed.

When `NativeBridge.catalog()` yields no rows, the screen shows an error
instead of the pin and pool controls, Save is disabled, and Set as wallpaper
skips the save and only opens the picker — so an unusable catalog cannot
silently reset the stored model. The rendering thread is unaffected: it reads
the stored model directly and `selection::choose` already falls back to the
whole catalog when a pin or pool is stale.

### JNI contract

```kotlin
external fun create(
    surface: Surface,
    width: Int,
    height: Int,
    seed: Long,
    attractor: String,      // blank = random
    pool: Array<String>,    // empty = the whole catalog
    colorMode: String,      // blank = the attractor's own
    showOverlay: Boolean,
    overlayScale: Float,
): Long
```

Rust accepts `JObjectArray`, `JString`, `jboolean`. A null array is the empty
pool; an element that is not a Java string fails the create with a message
`lastError` reports. The other five entry points keep their signatures.

### Rust

- `android_support::settings_from_id` is replaced by
  `settings_from_fields(pin: &str, pool: &[String], color_mode: &str,
  show_overlay: bool) -> Settings`:
  - the pin is trimmed and a blank becomes `None`;
  - pool ids pass through as written — `resolve_pool` trims, dedups and keeps
    catalog order exactly as it does for the file;
  - a blank mode is `None`; a known name becomes `Some(mode)`; an unknown
    name is `None` with one logged warning. This is a deliberate deviation
    from the file rule (where a bad mode makes the whole file unreadable):
    preferences are written field by field by this app, so a stale mode must
    not discard the user's pin and pool. The macOS sheet's stricter rule
    exists because it has to display values it would run.
- `create_player` builds `PlayerOptions` with `show_overlay` and `color_mode`
  from the model and passes `settings.resolve_pool(&catalog)` as the
  player's restart catalog, matching `attractor-shell::Display`.
- `tests/android_bridge.rs` keeps its six-entry-point check and gains
  `the_create_contract_carries_the_settings_model`: the Kotlin `create`
  declares `pool: Array<String>`, `colorMode: String` and
  `showOverlay: Boolean`, and the Rust `create` signature carries the matching
  three parameters.
- `android_support` unit tests cover the field mapping: blank pin, trimmed
  pin, empty/unknown pool passthrough, blank/known/unknown mode, overlay flag,
  and that `selection::choose` still honours a pin outside the pool.

### Tests and CI

- Rust: `cargo fmt --check`, workspace clippy, `cargo test --workspace`
  (new `android_support` and `android_bridge` tests run on the host).
- Kotlin: `src/test/kotlin/.../SettingsModelTest.kt` with JUnit 4;
  `./gradlew testDebugUnitTest` joins `assembleDebug lint` in the `android` CI
  job (the APK build is unchanged). The source set is registered like `main`.
- Cross-clippy for `aarch64-linux-android` as today; the NDK is still needed
  only for the shared libraries and the APK.
- Manual, with the reviewer, on emulator and phone: pin, pool, mode and
  overlay each take effect on the next start; a pool-restricted random draw
  only shows pooled attractors; a pin outside the pool still wins; a stale id
  in either field falls back without breaking the wallpaper; a wrong-typed
  stored value degrades that field instead of crashing; rotate, lock and
  unlock keep working; `adb logcat -s AttractorWallpaper` stays quiet.

### Documentation

- `rust/STATUS.md`: the iteration entry with the rulings and the manual
  checklist state.
- `docs/roadmap.md`: item 5 marked delivered; its transport open question
  answered (typed arguments).
- `rust/shells/android/README.md`: the settings section, the prefs keys, the
  JNI contract and the checklist.
- `AGENTS.md`: the Android build line gains the unit-test command.
- `README.md` / `README.ru.md`: the Android row mentions the picker controls
  if the current wording lists only the attractor choice.

## Decisions made in conversation

- A1: typed JNI arguments, not a JSON string.
- B1: pure Kotlin rules with JUnit, one test-only dependency.
- C1: inline checklist with Select all / Clear all.
- The prefs keys are the JSON keys, and absent means default.
- An unknown stored mode falls back to the sampled mode only.
- The restart-catalog fix ships in this iteration.

Calls made by the author after the builder check, for review while reading:

- An unavailable catalog disables Save rather than writing defaults (the
  macOS sheet precedent).
- Wrong-typed storage values fall back per field, in a pure function, so the
  picker and the render thread cannot crash on a hand-edited prefs file.

## Open questions and risks

- `junit:junit:4.13.2` must resolve from Maven Central in CI; locally the
  Gradle cache may not have it, so the local gate may be `assembleDebug lint`
  alone while CI runs the unit tests. If the dependency cannot be added, B2
  is the fallback and the rules stay covered only by the manual pass.
- `org.json` is not used anywhere in the new code, so the Kotlin rules remain
  JVM-testable; the Activity must not grow dependencies on framework classes
  that would force Robolectric.
- The overlay switch uses `android.widget.Switch`, which is available from
  API 14; no Material dependency is added.
