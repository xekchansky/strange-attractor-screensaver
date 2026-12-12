# Web Demo Live Controls Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the browser demo a live laboratory: simulation settings, colour mode and attractor coefficients change on the running orbit, the URL always describes the screen, and the current view can be shared by copying the link.

**Architecture:** A core override type and a live-apply API on the player (`apply_settings`, `apply_parameters`, `restart_orbit`, a study-mode health policy) sit under a wasm layer that parses the URL, serializes the panel state and applies panel changes. The page renders the panel from that state, mirrors every non-default value into the URL with `history.replaceState`, and turns a degenerate orbit into either a fresh-seed reload (health on) or a paused, recoverable notice (study mode).

**Tech Stack:** Rust 2024, `attractor-core`/`attractor-player`/`attractor-wasm`, `serde_json` (already a wasm dependency), plain JavaScript, Playwright.

**Spec:** `docs/superpowers/specs/2026-12-12-web-live-controls-design.md`

## Global Constraints

- Rust edition 2024; no new dependencies (`serde_json` is already in `attractor-wasm`).
- `attractor-core` stays free of `wgpu`, `winit`, `wasm-bindgen` and platform code. The RK4 scheme, default step sizes and the golden fixtures do not change; overrides alter inputs only.
- Exact URL keys: `step`, `speed`, `cam`, `cspeed`, `trail`, `mode`, `p.<name>`, `health`. Exact JSON setting keys: `step`, `speed`, `cam`, `cspeed`, `trail`, and `mode` inside `settings`; the controls JSON uses `color_mode` and `modes` at the top level.
- `STUDY_DIVERGENCE_LIMIT = 1e4`; the screensaver keeps `1e6`.
- Health default in a URL: the explicit `health` key wins; otherwise health is on unless `step` or any `p.*` key is present.
- Comments and identifiers in English. User-facing UI text in English.
- Every public symbol gets a test. `cargo fmt --check`, workspace clippy with `-D warnings`, and `cargo test --workspace` must pass; the four cross-clippy targets from `AGENTS.md` must compile.
- One commit per task, conventional message in English, no attribution lines.

## Review Focus

These are the input classes the spec implies but no single task's happy path covers; each has a test in the owning task.

1. A crafted link with `trail=9223372036854775807`, `step=0`, `NaN`/`inf` values or an unknown `p.*` name must start the demo without an allocation blow-up or a crash (Task 10).
2. A coefficient that makes the orbit diverge must stop on the last good state, keep the page alive, and resume after the value is fixed (Tasks 4, 7, 15).
3. A visual edit must not uncheck the health box, while a coefficient or step edit must; re-checking it must reload a reproducible run (Tasks 9, 14, 15).
4. A copied link must reproduce the same attractor, seed, settings and coefficients after a reload (Tasks 10, 11, 15).
5. The panel must not break the existing canvas screenshot tests or the narrow-window layout (Tasks 14, 15).

---

### Task 1: Runtime trail capacity

**Files:**
- Modify: `rust/crates/attractor-core/src/trace_buffer.rs`
- Modify: `rust/crates/attractor-core/src/attractor_engine.rs`
- Test: `rust/crates/attractor-core/tests/trace_buffer.rs`
- Test: `rust/crates/attractor-core/tests/attractor_engine.rs`

**Interfaces:**
- Produces: `TraceBuffer::resize(&mut self, capacity: usize)` and `AttractorEngine::set_trail_capacity(&mut self, capacity: usize)`.

- [ ] **Step 1: Write the failing tests**

Add to `tests/trace_buffer.rs`:

```rust
#[test]
fn resizing_keeps_the_newest_points_in_order() {
    let mut buffer = TraceBuffer::new(5, point(0.0));
    for value in 1..=5 {
        buffer.append(point(f64::from(value)));
    }
    buffer.resize(3);
    assert_eq!(buffer.capacity(), 3);
    assert_eq!(coordinates(&buffer), [3.0, 4.0, 5.0]);

    buffer.resize(10);
    assert_eq!(buffer.capacity(), 10);
    assert_eq!(
        coordinates(&buffer),
        [3.0, 4.0, 5.0],
        "growing the capacity does not invent history"
    );
}

#[test]
fn a_zero_capacity_is_raised_to_one_without_losing_the_newest_point() {
    let mut buffer = TraceBuffer::new(4, point(0.0));
    buffer.append(point(1.0));
    buffer.resize(0);
    assert_eq!(buffer.capacity(), 1);
    assert_eq!(coordinates(&buffer), [1.0]);
}
```

Add to `tests/attractor_engine.rs`:

```rust
#[test]
fn setting_the_trail_capacity_keeps_the_state_and_trims_the_trace() {
    let mut engine = make_engine(50);
    for _ in 0..10 {
        engine.advance().expect("the step succeeds");
    }
    let state = engine.state();
    engine.set_trail_capacity(4);
    assert_eq!(engine.trail_capacity, 4);
    assert_eq!(engine.trace().capacity(), 4);
    assert_eq!(engine.trace().len(), 4);
    assert_eq!(engine.state(), state);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd rust && cargo test -p attractor-core --test trace_buffer --test attractor_engine`
Expected: compile errors for the missing `resize` and `set_trail_capacity`.

- [ ] **Step 3: Implement the two methods**

`TraceBuffer::resize`: no-op when the capacity is unchanged; otherwise clamp to at least one, keep the newest `min(len, capacity)` points oldest-first, write them into a fresh `vec![points[0]; capacity]`, set `count = keep` and `head = 0`.

`AttractorEngine::set_trail_capacity`: store `capacity.max(1)` and call `self.trace.resize(capacity)`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cd rust && cargo test -p attractor-core --test trace_buffer --test attractor_engine`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-core/src/trace_buffer.rs rust/crates/attractor-core/src/attractor_engine.rs rust/crates/attractor-core/tests/trace_buffer.rs rust/crates/attractor-core/tests/attractor_engine.rs
git commit -m "feat(core): allow the trail capacity to change at runtime"
```

---

### Task 2: Rejected-step primitive

**Files:**
- Modify: `rust/crates/attractor-core/src/attractor_engine.rs`
- Modify: `rust/crates/attractor-core/src/lib.rs`
- Test: `rust/crates/attractor-core/tests/attractor_engine.rs`

