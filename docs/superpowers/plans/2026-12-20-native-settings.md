# Native settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the screen savers a settings model with an attractor pool, a colour mode and an overlay toggle; ship the extended Windows `/c` dialog; make macOS honour the same file.

**Architecture:** The shared `attractor-shell::Settings` grows three fields and a pool resolver; `attractor-player` gains a `color_mode` option that survives heals, and every construction site hands it the pooled catalog as the restart catalog. The Windows dialog gains a check-box list view driven by a platform-neutral model module that is unit-tested on every OS. `attractor-ffi` loads the same file for the macOS host.

**Tech Stack:** Rust 2024, serde/serde_json, windows-sys 0.61 (raw Win32, comctl32 list view), existing wgpu player stack.

**Spec:** `docs/superpowers/specs/2026-12-20-native-settings-design.md`

## Global Constraints

- No new crate, no new dependency. `comctl32` comes through the existing `windows-sys` crate by adding its `Win32_UI_Controls` feature on the Windows target.
- From `rust/`: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` must be green.
- Cross-clippy must stay green for `x86_64-pc-windows-gnu` (`attractor-windows-saver`, `attractor-gpu`), `x86_64-unknown-linux-gnu` (`attractor-linux-saver`, `attractor-gpu`), `aarch64-linux-android` (`attractor-ffi`, `attractor-gpu`) and `wasm32-unknown-unknown` (`attractor-wasm`).
- Comments and identifiers in English. `rust/STATUS.md` gets the I23 entry. Documentation stays English (the Russian README mirrors the English one; only touch it if the English README gains a settings section — it does not in this iteration).
- **One atomic commit at the end of the iteration** (AGENTS.md). Tasks are review checkpoints, not commits. The commit message has no attribution trailer (project convention).
- Settings files stay backwards compatible: `{}` decodes to defaults, unknown keys are ignored, and a missing file means defaults.
- Platform semantics are frozen by the spec: the pin wins over the pool; an absent, empty or fully stale pool means the whole catalog; all-or-none checked in the dialog saves no pool; "Attractor default" means "do not override the sampled mode".

## Review Focus

- A settings file whose pool names only attractors that no longer exist: the saver must show the whole catalog, never a black screen (Task 2 test `a_fully_stale_pool_falls_back_to_the_catalog`).
- A heal after the pool narrowed: the replacement must stay inside the pool (Task 3 test `a_heal_stays_inside_the_restart_catalog`).
- A chosen colour mode after a heal: it must stay chosen, not revert to the sampled one (Task 3 test `the_chosen_colour_mode_survives_a_heal`).
- A corrupt settings file (including an unknown `color_mode` value): every shell must still start with defaults (Task 1 test `an_unknown_colour_mode_is_a_decode_error` plus Task 5 test `a_corrupt_file_loads_the_defaults`).
- Every pool box unchecked, then OK: the saved file must still run every attractor (Task 6 test `all_or_none_checked_saves_no_pool`).

---

### Task 1: Settings schema and the macOS path

**Files:**
- Modify: `rust/crates/attractor-shell/src/settings.rs`
- Modify: `rust/crates/attractor-shell/src/selection.rs` (test literals only)
- Modify: `rust/crates/attractor-ffi/src/android_support.rs` (struct literal)
- Test: inline `mod tests` in `settings.rs`

**Interfaces:**
- Produces: `Settings { attractor: Option<String>, attractors: Vec<String>, color_mode: Option<TraceColorMode>, show_overlay: bool }`, `Settings::apple_config_root(home: Option<&Path>) -> Option<PathBuf>`, `impl Default for Settings` with `show_overlay: true`.

- [ ] **Step 1: Write the failing tests**

Add to `settings.rs`'s test module (import `attractor_core::TraceColorMode`):

```rust
#[test]
fn default_settings_write_an_empty_object_and_show_the_overlay() {
    let settings = Settings::default();
    assert!(settings.show_overlay);
    assert!(settings.attractors.is_empty());
    assert_eq!(settings.color_mode, None);
    assert_eq!(serde_json::to_string(&settings).expect("encodes"), "{}");
}

#[test]
fn the_new_keys_round_trip() {
    let text = r#"{
        "attractors": ["lorenz", "aizawa"],
        "color_mode": "age",
        "show_overlay": false
    }"#;
    let settings: Settings = serde_json::from_str(text).expect("decodes");
    assert_eq!(settings.attractors, ["lorenz", "aizawa"]);
    assert_eq!(settings.color_mode, Some(TraceColorMode::Age));
    assert!(!settings.show_overlay);
    let encoded = serde_json::to_string(&settings).expect("encodes");
    let again: Settings = serde_json::from_str(&encoded).expect("round-trips");
    assert_eq!(again, settings);
}

#[test]
fn an_unknown_colour_mode_is_a_decode_error() {
    assert!(serde_json::from_str::<Settings>(r#"{"color_mode":"rainbow"}"#).is_err());
}

#[test]
fn the_macos_root_is_application_support() {
    let root = Settings::apple_config_root(Some(Path::new("/Users/me")));
    assert_eq!(
        root,
        Some(PathBuf::from("/Users/me/Library/Application Support"))
    );
    assert_eq!(Settings::apple_config_root(None), None);
    let path = Settings::path_in(root.as_deref()).expect("the path is derived");
    assert!(path.ends_with(Path::new(DIRECTORY_NAME).join(FILE_NAME)));
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[test]
fn apple_and_windows_share_the_directory_name() {
    assert_eq!(DIRECTORY_NAME, "StrangeAttractor");
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p attractor-shell settings`
Expected: FAIL — no `attractors`, `color_mode`, `show_overlay`, `apple_config_root`.

- [ ] **Step 3: Implement the schema and the path**

In `settings.rs`:

- `DIRECTORY_NAME` becomes `#[cfg(any(target_os = "windows", target_os = "macos"))] pub const DIRECTORY_NAME: &str = "StrangeAttractor";` with the existing `not(any(...))` branch keeping `"strange-attractor"`.
- Replace `#[derive(Default)]` with a manual `impl Default` setting `show_overlay: true` and everything else empty; keep `serde(default)` at the container level.
- Fields, in this declaration order:

```rust
#[serde(skip_serializing_if = "Option::is_none")]
pub attractor: Option<String>,
#[serde(skip_serializing_if = "Vec::is_empty")]
pub attractors: Vec<String>,
#[serde(skip_serializing_if = "Option::is_none")]
pub color_mode: Option<TraceColorMode>,
#[serde(skip_serializing_if = "is_true")]
pub show_overlay: bool,
```

with `fn is_true(value: &bool) -> bool { *value }` next to the struct and a doc comment on each field naming the default and the meaning.

- `environment_config_root` gains a `macos` branch calling the new pure function; the fallback branch becomes `#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]`:

```rust
/// The macOS configuration root: `~/Library/Application Support`.
pub fn apple_config_root(home: Option<&Path>) -> Option<PathBuf> {
    home.map(|home| home.join("Library").join("Application Support"))
}
```

- Update the struct literals that this breaks: `selection.rs` tests, `android_support::settings_from_id`, and any other `Settings { attractor: ... }` found by `rg "Settings \{" rust/crates` — add `..Settings::default()`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p attractor-shell && cargo test -p attractor-ffi`
Expected: PASS (the existing `a_random_choice_writes_an_empty_object` stays green).

---

### Task 2: The pool and the selection

**Files:**
- Modify: `rust/crates/attractor-shell/src/settings.rs`
- Modify: `rust/crates/attractor-shell/src/selection.rs`
- Test: inline test modules in both files

**Interfaces:**
- Consumes: `Settings` from Task 1.
- Produces: `Settings::resolve_pool(&self, catalog: &[AttractorDescriptor]) -> Vec<AttractorDescriptor>`; `selection::choose` keeps its signature and now draws from the pool.

- [ ] **Step 1: Write the failing tests**

In `settings.rs` (use the existing `descriptor(id)` helper):

```rust
#[test]
fn a_pool_selects_a_catalog_ordered_subset() {
    let catalog = vec![descriptor("lorenz"), descriptor("aizawa"), descriptor("hadley")];
    let settings = Settings {
        attractors: vec![" hadley ".to_owned(), "lorenz".to_owned(), "hadley".to_owned(), String::new()],
        ..Settings::default()
    };
    let ids: Vec<&str> = settings
        .resolve_pool(&catalog)
        .iter()
        .map(|descriptor| descriptor.id.as_str())
        .collect();
    assert_eq!(ids, ["lorenz", "hadley"]);
}

#[test]
fn an_absent_or_empty_pool_is_the_whole_catalog() {
    let catalog = vec![descriptor("lorenz"), descriptor("aizawa")];
    assert_eq!(Settings::default().resolve_pool(&catalog), catalog);
    let empty = Settings { attractors: vec![String::new()], ..Settings::default() };
    assert_eq!(empty.resolve_pool(&catalog), catalog);
}

#[test]
fn a_fully_stale_pool_falls_back_to_the_catalog() {
    let catalog = vec![descriptor("lorenz")];
    let stale = Settings { attractors: vec!["gone".to_owned()], ..Settings::default() };
    assert_eq!(stale.resolve_pool(&catalog), catalog);
}
```

In `selection.rs`:

```rust
#[test]
fn the_random_draw_stays_inside_the_pool() {
    let catalog = validated_catalog().expect("the bundled catalog validates");
    let settings = Settings {
        attractors: vec!["lorenz".to_owned(), "aizawa".to_owned()],
        ..Settings::default()
    };
    for seed in 0..64 {
        let selection =
            choose(&settings, &catalog, &mut SplitMix64::new(seed)).expect("the selection is built");
        assert!(
            ["lorenz", "aizawa"].contains(&selection.descriptor.id.as_str()),
            "seed {seed} drew {}",
            selection.descriptor.id
        );
    }
}

#[test]
fn a_pin_outside_the_pool_still_wins() {
    let catalog = validated_catalog().expect("the bundled catalog validates");
    let settings = Settings {
        attractor: Some("hadley".to_owned()),
        attractors: vec!["lorenz".to_owned()],
        ..Settings::default()
    };
    let selection = choose(&settings, &catalog, &mut SplitMix64::new(3)).expect("the selection is built");
    assert_eq!(selection.descriptor.id, "hadley");
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p attractor-shell`
Expected: FAIL — `resolve_pool` does not exist; the pool tests draw outside the pool.

- [ ] **Step 3: Implement `resolve_pool` and use it in `choose`**

`resolve_pool`: trim each id, drop empty and duplicate ids (first occurrence wins), keep catalog order, clone the surviving descriptors. Empty after trimming → `catalog.to_vec()`. Non-empty but no catalog match → `log::warn!("the settings pool names no catalog attractor; using the whole catalog")` and `catalog.to_vec()`.

`choose`: the `None` pin arm becomes `randomizer::select_from_catalog(&settings.resolve_pool(catalog), rng)`; the pin arm is unchanged. Update the function's doc comment to say the pool limits the random draw and a pin is honoured outside it.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p attractor-shell`
Expected: PASS.

---

### Task 3: The colour mode survives restarts, and restarts stay in the pool

**Files:**
- Modify: `rust/crates/attractor-player/src/player.rs`
- Test: `rust/crates/attractor-player/tests/player.rs`

**Interfaces:**
- Consumes: `TraceColorMode` from `attractor-core`; the catalog passed to `Player::new` (already the restart catalog).
- Produces: `PlayerOptions::color_mode: Option<TraceColorMode>` (default `None`). The player applies it at construction and after every `replace_selection`.

- [ ] **Step 1: Write the failing tests**

In `tests/player.rs` (helpers `lorenz()`, `validated_catalog()`, `pinned_options()` already exist; import `TraceColorMode`):

```rust
#[test]
fn the_chosen_colour_mode_survives_a_heal() {
    let mut selection = lorenz();
    selection.initial_state = State::new(0.0, 0.0, 0.0);
    selection.settings.color_mode = TraceColorMode::Trail;
    let options = PlayerOptions {
        heal_automatically: true,
        color_mode: Some(TraceColorMode::Age),
        ..pinned_options()
    };
    let mut player =
        Player::new(selection, validated_catalog(), options, SplitMix64::new(2)).expect("the player builds");
    assert_eq!(player.selection().settings.color_mode, TraceColorMode::Age);

    let mut event = TickEvent::Advanced;
    for _ in 0..5_000 {
        event = player.tick(0.1).expect("healing keeps the run going");
        if event != TickEvent::Advanced {
            break;
        }
    }
    assert_eq!(event, TickEvent::Restarted, "the collapsed run must be replaced");
    assert_eq!(
        player.selection().settings.color_mode,
        TraceColorMode::Age,
        "the user's colour mode must outlive the heal"
    );
}

#[test]
fn a_heal_stays_inside_the_restart_catalog() {
    let mut selection = lorenz();
    selection.initial_state = State::new(0.0, 0.0, 0.0);
    let only_aizawa: Vec<_> = validated_catalog()
        .into_iter()
        .filter(|descriptor| descriptor.id == "aizawa")
        .collect();
    let options = PlayerOptions {
        heal_automatically: true,
        ..pinned_options()
    };
    let mut player = Player::new(selection, only_aizawa, options, SplitMix64::new(2)).expect("the player builds");

    let mut event = TickEvent::Advanced;
    for _ in 0..5_000 {
        event = player.tick(0.1).expect("healing keeps the run going");
        if event != TickEvent::Advanced {
            break;
        }
    }
    assert_eq!(event, TickEvent::Restarted);
    assert_eq!(player.selection().descriptor.id, "aizawa");
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p attractor-player --test player`
Expected: FAIL — no `color_mode` field; the healed run leaves the single-descriptor catalog and the mode reverts.

- [ ] **Step 3: Implement the option**

In `player.rs`:
- Add `pub color_mode: Option<TraceColorMode>` to `PlayerOptions` with a doc comment ("Overrides the mode sampled with the selection; `None` keeps the sampled mode") and `color_mode: None` in `Default`.
- In `Player::new`, after the selection argument is taken ownership of, apply `if let Some(mode) = options.color_mode { selection.settings.color_mode = mode; }` before the engine is built.
- In `replace_selection`, after `randomizer::select_from_catalog`, apply the same assignment from `self.options.color_mode` before `engine_for(&selection)`.
- Document the precedence: `Player::apply_settings` may change the mode for a running orbit, and a later heal returns to `options.color_mode` when it is set.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p attractor-player`
Expected: PASS, including the existing restart and parity tests.

---

### Task 4: Wire the pool, the mode and the overlay through the shared display

**Files:**
- Modify: `rust/crates/attractor-shell/src/display.rs`

**Interfaces:**
- Consumes: `Settings::resolve_pool` (Task 2), `PlayerOptions::color_mode` (Task 3).
- Produces: `Display::new` unchanged in signature; its player now receives the pooled restart catalog and the settings' overlay/mode.

- [ ] **Step 1: Add the wiring**

In `Display::new`, after `selection::choose`:

```rust
let restart_catalog = settings.resolve_pool(catalog);
let options = PlayerOptions {
    width,
    height,
    overlay_scale,
    show_overlay: settings.show_overlay,
    color_mode: settings.color_mode,
    ..PlayerOptions::default()
};
let player = Player::new(selection, restart_catalog, options, rng)
    .map_err(|error| DisplayError::new(error.to_string()))?;
```

This is the single construction point for the Windows and Linux shells; they need no change.

- [ ] **Step 2: Verify the shells still build and pass their tests**

Run: `cargo test -p attractor-shell -p attractor-windows-saver -p attractor-linux-saver`
Expected: PASS (the display test is a message test; the shells' compilation is the gate here).

Run: `cargo run -p attractor-linux-saver -- --self-test --noop`
Expected: the noop self-test reports pipelines built and 0 ink, exit 0.

---

### Task 5: The macOS host reads the file

**Files:**
- Modify: `rust/crates/attractor-ffi/src/lib.rs`
- Test: inline `mod tests` in `lib.rs`

**Interfaces:**
- Consumes: `Settings` (Task 1), `resolve_pool` (Task 2), `PlayerOptions::color_mode` (Task 3).
- Produces: `fn load_settings(path: Option<&Path>) -> Settings` (crate-private), used by `create_player`. No C ABI change; `include/attractor.h` is untouched.

- [ ] **Step 1: Write the failing tests**

In `lib.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temporary_path() -> PathBuf {
        let unique = format!(
            "attractor-ffi-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after the epoch")
                .as_nanos()
        );
        std::env::temp_dir().join(unique).join("settings.json")
    }

    #[test]
    fn a_missing_path_loads_the_defaults() {
        assert_eq!(load_settings(None), Settings::default());
        assert_eq!(load_settings(Some(&temporary_path())), Settings::default());
    }

    #[test]
    fn a_file_loads_its_pin_pool_mode_and_overlay() {
        let path = temporary_path();
        std::fs::create_dir_all(path.parent().expect("the path has a parent")).expect("creates the directory");
        std::fs::write(&path, r#"{"attractor":"lorenz","attractors":["lorenz"],"color_mode":"depth","show_overlay":false}"#)
            .expect("writes the file");
        let settings = load_settings(Some(&path));
        assert_eq!(settings.attractor.as_deref(), Some("lorenz"));
        assert_eq!(settings.attractors, ["lorenz"]);
        assert_eq!(settings.color_mode, Some(attractor_core::TraceColorMode::Depth));
        assert!(!settings.show_overlay);
        std::fs::remove_dir_all(path.parent().expect("the path has a parent")).expect("removes the directory");
    }

    #[test]
    fn a_corrupt_file_loads_the_defaults() {
        let path = temporary_path();
        std::fs::create_dir_all(path.parent().expect("the path has a parent")).expect("creates the directory");
        std::fs::write(&path, "{not json}").expect("writes the file");
        assert_eq!(load_settings(Some(&path)), Settings::default());
        std::fs::remove_dir_all(path.parent().expect("the path has a parent")).expect("removes the directory");
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p attractor-ffi`
Expected: FAIL — `load_settings` is not defined.

- [ ] **Step 3: Implement the loader and use it in `create_player`**

```rust
/// Read the settings file, falling back to defaults on any problem.
fn load_settings(path: Option<&Path>) -> Settings {
    let Some(path) = path else {
        return Settings::default();
    };
    match Settings::load(path) {
        Ok(settings) => {
            log::info!("settings loaded from {}", path.display());
            settings
        }
        Err(error) => {
            log::warn!("cannot read {}: {error}", path.display());
            Settings::default()
        }
    }
}
```

In `create_player`: replace the direct `randomizer::select_from_catalog` call with

```rust
let settings = load_settings(Settings::environment_path().as_deref());
let mut rng = SplitMix64::new(seed);
let selection = attractor_shell::selection::choose(&settings, &descriptors, &mut rng)?;
let restart_catalog = settings.resolve_pool(&descriptors);
```

and pass `restart_catalog` plus `show_overlay: settings.show_overlay, color_mode: settings.color_mode` in the `PlayerOptions` literal. Add `Selection(SelectionError)` to `CreateError` with a `From` impl (Display: `"cannot select an attractor: {error}"`, `source` delegates) if `?` does not already convert it.

The info line is what the macOS feasibility check reads.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p attractor-ffi`
Expected: PASS, including `tests/header.rs` (the C ABI is unchanged).

---

### Task 6: The platform-neutral dialog model

**Files:**
- Create: `rust/crates/attractor-windows-saver/src/dialog_model.rs`
- Modify: `rust/crates/attractor-windows-saver/src/lib.rs` (add `pub mod dialog_model;`)

**Interfaces:**
- Consumes: `Settings::resolve_pool` (Task 2), `TraceColorMode::ALL`/`as_str` from `attractor-core`.
- Produces:
  - `pub fn checked_from_pool(catalog: &[AttractorDescriptor], pool: &[String]) -> Vec<bool>`
  - `pub fn pool_from_checks(catalog: &[AttractorDescriptor], checked: &[bool]) -> Option<Vec<String>>`
  - `pub fn color_mode_entries() -> [(Option<TraceColorMode>, &'static str); 5]`
  - `pub fn color_mode_index(mode: Option<TraceColorMode>) -> usize`

- [ ] **Step 1: Write the failing tests**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use attractor_core::catalog;

    fn catalog() -> Vec<AttractorDescriptor> {
        ["lorenz", "aizawa", "hadley"]
            .into_iter()
            .map(|id| {
                let mut descriptor = catalog::bundled().expect("the catalog decodes").remove(0);
                descriptor.id = id.to_owned();
                descriptor
            })
            .collect()
    }

    #[test]
    fn checks_follow_the_pool() {
        let checks = checked_from_pool(&catalog(), &["hadley".to_owned()]);
        assert_eq!(checks, [false, false, true]);
    }

    #[test]
    fn stale_pool_ids_check_every_entry() {
        let checks = checked_from_pool(&catalog(), &["gone".to_owned()]);
        assert_eq!(checks, [true, true, true]);
    }

    #[test]
    fn all_or_none_checked_saves_no_pool() {
        let catalog = catalog();
        assert_eq!(pool_from_checks(&catalog, &[true, true, true]), None);
        assert_eq!(pool_from_checks(&catalog, &[false, false, false]), None);
    }

    #[test]
    fn a_subset_saves_in_catalog_order() {
        let pool = pool_from_checks(&catalog(), &[false, true, true]).expect("a subset is a pool");
        assert_eq!(pool, ["aizawa", "hadley"]);
    }

    #[test]
    fn the_colour_mode_entries_start_with_the_default() {
        let entries = color_mode_entries();
        assert_eq!(entries[0], (None, "Attractor default"));
        assert_eq!(entries.len(), TraceColorMode::ALL.len() + 1);
        assert_eq!(color_mode_index(None), 0);
        assert_eq!(color_mode_index(Some(TraceColorMode::Age)), 2);
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p attractor-windows-saver dialog_model`
Expected: FAIL — module and functions do not exist.

- [ ] **Step 3: Implement the module**

`checked_from_pool` builds `Settings { attractors: pool.to_vec(), ..Settings::default() }`, calls `resolve_pool(catalog)` and returns, for each catalog entry in order, whether an entry with the same id is in the resolved list. This reuses the runtime rule, so stale ids check every box exactly as they run the whole catalog.

`pool_from_checks`: if nothing or everything is checked, `None`; otherwise the checked ids in catalog order.

`color_mode_entries` returns the default followed by `TraceColorMode::ALL` with these labels: `"Attractor default"`, `"Trail (rainbow along the trace)"`, `"Age (black to white fade)"`, `"Depth (distance to camera)"`, `"Spatial (x/y/z as red/green/blue)"`.

`color_mode_index` is the position of the mode in `color_mode_entries()` (0 for `None`).

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p attractor-windows-saver dialog_model`
Expected: PASS on every OS.

---

### Task 7: The Windows dialog

**Files:**
- Modify: `rust/crates/attractor-windows-saver/src/windows/dialog.rs`
- Modify: `rust/crates/attractor-windows-saver/Cargo.toml` (add the `Win32_UI_Controls` feature on the Windows target)
- Modify: `rust/crates/attractor-windows-saver/README.md` (manual checklist)

**Interfaces:**
- Consumes: `dialog_model` (Task 6), `Settings` (Task 1).
- Produces: the `/c` window described in the spec; no change to `dialog::run`'s signature.

- [ ] **Step 1: Add the dependency feature**

Add `"Win32_UI_Controls"` to the `windows-sys` feature list. Then verify the constants exist:

Run: `cargo clippy -p attractor-windows-saver --target x86_64-pc-windows-gnu --all-targets`
Expected: PASS before the UI work (an empty build proves the feature resolves).

- [ ] **Step 2: Extend `DialogState` and the layout**

`DialogState` gains `catalog: Vec<AttractorDescriptor>`, `modes: Vec<Option<TraceColorMode>>`, `list: HWND`, `mode_combo: HWND`, `overlay: HWND`. New command ids: `LIST_ID = 4`, `SELECT_ALL_ID = 5`, `CLEAR_ALL_ID = 6`, `MODE_ID = 7`, `OVERLAY_ID = 8`. Window client size becomes 460×550.

Call `InitCommonControlsEx` once per process through `std::sync::Once` with `INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES }` before the dialog window is created.

`create_children` lays out, in 96-DPI units (scaled by the existing `bounds`/`scaled` helpers):
- "Attractor:" label `(16,18,380,20)`; pin combo `(16,42,388,220)` (existing behaviour).
- "Random pool  (all or none checked = every attractor)" label `(16,84,428,18)`.
- List view `(16,106,428,230)`: class `"SysListView32"`, style `WS_CHILD | WS_VISIBLE | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_NOCOLUMNHEADER | LVS_SHOWSELALWAYS`; extended style `LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT` through `LVM_SETEXTENDEDLISTVIEWSTYLE`.
- One `LVCOLUMNW` column (`mask = LVCF_WIDTH | LVCF_FMT`, `fmt = LVCFMT_LEFT`, `cx` = the scaled list width minus a scrollbar allowance), then one `LVITEMW` (`mask = LVIF_TEXT`, `pszText` from `wide(&descriptor.name)`) per catalog entry.
- "Select all" `(16,344,100,28)` and "Clear all" `(124,344,100,28)` buttons.
- "Colour mode:" label `(16,388,380,20)`; mode combo `(16,412,388,220)` filled from `dialog_model::color_mode_entries()`.
- Overlay check box "Show the formula overlay" `(16,448,428,24)`, style `WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX`.
- OK `(286,506,76,28)`, Cancel `(366,506,76,28)`.

Set the GUI font on every child as today. Preselect: the pin combo from `settings.attractor`; the check boxes from `dialog_model::checked_from_pool(&catalog, &settings.attractors)`; the mode combo from `dialog_model::color_mode_index(settings.color_mode)`; the overlay box from `settings.show_overlay`.

Check-state helpers: read with `SendMessageW(list, LVM_GETITEMSTATE, index, LVIS_STATEIMAGEMASK as LPARAM)`, checked means `(state >> 12) == 2`; write with `LVM_SETITEMSTATE` and an `LVITEMW { mask: LVIF_STATE, state: checked ? 2 << 12 : 1 << 12, stateMask: LVIS_STATEIMAGEMASK, .. }`.

- [ ] **Step 3: Wire the buttons and the save**

`WM_COMMAND` gains: `SELECT_ALL_ID`/`CLEAR_ALL_ID` set every row's check state; `OK` calls `accept`.

`accept` builds the whole settings value:

```rust
let attractor = /* CB_GETCURSEL into state.ids as today */;
let checked: Vec<bool> = (0..state.catalog.len()).map(|index| check_state(state.list, index)).collect();
let attractors = dialog_model::pool_from_checks(&state.catalog, &checked);
let mode_index = SendMessageW(state.mode_combo, CB_GETCURSEL, 0, 0) as usize;
let color_mode = state.modes.get(mode_index).copied().flatten();
let show_overlay = SendMessageW(state.overlay, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
let settings = Settings { attractor, attractors: attractors.unwrap_or_default(), color_mode, show_overlay };
```

(`state.modes` mirrors `color_mode_entries()`; `BM_GETCHECK`/`BST_CHECKED` come from `Win32::UI::WindowsAndMessaging`.) The save path, the error message box and the destroy-on-success behaviour stay as today.

Update the header comment: the window now sets the pin, the pool, the colour mode and the overlay.

- [ ] **Step 4: Verify the Windows build**

Run: `cargo clippy -p attractor-windows-saver -p attractor-gpu --target x86_64-pc-windows-gnu --all-targets -- -D warnings`
Expected: PASS.

Run: `cargo run -p attractor-windows-saver -- --self-test --noop`
Expected: PASS (the saver path is untouched).

- [ ] **Step 5: Update the crate README checklist**

Add to the manual checklist: from Screen Saver Settings → Settings, uncheck two attractors, pick "Age", turn the overlay off, OK; restart the saver and confirm only checked attractors appear, the trail fades black-to-white, and no overlay is drawn. Record the Windows version and result.

---

### Task 8: Documentation, status and the macOS feasibility check

**Files:**
- Modify: `rust/STATUS.md`
- Modify: `docs/roadmap.md`
- Modify: `rust/shells/linux/README.md`

- [ ] **Step 1: Update the documents**

- `rust/STATUS.md`: add the I23 iteration entry (schema fields and defaults, pool rules, pin precedence, heal behaviour, colour-mode persistence, macOS path and the loader, dialog model/UI, the feasibility check result), mark I23 done in the iteration list, and update "Last completed iteration"/"Next iteration". Deferred: palettes, macOS configure sheet, Linux UI.
- `docs/roadmap.md`: item 3 records the delivered slice — schema, Windows dialog, macOS file support — and what remains (the configure sheet, Linux UI, palettes as a dependency of the scheme preference).
- `rust/shells/linux/README.md`: document the three new keys, the `{}` default and the macOS path next to the existing settings description.

- [ ] **Step 2: Run the macOS feasibility check (manual, needs a GUI session)**

```bash
cd Host && xcodegen generate
cd .. && ./scripts/package_release.sh "$TMPDIR/dist"
```

Install the bundle into `~/Library/Screen Savers/`, write
`~/Library/Application Support/StrangeAttractor/settings.json`:

```json
{"attractor": "lorenz", "show_overlay": false, "color_mode": "age"}
```

Start the saver from System Settings → Screen Saver, then check that the log
(named by the `info` line from Task 5) shows `settings loaded from …` and
that Lorenz runs without the overlay in the age (grayscale) mode. If the file
is not read, report it and stop — the fallback (host passes the values through
the ABI) is a separate commit and needs approval.

Note: `open` and the Screen Saver Engine are GUI actions; the sandbox blocks
them, so this step is the human partner's.

---

### Task 9: Full verification and the atomic commit

- [ ] **Step 1: Run the workspace gate**

```bash
cd rust
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: all green. GPU-backed tests run when an adapter is available (a bare `cargo test` leaves the sandbox); otherwise they print a skip.

- [ ] **Step 2: Run the cross-target checks**

```bash
cargo clippy -p attractor-linux-saver -p attractor-gpu --target x86_64-unknown-linux-gnu --all-targets -- -D warnings
cargo clippy -p attractor-windows-saver -p attractor-gpu --target x86_64-pc-windows-gnu --all-targets -- -D warnings
cargo clippy -p attractor-ffi -p attractor-gpu --target aarch64-linux-android --all-targets -- -D warnings
cargo clippy -p attractor-wasm --target wasm32-unknown-unknown --all-targets -- -D warnings
```

Expected: all green.

- [ ] **Step 3: Self-review the diff**

Check: no dead code, no debug prints, no unused files; the settings struct literals all compile; `include/attractor.h` is unchanged; the README/STATUS wording matches the shipped behaviour; the I23 docs describe what actually landed.

- [ ] **Step 4: Commit (one atomic commit)**

```bash
git add -A
git commit -m "feat(settings): add the native pool, colour mode and overlay settings"
```

No attribution trailer (project convention). Do not commit before Step 2 is green.