**Interfaces:**
- Produces:
  ```rust
  pub enum StepOutcome { Advanced(State), Rejected(State) }
  pub fn AttractorEngine::advance_if(
      &mut self,
      accept: impl FnOnce(State) -> bool,
  ) -> Result<StepOutcome, FormulaError>
  ```
  Exported from `attractor_core` as `StepOutcome`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_rejected_step_leaves_the_state_and_the_trace_untouched() {
    let mut engine = make_engine(10);
    engine.advance().expect("the step succeeds");
    let state = engine.state();
    let trace: Vec<State> = engine.trace().iter().collect();

    let outcome = engine
        .advance_if(|candidate| candidate.x > 1_000.0)
        .expect("the step is evaluable");
    assert!(matches!(outcome, StepOutcome::Rejected(_)));
    assert_eq!(engine.state(), state);
    assert_eq!(engine.trace().iter().collect::<Vec<_>>(), trace);
}

#[test]
fn an_accepted_step_advances_like_advance() {
    let mut accepted = make_engine(10);
    let mut plain = make_engine(10);
    accepted
        .advance_if(|_| true)
        .expect("the step is evaluable");
    plain.advance().expect("the step succeeds");
    assert_eq!(accepted.state(), plain.state());
    assert_eq!(
        accepted.trace().iter().collect::<Vec<_>>(),
        plain.trace().iter().collect::<Vec<_>>()
    );
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd rust && cargo test -p attractor-core --test attractor_engine`
Expected: compile error for the missing `advance_if` and `StepOutcome`.

- [ ] **Step 3: Implement the primitive**

Extract the current solver call into a private `next_state(&self) -> Result<State, FormulaError>`. Reimplement `advance` as `next_state` + commit (`state = next; trace.append(next)`). `advance_if` computes `next_state`, and commits only when `accept(next)` is true; otherwise it returns `Rejected(next)` without touching state or trace. Export `StepOutcome` from `lib.rs`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cd rust && cargo test -p attractor-core --test attractor_engine`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-core/src/attractor_engine.rs rust/crates/attractor-core/src/lib.rs rust/crates/attractor-core/tests/attractor_engine.rs
git commit -m "feat(core): add a non-committing step primitive"
```

---

### Task 3: SimulationSettingsOverride

**Files:**
- Modify: `rust/crates/attractor-core/src/simulation_settings.rs`
- Modify: `rust/crates/attractor-core/src/lib.rs`
- Test: `rust/crates/attractor-core/tests/simulation_settings.rs` (new)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Default)]
  pub struct SimulationSettingsOverride {
      pub step_size: Option<f64>,
      pub simulation_speed: Option<f64>,
      pub camera_rotation_speed: Option<f64>,
      pub trail_color_speed: Option<f64>,
      pub trail_length: Option<i64>,
      pub color_mode: Option<TraceColorMode>,
  }
  impl SimulationSettingsOverride {
      pub const fn empty() -> Self;
      pub const fn is_empty(&self) -> bool;
      pub fn apply(&self, base: SimulationSettings) -> SimulationSettings;
  }
  ```
  Re-exported from `attractor_core`.

- [ ] **Step 1: Write the failing test**

Create `tests/simulation_settings.rs`:

```rust
use attractor_core::{SimulationSettings, SimulationSettingsOverride, TraceColorMode};

fn base() -> SimulationSettings {
    SimulationSettings::new(0.005, 1.5, 0.2, 0.1, 6000, TraceColorMode::Trail)
}

#[test]
fn an_empty_override_keeps_every_base_value() {
    assert!(SimulationSettingsOverride::empty().is_empty());
    assert_eq!(SimulationSettingsOverride::empty().apply(base()), base());
}

#[test]
fn each_field_replaces_only_its_own_value() {
    let override_ = SimulationSettingsOverride {
        step_size: Some(0.004),
        trail_length: Some(2_000),
        color_mode: Some(TraceColorMode::Age),
        ..SimulationSettingsOverride::default()
    };
    let settings = override_.apply(base());
    assert_eq!(settings.step_size, 0.004);
    assert_eq!(settings.trail_length, 2_000);
    assert_eq!(settings.color_mode, TraceColorMode::Age);
    assert_eq!(settings.simulation_speed, base().simulation_speed);
    assert_eq!(
        settings.camera_rotation_speed,
        base().camera_rotation_speed
    );
    assert_eq!(settings.trail_color_speed, base().trail_color_speed);
    assert!(!override_.is_empty());
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cd rust && cargo test -p attractor-core --test simulation_settings`
Expected: compile error for the missing type.

- [ ] **Step 3: Implement the type**

`apply` returns a copy of `base` with each `Some` field substituted. `empty` returns `Self::default()`. `is_empty` is true when every field is `None`. Re-export it from `lib.rs`.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cd rust && cargo test -p attractor-core --test simulation_settings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-core/src/simulation_settings.rs rust/crates/attractor-core/src/lib.rs rust/crates/attractor-core/tests/simulation_settings.rs
git commit -m "feat(core): add a simulation settings override"
```

---

### Task 4: Player health policy and study-mode stepping

**Files:**
- Modify: `rust/crates/attractor-player/src/player.rs`
- Modify: `rust/crates/attractor-player/src/error.rs`
- Modify: `rust/crates/attractor-player/src/lib.rs`
- Test: `rust/crates/attractor-player/tests/player.rs`

**Interfaces:**
- Consumes: `StepOutcome` (Task 2).
- Produces:
  ```rust
  pub enum HealthChecks { Full, DivergenceOnly { limit: f64 } }
  pub fn Player::set_health(&mut self, checks: HealthChecks, heal_automatically: bool);
  pub enum PlayerError {
      // existing variants ...
      Settings(Vec<String>),
      Parameters(String),
  }
  ```
  `HealthChecks` re-exported from `attractor_player`.

- [ ] **Step 1: Write the failing test**

In `tests/player.rs`, add a helper that builds an explosive Lorenz selection:

```rust
fn explosive_selection() -> AttractorSelection {
    let catalog = catalog::bundled().expect("catalog decodes");
    let parameters = HashMap::from([
        ("a".to_string(), 10.0),
        ("b".to_string(), 8.0 / 3.0),
        ("r".to_string(), 1.0e9),
    ]);
    DebugConfig::selection_with("lorenz", &catalog, parameters, None)
        .expect("the selection builds")
}

#[test]
fn study_mode_stops_on_divergence_without_committing_the_bad_state() {
    let mut player = Player::new(
        explosive_selection(),
        validated_catalog(),
        pinned_options(),
        SplitMix64::new(1),
    )
    .expect("the player builds");
    player.set_health(HealthChecks::DivergenceOnly { limit: 1_000.0 }, false);

    let mut verdict = None;
    for _ in 0..200 {
        match player.tick(FRAME_INTERVAL) {
            Ok(_) => {}
            Err(PlayerError::Unhealthy(issue)) => {
                verdict = Some(issue);
                break;
            }
            Err(error) => panic!("unexpected error: {error}"),
        }
    }

    assert!(matches!(
        verdict,
        Some(SimulationHealthIssue::Diverged | SimulationHealthIssue::NonFinite)
    ));
    let state = player.state();
    assert!(
        state.x.abs() <= 1_000.0 && state.y.abs() <= 1_000.0 && state.z.abs() <= 1_000.0,
        "the rejected state must not be committed: {state:?}"
    );
}
```

Imports to add: `HashMap`, `HealthChecks`, `PlayerError`, `SimulationHealthIssue`.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cd rust && cargo test -p attractor-player --test player study_mode_stops_on_divergence`
Expected: compile error for missing `HealthChecks`/`set_health`.

- [ ] **Step 3: Implement the policy**

- Add `health_checks: HealthChecks` to `Player`, initialised to `Full` in `new`.
- `set_health` sanitizes `DivergenceOnly { limit }` (`!finite || limit <= 0.0` → `1e6`), stores the checks, sets `self.options.heal_automatically`, creates a fresh `SimulationHealthMonitor::default()` and clears `pending_restart`.
- In `tick`, branch per checks inside the step loop:
  - `Full`: keep today's `advance` + `monitor.observe` + `handle_unhealthy`.
  - `DivergenceOnly { limit }`: call `advance_if(|state| state_is_finite(state) && within_limit(state, limit))`; on `Advanced` continue, on `Rejected(state)` return `Err(PlayerError::Unhealthy(NonFinite or Diverged))` with `Diverged` when the state is finite. This mode never heals, regardless of `heal_automatically`.
- Add private helpers `state_is_finite` and `within_limit` in `player.rs`.
- Add the `Settings(Vec<String>)` and `Parameters(String)` variants to `PlayerError` with `Display` text (`"invalid simulation settings: …"`, and the string itself), and no `source`.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cd rust && cargo test -p attractor-player --test player study_mode_stops_on_divergence`
Expected: PASS.

- [ ] **Step 5: Run the whole player suite**

Run: `cd rust && cargo test -p attractor-player`
Expected: PASS (existing healing tests still use `Full`).

- [ ] **Step 6: Commit**

```bash
git add rust/crates/attractor-player/src/player.rs rust/crates/attractor-player/src/error.rs rust/crates/attractor-player/src/lib.rs rust/crates/attractor-player/tests/player.rs
git commit -m "feat(player): add a study-mode health policy"
```

---

### Task 5: Live settings apply

**Files:**
- Modify: `rust/crates/attractor-player/src/player.rs`
- Test: `rust/crates/attractor-player/tests/player.rs`

**Interfaces:**
- Consumes: `TraceBuffer::resize`/`set_trail_capacity` (Task 1), `SimulationSettings`.
- Produces: `pub fn Player::apply_settings(&mut self, settings: SimulationSettings) -> Result<(), PlayerError>`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn applying_settings_keeps_the_orbit_and_changes_step_and_capacity() {
    let mut player = player(1, pinned_options());
    for _ in 0..10 {
        player.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    let before = player.state();

    let mut settings = player.selection().settings;
    settings.step_size = 0.004;
    settings.trail_length = 4;
    player.apply_settings(settings).expect("the settings apply");

    assert_eq!(player.state(), before, "the orbit continues");
    assert_eq!(player.selection().settings, settings);
    player.tick(FRAME_INTERVAL).expect("the frame advances");
    assert!(
        player.geometry().point_count() <= 4,
        "the trail capacity follows the settings"
    );
}

#[test]
fn invalid_settings_are_rejected_without_changing_the_player() {
    let mut player = player(1, pinned_options());
    player.tick(FRAME_INTERVAL).expect("the frame advances");
    let before = player.selection().settings;
    let state = player.state();

    let mut settings = before;
    settings.step_size = 0.0;
    let error = player.apply_settings(settings).expect_err("zero step is invalid");

    assert!(matches!(error, PlayerError::Settings(_)));
    assert_eq!(player.selection().settings, before);
    assert_eq!(player.state(), state);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd rust && cargo test -p attractor-player --test player applying_settings`
Expected: compile error for the missing method.

- [ ] **Step 3: Implement `apply_settings`**

Validate with `validation_issues()`; also reject `trail_length > Player::MAXIMUM_TRAIL_LENGTH` (`1_000_000`) as a `Settings` issue. On success: `engine.step_size = settings.step_size`, `engine.set_trail_capacity(usize::try_from(settings.trail_length.max(1)).unwrap_or(usize::MAX))`, recreate the scheduler with `SimulationStepScheduler::new(step_size, simulation_speed)`, store `selection.settings`, call `refresh_view(0.0)`. Leave engine state and trace alone.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cd rust && cargo test -p attractor-player --test player applying_settings`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-player/src/player.rs rust/crates/attractor-player/tests/player.rs
git commit -m "feat(player): apply simulation settings to a running orbit"
```

---

### Task 6: Live coefficient apply

**Files:**
- Modify: `rust/crates/attractor-player/src/player.rs`
- Test: `rust/crates/attractor-player/tests/player.rs`

**Interfaces:**
- Produces: `pub fn Player::apply_parameters(&mut self, parameters: &HashMap<String, f64>) -> Result<(), PlayerError>`.

- [ ] **Step 1: Write the failing tests**

```rust
fn lorenz_parameters(player: &Player) -> HashMap<String, f64> {
    player.selection().parameters.clone()
}

#[test]
fn applying_parameters_changes_the_field_and_keeps_the_state() {
    let mut player = player(1, pinned_options());
    for _ in 0..10 {
        player.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    let state = player.state();
    let mut parameters = lorenz_parameters(&player);
    parameters.insert("r".to_string(), 30.0);
    player
        .apply_parameters(&parameters)
        .expect("the parameters apply");

    assert_eq!(player.state(), state, "the orbit continues");
    assert_eq!(player.selection().parameters, parameters);

    let mut control = player(1, pinned_options());
    for _ in 0..10 {
        control.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    for _ in 0..10 {
        player.tick(FRAME_INTERVAL).expect("the frame advances");
        control.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    assert_ne!(player.state(), control.state(), "the field changed");
}

#[test]
fn invalid_parameters_are_rejected_without_changing_the_player() {
    let mut player = player(1, pinned_options());
    let before = lorenz_parameters(&player);

    let mut missing = before.clone();
    missing.remove("r");
    assert!(matches!(
        player.apply_parameters(&missing),
        Err(PlayerError::Parameters(_))
    ));

    let mut unknown = before.clone();
    unknown.insert("nope".to_string(), 1.0);
    assert!(matches!(
        player.apply_parameters(&unknown),
        Err(PlayerError::Parameters(_))
    ));

    let mut non_finite = before.clone();
    non_finite.insert("r".to_string(), f64::NAN);
    assert!(matches!(
        player.apply_parameters(&non_finite),
        Err(PlayerError::Parameters(_))
    ));

    assert_eq!(player.selection().parameters, before);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd rust && cargo test -p attractor-player --test player applying_parameters`
Expected: compile error for the missing method.

- [ ] **Step 3: Implement `apply_parameters`**

Require every declared `descriptor.parameters` name to be present and finite, and reject any name not declared. Write the map into `selection.parameters` and `engine.model.parameters`, create a fresh `SimulationHealthMonitor::default()`, then `refresh_view(0.0)`. If the engine state is not finite, call `restart_orbit()` instead of refreshing.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cd rust && cargo test -p attractor-player --test player applying_parameters`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-player/src/player.rs rust/crates/attractor-player/tests/player.rs
git commit -m "feat(player): apply attractor coefficients to a running orbit"
```

---

### Task 7: Restart the orbit

**Files:**
- Modify: `rust/crates/attractor-player/src/player.rs`
- Test: `rust/crates/attractor-player/tests/player.rs`

**Interfaces:**
- Produces: `pub fn Player::restart_orbit(&mut self) -> Result<(), PlayerError>`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn restarting_the_orbit_returns_to_the_initial_state_and_keeps_the_selection() {
    let mut player = player(1, pinned_options());
    for _ in 0..20 {
        player.tick(FRAME_INTERVAL).expect("the frame advances");
    }
    let settings = player.selection().settings;
    let parameters = player.selection().parameters.clone();
    assert_ne!(player.state(), player.selection().initial_state);

    player.restart_orbit().expect("the orbit restarts");

    assert_eq!(player.state(), player.selection().initial_state);
    assert!(player.geometry().point_count() <= 1);
    assert_eq!(player.selection().settings, settings);
    assert_eq!(player.selection().parameters, parameters);
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cd rust && cargo test -p attractor-player --test player restarting_the_orbit`
Expected: compile error for the missing method.

- [ ] **Step 3: Implement `restart_orbit`**

Rebuild the engine through the existing `engine_for(&self.selection)` helper, install a fresh `SimulationHealthMonitor::default()`, reset `color_offset` and `pending_restart`, then `refresh_view(0.0)`.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cd rust && cargo test -p attractor-player --test player restarting_the_orbit`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-player/src/player.rs rust/crates/attractor-player/tests/player.rs
git commit -m "feat(player): add an explicit orbit restart"
```

---

### Task 8: URL options

**Files:**
- Modify: `rust/crates/attractor-core/src/trace_color_mode.rs`
- Modify: `rust/crates/attractor-wasm/src/options.rs`

**Interfaces:**
- Produces:
  ```rust
  impl TraceColorMode { pub fn from_name(name: &str) -> Option<Self>; }
  pub struct DemoOptions {
      pub attractor: Option<String>,
      pub seed: Option<u64>,
      pub backend: Backend,
      pub settings: SimulationSettingsOverride,
      pub parameters: Vec<(String, f64)>,
      pub health: Option<bool>,
  }
  impl DemoOptions { pub fn health_enabled(&self) -> bool; }
  ```

- [ ] **Step 1: Write the failing tests**

Add to the `trace_color_mode.rs` module tests (create a `#[cfg(test)] mod tests` if absent):

```rust
#[test]
fn every_name_round_trips_and_unknown_names_are_rejected() {
    for mode in TraceColorMode::ALL {
        assert_eq!(TraceColorMode::from_name(mode.as_str()), Some(mode));
    }
    assert_eq!(TraceColorMode::from_name("rainbow"), None);
    assert_eq!(TraceColorMode::from_name("Trail"), None);
}
```

Replace/extend the `options.rs` tests:

```rust
#[test]
fn simulation_and_coefficient_overrides_are_parsed() {
    let options = DemoOptions::parse(
        "?step=0.006&speed=2&cam=0.2&cspeed=0.1&trail=6000&mode=age&p.r=27.5&p.nope=1",
    );
    assert_eq!(options.settings.step_size, Some(0.006));
    assert_eq!(options.settings.simulation_speed, Some(2.0));
    assert_eq!(options.settings.camera_rotation_speed, Some(0.2));
    assert_eq!(options.settings.trail_color_speed, Some(0.1));
    assert_eq!(options.settings.trail_length, Some(6000));
    assert_eq!(options.settings.color_mode, Some(TraceColorMode::Age));
    assert_eq!(
        options.parameters,
        vec![("r".to_string(), 27.5), ("nope".to_string(), 1.0)]
    );
}

#[test]
fn non_finite_and_unparsable_values_are_ignored() {
    let options = DemoOptions::parse("?step=nan&speed=inf&trail=abc&mode=rainbow&p.r=NaN");
    assert!(options.settings.step_size.is_none());
    assert!(options.settings.simulation_speed.is_none());
    assert!(options.settings.trail_length.is_none());
    assert!(options.settings.color_mode.is_none());
    assert!(options.parameters.is_empty());
}

#[test]
fn health_defaults_to_on_unless_a_dynamics_override_is_present() {
    assert!(DemoOptions::parse("?attractor=lorenz&seed=1").health_enabled());
    assert!(DemoOptions::parse("?cam=0.2&mode=age").health_enabled());
    assert!(!DemoOptions::parse("?p.r=27").health_enabled());
    assert!(!DemoOptions::parse("?step=0.006").health_enabled());
    assert!(DemoOptions::parse("?step=0.006&health=1").health_enabled());
    assert!(!DemoOptions::parse("?health=0").health_enabled());
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd rust && cargo test -p attractor-wasm options`
Expected: compile errors for the new fields and `health_enabled`.

- [ ] **Step 3: Implement the parser**

- `TraceColorMode::from_name` matches the four `as_str` values exactly.
- `DemoOptions` derives `Debug, Clone, PartialEq, Default` (drop `Eq`: it now holds `f64`).
- Parse `step`/`speed`/`cam`/`cspeed` as finite `f64`, `trail` as `i64`, `mode` through `TraceColorMode::from_name`, `p.<name>` as finite `f64`, `health` as `0`/`false` or `1`/`true`. Ignore invalid values individually. `health_enabled` is `self.health.unwrap_or(self.settings.step_size.is_none() && self.parameters.is_empty())`.
- Update existing tests that construct `DemoOptions` with struct literals to use `..DemoOptions::default()`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cd rust && cargo test -p attractor-wasm`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-core/src/trace_color_mode.rs rust/crates/attractor-wasm/src/options.rs
git commit -m "feat(web): parse live-control URL options"
```

---

### Task 9: Seeded run with overrides

**Files:**
- Modify: `rust/crates/attractor-wasm/src/selection.rs`

**Interfaces:**
- Consumes: `DemoOptions` (Task 8), `SimulationSettingsOverride` (Task 3).
- Produces:
  ```rust
  pub struct DemoRun {
      pub seed: u64,
      pub base: AttractorSelection,
      pub selection: AttractorSelection,
  }
  pub fn clamped_settings(
      descriptor: &AttractorDescriptor,
      base: SimulationSettings,
      overrides: &SimulationSettingsOverride,
  ) -> SimulationSettings
  ```

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn overrides_are_clamped_to_the_descriptor_ranges() {
    let catalog = catalog();
    let options = DemoOptions {
        attractor: Some("lorenz".to_string()),
        seed: Some(42),
        settings: SimulationSettingsOverride {
            step_size: Some(100.0),
            trail_length: Some(i64::MAX),
            color_mode: Some(TraceColorMode::Age),
            ..SimulationSettingsOverride::default()
        },
        ..DemoOptions::default()
    };
    let run = build(&catalog, &options, 0).expect("the run builds");
    assert_eq!(run.selection.settings.step_size, 0.01);
    assert_eq!(run.selection.settings.trail_length, 8_000);
    assert_eq!(run.selection.settings.color_mode, TraceColorMode::Age);
}

#[test]
fn the_base_stays_the_sampled_selection() {
    let catalog = catalog();
    let plain = build(
        &catalog,
        &DemoOptions {
            attractor: Some("lorenz".to_string()),
            seed: Some(42),
            ..DemoOptions::default()
        },
        0,
    )
    .expect("the run builds");
    let overridden = build(
        &catalog,
        &DemoOptions {
            attractor: Some("lorenz".to_string()),
            seed: Some(42),
            parameters: vec![("r".to_string(), 30.0)],
            ..DemoOptions::default()
        },
        0,
    )
    .expect("the run builds");

    assert_eq!(overridden.base, plain.selection);
    assert_eq!(overridden.selection.parameters["r"], 30.0);
    assert_ne!(overridden.selection, overridden.base);
}

#[test]
fn unknown_parameter_names_are_dropped() {
    let catalog = catalog();
    let run = build(
        &catalog,
        &DemoOptions {
            attractor: Some("lorenz".to_string()),
            seed: Some(42),
            parameters: vec![("nope".to_string(), 1.0)],
            ..DemoOptions::default()
        },
        0,
    )
    .expect("the run builds");
    assert_eq!(run.selection, run.base);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd rust && cargo test -p attractor-wasm selection`
Expected: compile errors for `base` and `clamped_settings`.

- [ ] **Step 3: Implement**

- `clamped_settings` starts from `base` and replaces each present field with `value.clamp(min, max)` from `descriptor.simulation`; `color_mode` is copied as-is.
- `build` samples the selection as today into `base`; builds the effective settings from `clamped_settings(&base.descriptor, base.settings, &options.settings)`; if the result has validation issues, fall back to `base.settings`; merges declared parameter overrides into `base.parameters` (unknown names ignored); assembles `selection` with `AttractorSelection::new(base.descriptor.clone(), parameters, settings, base.initial_state)`.
- Update the existing tests to the new `DemoRun` shape.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cd rust && cargo test -p attractor-wasm`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-wasm/src/selection.rs
git commit -m "feat(web): apply URL overrides to the sampled run"
```

---

### Task 10: Controls JSON

**Files:**
- Create: `rust/crates/attractor-wasm/src/controls.rs`
- Modify: `rust/crates/attractor-wasm/src/lib.rs`

**Interfaces:**
- Produces: `pub fn controls_json(base: &AttractorSelection, current: &AttractorSelection, health: bool) -> String` with the exact shape from the spec (`attractor`, `health`, `modes`, `color_mode`, `settings` with `value`/`base`/`min`/`max`, `parameters` array).

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn the_controls_describe_the_current_and_sampled_state() {
    let base = attractor_core::DebugConfig::selection(
        "lorenz",
        &attractor_core::catalog::bundled().expect("catalog decodes"),
    )
    .expect("the selection builds");
    let mut current = base.clone();
    current.settings.step_size = 0.004;
    current.parameters.insert("r".to_string(), 30.0);

    let parsed: Value = serde_json::from_str(&controls_json(&base, &current, false))
        .expect("the output is valid JSON");

    assert_eq!(parsed["attractor"]["id"], "lorenz");
    assert_eq!(parsed["health"], false);
    assert_eq!(parsed["modes"], json!(["trail", "age", "depth", "spatial"]));
    assert_eq!(parsed["color_mode"]["value"], current.settings.color_mode.as_str());
    assert_eq!(parsed["color_mode"]["base"], base.settings.color_mode.as_str());
    assert_eq!(parsed["settings"]["step"]["value"], 0.004);
    assert_eq!(parsed["settings"]["step"]["base"], base.settings.step_size);
    assert_eq!(parsed["settings"]["step"]["min"], 0.004);
    assert_eq!(parsed["settings"]["step"]["max"], 0.01);
    assert_eq!(parsed["settings"]["trail"]["min"], 2_000);
    let lorenz_r = parsed["parameters"]
        .as_array()
        .expect("parameters is an array")
        .iter()
        .find(|entry| entry["name"] == "r")
        .expect("lorenz has r");
    assert_eq!(lorenz_r["value"], 30.0);
    assert_eq!(lorenz_r["base"], base.parameters["r"]);
    assert_eq!(lorenz_r["min"], 24.0);
    assert_eq!(lorenz_r["max"], 30.0);
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cd rust && cargo test -p attractor-wasm controls`
Expected: compile error for the missing module.

- [ ] **Step 3: Implement the module**

Build the document with `serde_json::json!`. Settings keys are `step`, `speed`, `cam`, `cspeed`, `trail`; ranges come from `current.descriptor.simulation`; values from `current.settings` and `base.settings`. Parameters iterate `current.descriptor.parameters` (name, min, max) with values from the two maps. `modes` is `TraceColorMode::ALL` mapped through `as_str`. Register the module in `lib.rs` as `pub mod controls;`.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cd rust && cargo test -p attractor-wasm controls`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-wasm/src/controls.rs rust/crates/attractor-wasm/src/lib.rs
git commit -m "feat(web): serialize the live-controls panel state"
```

---

### Task 11: Panel changes parser

**Files:**
- Create: `rust/crates/attractor-wasm/src/changes.rs`
- Modify: `rust/crates/attractor-wasm/src/lib.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Default, PartialEq)]
  pub struct DemoChanges {
      pub settings: SimulationSettingsOverride,
      pub parameters: Vec<(String, f64)>,
      pub health: Option<bool>,
  }
  pub fn parse(json: &str) -> Result<DemoChanges, String>;
  ```

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn settings_parameters_and_health_are_parsed() {
    let changes = parse(
        r#"{"settings":{"step":0.006,"mode":"age"},"parameters":{"r":27.5},"health":false}"#,
    )
    .expect("the payload parses");
    assert_eq!(changes.settings.step_size, Some(0.006));
    assert_eq!(changes.settings.color_mode, Some(TraceColorMode::Age));
    assert_eq!(changes.parameters, vec![("r".to_string(), 27.5)]);
    assert_eq!(changes.health, Some(false));
}

#[test]
fn absent_keys_mean_no_change() {
    assert_eq!(parse("{}").expect("the payload parses"), DemoChanges::default());
}

#[test]
fn malformed_payloads_are_errors() {
    assert!(parse("not json").is_err());
    assert!(parse(r#"{"settings":{"step":"fast"}}"#).is_err());
    assert!(parse(r#"{"settings":{"trail":1.5}}"#).is_err());
    assert!(parse(r#"{"settings":{"mode":"rainbow"}}"#).is_err());
    assert!(parse(r#"{"health":1}"#).is_err());
    assert!(parse(r#"{"parameters":{"r":"high"}}"#).is_err());
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cd rust && cargo test -p attractor-wasm changes`
Expected: compile error for the missing module.

- [ ] **Step 3: Implement the parser**

Parse with `serde_json::Value`. Unknown top-level keys are ignored. `settings` accepts the five numeric keys (`trail` must be an integer `as_i64`) and `mode` (string through `TraceColorMode::from_name`); `parameters` is an object of finite numbers; `health` is a bool. Wrong types or an invalid mode return `Err` with a human-readable message. Register `pub mod changes;` in `lib.rs`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cd rust && cargo test -p attractor-wasm changes`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/attractor-wasm/src/changes.rs rust/crates/attractor-wasm/src/lib.rs
git commit -m "feat(web): parse live panel changes"
```

---

### Task 12: Wire the browser half

**Files:**
- Modify: `rust/crates/attractor-wasm/src/web.rs`

**Interfaces:**
- Consumes: `DemoRun` (Task 9), `controls_json` (Task 10), `changes::parse` (Task 11), `Player::set_health`/`apply_settings`/`apply_parameters`/`restart_orbit` (Tasks 4–7).
- Produces:
  - `Demo::controls(&self) -> String`
  - `Demo::apply(&mut self, changes: String) -> Result<String, JsValue>`
  - `Demo::restart_orbit(&mut self) -> Result<(), JsValue>`
  - `Demo::tick(&mut self, dt: f64) -> Result<String, JsValue>` returning `"advanced"` or `"stopped:<Issue>"`.

- [ ] **Step 1: Implement the wiring**

- Add `const STUDY_DIVERGENCE_LIMIT: f64 = 1.0e4;`.
- `Demo` fields: `base: AttractorSelection`, `health: bool`.
- `start`: `let health = options.health_enabled();` build the player from `run.selection` with `heal_automatically: false`; store `base = run.base`; call `player.set_health(if health { Full } else { DivergenceOnly { limit: STUDY_DIVERGENCE_LIMIT } }, false)`.
- `controls`: `controls::controls_json(&self.base, self.player.selection(), self.health)`.
- `apply`: parse through `changes::parse`; for settings use `selection::clamped_settings(current.descriptor, current.settings, &changes.settings)` and call `apply_settings`; for parameters clone the current map, overwrite declared names from `changes.parameters`, call `apply_parameters`; for health update `self.health` and call `set_health` with the matching policy. Return `self.controls()`.
- `tick`: map `Ok(_)` to `"advanced"`, `Err(PlayerError::Unhealthy(issue))` to `format!("stopped:{issue:?}")`, and every other error through `js_error`.
- `restart_orbit` delegates to the player.

- [ ] **Step 2: Lint the wasm target**

Run: `cd rust && cargo clippy -p attractor-wasm --target wasm32-unknown-unknown --all-targets -- -D warnings`
Expected: no warnings. (The native tests cannot exercise `web.rs`; the native modules it composes are covered by Tasks 8–11.)

- [ ] **Step 3: Build the bundle**

Run: `bash web/build.sh`
Expected: `web/pkg/attractor_wasm.js` and `.wasm` regenerate without errors.

- [ ] **Step 4: Commit**

```bash
git add rust/crates/attractor-wasm/src/web.rs
git commit -m "feat(web): expose live controls and stop status to the page"
```

---

### Task 13: Panel UI and page state

**Files:**
- Modify: `web/index.html`
- Modify: `web/styles.css`
- Modify: `web/app.js`

**Interfaces:**
- Consumes: the wasm API from Task 12.
- Produces DOM ids the browser tests use: `#panel` (`<details>`), `#settings-fields`, `#parameter-fields`, `#health`, `#restart-orbit`, `#restore-defaults`, `#share`, `#notice`, `#notice-restart`.

- [ ] **Step 1: Update the HTML**

Add to `#controls`: a `<button id="panel-toggle" type="button" aria-expanded="false">⚙</button>` and `<button id="share" type="button">Share</button>`. Add after `#controls`:

```html
<details id="panel" aria-label="Simulation controls">
  <summary>Simulation</summary>
  <div id="settings-fields"></div>
  <div id="parameter-fields"></div>
  <label class="toggle">
    <input id="health" type="checkbox" checked />
    Auto-restart degenerate runs
  </label>
  <div class="panel-actions">
    <button id="restart-orbit" type="button">Restart orbit</button>
    <button id="restore-defaults" type="button">Restore attractor defaults</button>
  </div>
</details>
<p id="notice" role="status" hidden>
  <span id="notice-text"></span>
  <button id="notice-restart" type="button">Restart orbit</button>
</p>
```

- [ ] **Step 2: Add the styles**

Style `#panel` as a fixed card below `#controls` (same background/border language, max-height with overflow), `#settings-fields label`/`#parameter-fields label` as label-over-input rows, `.toggle` as a horizontal checkbox row, and `#notice` like `#status` but with a neutral (not error) palette. Add both `#panel` and `#notice` to the `@media (max-width: 720px)` adjustments.

- [ ] **Step 3: Implement the page state in `app.js`**

- Keep `controls` as a parsed object from `demo.controls()`; render it into `#settings-fields` (a select for `color_mode`, range inputs for the five settings plus a numeric readout) and `#parameter-fields` (a range plus a `type=number` field per coefficient). Each setting input carries `data-key="step|speed|cam|cspeed|trail"`; each parameter row carries `data-name="<name>"`. Range `min`/`max` come from the payload; a coefficient outside its range clamps the slider visually and marks the number field with a `data-out-of-range` attribute.
- `async function apply(changes)`: `controls = JSON.parse(demo.apply(JSON.stringify(changes))); renderControls(); scheduleUrlWrite();` and, if the loop was paused, call `demo.restart_orbit()`, clear the notice and resume.
- Dynamics edits: a coefficient change or the step slider add `health: false` to the payload and uncheck `#health`. All other edits do not touch it.
- `#health` change to true: build a query that drops `step` and every `p.*` key, keeps visual keys, sets `health=1`, and `location.search = …` (reload). Change to false: `apply({health:false})`.
- `#restart-orbit`/`#notice-restart`: `demo.restart_orbit()`, hide the notice, resume.
- `#restore-defaults`: send the `base` values of every setting and parameter with `health:true`, then `demo.restart_orbit()` and remove the override keys from the URL.
- `#share`: flush any pending throttled URL write first, then `navigator.clipboard.writeText(location.href)`; on failure show the URL in `#notice-text` as selectable text with the restart button hidden.
- `writeUrl()` (throttled 100 ms): start from the current query, keep `attractor`/`seed`/`backend`, then write `step`/`speed`/`cam`/`cspeed`/`trail`/`mode` only when they differ from `base`, `p.<name>` likewise, and `health=0` only when unchecked; use `history.replaceState`.
- Attractor change keeps the visual/setting keys and drops `p.*`; seed change keeps everything.
- Frame loop: hold `paused`; call `demo.tick(dt)` only when not paused. On a `"stopped:<issue>"` status:
  - if `controls.health` is true, the run is a machine-sampled one and must be replaced: build a query with a fresh `seed`, `health=1`, `backend` and the visual keys (`speed`, `cam`, `cspeed`, `trail`, `mode`) kept, `attractor`, `step` and `p.*` dropped, then set `location.search` (the same reload path as the screensaver's random replacement);
  - otherwise set `paused`, show the notice with the issue text and stop ticking.
  Always call `demo.render()` so the canvas is repainted after a WebGL2 present or a resize. Update `window.__attractorDemo.frames` only on `"advanced"`, and mirror `paused` into `window.__attractorDemo.paused` for the tests.
- Panel toggle: `#panel` is a `<details>`; keep the ⚙ button in sync via its `toggle` event (not required, but it makes the toolbar button useful).

- [ ] **Step 4: Check the JavaScript syntax and build**

Run: `node --check web/app.js && bash web/build.sh`
Expected: no syntax error; the bundle builds.

- [ ] **Step 5: Smoke the page over the static server**

Run: `python3 -m http.server 4173 --bind 127.0.0.1 --directory web` and open `http://127.0.0.1:4173/index.html?backend=webgl2&attractor=lorenz&seed=42` in a browser. Expected: the panel opens, sliders move the orbit, the URL changes, Share copies it. (Chromium cannot start in the agent sandbox; the browser gate is Task 14/CI.)

- [ ] **Step 6: Commit**

```bash
git add web/index.html web/styles.css web/app.js
git commit -m "feat(web): add the live simulation panel and share link"
```

---

### Task 14: Browser tests

**Files:**
- Modify: `web/tests/demo.spec.ts`

**Interfaces:**
- Consumes: DOM ids from Task 13.

- [ ] **Step 1: Add the tests**

Extend `hideChrome` to hide `panel` and `notice`. Extend `DemoState` with `paused: boolean` (mirror it from `app.js`). Add:

```ts
/** Set a range input through the DOM; Playwright's fill() rejects type=range. */
async function setRange(page: Page, selector: string, value: string) {
  await page.locator(selector).evaluate((element, next) => {
    const input = element as HTMLInputElement;
    input.value = next;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }, value);
}

test("the panel changes the colour mode and the URL", async ({ page }) => {
  const errors = collectErrors(page);
  await page.goto("/index.html?backend=webgl2&attractor=lorenz&seed=42");
  await waitForFrames(page, errors);
  await page.locator("#panel summary").click();
  await page.locator("#settings-fields select").selectOption("age");
  await expect(page).toHaveURL(/mode=age/);
  await expect(page).not.toHaveURL(/health=0/);
  await waitForFrames(page, errors, 20);
  expect(errors).toEqual([]);
});

test("a dynamics edit turns health off, a visual edit does not", async ({ page }) => {
  const errors = collectErrors(page);
  await page.goto("/index.html?backend=webgl2&attractor=lorenz&seed=42");
  await waitForFrames(page, errors);
  await page.locator("#panel summary").click();
  await setRange(page, '#settings-fields input[data-key="cam"]', "0.2");
  await expect(page.locator("#health")).toBeChecked();
  await setRange(page, '#settings-fields input[data-key="step"]', "0.006");
  await expect(page.locator("#health")).not.toBeChecked();
  await expect(page).toHaveURL(/health=0/);
  await setRange(page, '#parameter-fields [data-name="r"] input[type=range]', "25");
  await expect(page).toHaveURL(/p\.r=25/);
});

test("restore defaults removes every override key", async ({ page }) => {
  const errors = collectErrors(page);
  await page.goto("/index.html?backend=webgl2&attractor=lorenz&seed=42&step=0.006&p.r=25");
  await waitForFrames(page, errors);
  await page.locator("#panel summary").click();
  await page.locator("#restore-defaults").click();
  await expect(page).not.toHaveURL(/step=/);
  await expect(page).not.toHaveURL(/p\.r=/);
  await expect(page.locator("#health")).toBeChecked();
});

test("share copies the current link", async ({ page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const errors = collectErrors(page);
  await page.goto("/index.html?backend=webgl2&attractor=lorenz&seed=42");
  await waitForFrames(page, errors);
  await page.locator("#panel summary").click();
  await setRange(page, '#settings-fields input[data-key="cspeed"]', "0.2");
  await page.locator("#share").click();
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  expect(copied).toBe(page.url());
});

test("a diverging coefficient freezes the last good orbit and recovers", async ({ page }) => {
  const errors = collectErrors(page);
  await page.goto("/index.html?backend=webgl2&attractor=lorenz&seed=42");
  await waitForFrames(page, errors);
  await page.locator("#panel summary").click();
  const field = page.locator('#parameter-fields [data-name="r"] input[type=number]');
  await field.fill("1000000000");
  await expect(page.locator("#notice")).toBeVisible({ timeout: 15_000 });
  expect(await demoState(page).then((state) => state.paused)).toBe(true);

  await field.fill("28");
  await expect(page.locator("#notice")).toBeHidden();
  await waitForFrames(page, errors, 20);
  expect(errors).toEqual([]);
});
```

- [ ] **Step 2: List the tests to validate the syntax**

Run: `cd web && npx playwright test --list`
Expected: the five new tests are listed. (Running them needs Chromium, which the agent sandbox cannot start; CI's `web` job is the gate.)

- [ ] **Step 3: Commit**

```bash
git add web/tests/demo.spec.ts
git commit -m "test(web): cover live controls, share and the study stop"
```

---

### Task 15: Documentation and full verification

**Files:**
- Modify: `rust/STATUS.md`
- Modify: `docs/roadmap.md`
- Modify: `web/README.md`
- Modify: `README.md`, `README.ru.md`

- [ ] **Step 1: Update STATUS**

Add `- [x] I22 — web live controls and shareable state (done; 2026-12-12)` with the rulings: the URL is authoritative; health on reloads a fresh-seed random run, health off uses `DivergenceOnly { 1e4 }` and a paused notice; dynamics edits (coefficients, step) uncheck health, visual edits do not; settings are clamped to descriptor ranges. Update "Next iteration" if a follow-up is recorded (palettes, native settings).

- [ ] **Step 2: Update the roadmap and READMEs**

Move roadmap items 1 and 2 to "delivered by I22"; keep palettes, native settings and sessionStorage as unscheduled, and note that `attractor-view` palettes are now the remaining colour work. Document the URL keys, the panel and the health modes in `web/README.md`. Add one sentence to both READMEs about the interactive panel and Share link.

- [ ] **Step 3: Run the workspace gate**

Run:

```bash
cd rust
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: all green; GPU-backed tests may skip with a printed reason in the agent sandbox.

- [ ] **Step 4: Run the cross-target clippy**

```bash
cd rust
cargo clippy -p attractor-linux-saver -p attractor-gpu --target x86_64-unknown-linux-gnu --all-targets -- -D warnings
cargo clippy -p attractor-windows-saver -p attractor-gpu --target x86_64-pc-windows-gnu --all-targets -- -D warnings
cargo clippy -p attractor-ffi -p attractor-gpu --target aarch64-linux-android --all-targets -- -D warnings
cargo clippy -p attractor-wasm --target wasm32-unknown-unknown --all-targets -- -D warnings
```

Expected: all four pass.

- [ ] **Step 5: Build the web bundle**

Run: `bash web/build.sh`
Expected: the bundle builds without errors.

- [ ] **Step 6: Commit**

```bash
git add rust/STATUS.md docs/roadmap.md web/README.md README.md README.ru.md docs/superpowers/specs/2026-12-12-web-live-controls-design.md docs/superpowers/plans/2026-12-12-web-live-controls.md
git commit -m "docs: record the web live-controls iteration"
```

---

## Self-Review Notes

- Spec coverage: every spec section maps to a task — overrides (3, 9), live apply (5–7), study stop (2, 4, 7, 13), URL (8, 9), controls JSON (10), panel changes (11, 13), browser half (12), page (13), tests (1–11, 14), docs (15).
- One spec detail was simplified during planning: `DivergenceOnly` does not need a `structural_checks` flag on `SimulationHealthThresholds`; the player bypasses the monitor in that mode and uses `advance_if`, so the spec and this plan both say the monitor is `Full`-only. No behavioural difference.
- Type names are consistent across tasks: `SimulationSettingsOverride`, `StepOutcome`, `HealthChecks`, `DemoRun`, `DemoChanges`, `controls_json`.
