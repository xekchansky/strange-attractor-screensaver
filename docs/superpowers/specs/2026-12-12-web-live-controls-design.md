# Web demo live controls and shareable state — design

Date: 2026-12-12
Status: proposed (awaiting builder check and human approval)

## Intent

Turn the browser demo from a fixed replay into a small laboratory: every
simulation hyperparameter, the colour mode and every attractor coefficient can
be changed live while the orbit keeps running, and the address bar always
describes what is on screen, so the current view can be shared by copying the
link. This is iteration I22. It delivers the first two items of
`docs/roadmap.md` ("web colour-scheme picker" and "web parameter panel")
together with the shared override foundation the roadmap asked for.

## Current state

- `web/app.js` owns the frame loop, the DOM overlay and the URL. The URL is the
  single source of state: `?attractor=…&seed=…&backend=…`. Any control change
  calls `navigate()`, which rewrites `location.search` and therefore reloads
  the page.
- `attractor-wasm` parses only those three keys (`options::DemoOptions`) and
  builds the run by sampling the catalog ranges with the seed
  (`selection::build`). `SimulationSettings` and the attractor parameters come
  from the sampled selection and cannot be changed afterwards.
- `Player` has no live-apply path. `engine.step_size`, the trail capacity and
  `SimulationStepScheduler` are fixed at construction; camera speed, colour
  speed and `color_mode` are read from `selection.settings` every tick.
  `PlayerOptions::heal_automatically` is fixed at construction.
- The web player runs with healing on: any health verdict replaces the run with
  a random catalog entry. For an experiment this silently destroys the user's
  work.
- The health monitor always runs structural checks (collapse, periodicity).
  Those verdicts mean "closed orbit", which is a valid result when the visitor
  is studying coefficients, not an error.
- `AttractorModel::rate` reads `model.parameters` on every evaluation, so a
  coefficient change only needs the map replaced; formulas do not change.
- No catalog formula divides by a parameter, so a bad coefficient produces
  `NaN`/`Inf` rather than a formula error. NaN does not panic anywhere on the
  render path: the camera's bounding scan uses `f64::min/max` (NaN-tolerant),
  matrices and vertex buffers accept NaN, and wgpu does not validate it. The
  real failure mode today is a black/garbage frame plus a JavaScript exception
  that stops the demo.
- Catalog coefficients have narrow, health-validated ranges (Lorenz
  `a ∈ [9,10]`, `b ∈ [2.5,3]`, `r ∈ [24,30]`), and each descriptor carries the
  `SimulationHyperparameters` ranges the sliders can use.

## Goals

- A `<details>` panel under the toolbar with:
  - colour mode: attractor default, `trail`, `age`, `depth`, `spatial`;
  - sliders for step size, simulation speed, camera rotation speed, trail
    colour speed and trail length;
  - one slider and one numeric field per declared attractor coefficient;
  - "Restart orbit" and "Restore attractor defaults" actions;
  - a health-checkbox that is on by default and switches off only when an edit
    can change the orbit itself (a coefficient or the step size). Visual and
    speed edits, and switching the attractor or the seed, leave it alone.
- Every change applies to the running player without a page reload and without
  restarting the orbit (a coefficient change morphs the current trajectory).
- The URL carries every non-default value, written with
  `history.replaceState`; a Share button copies the current link.
- Closed orbits are allowed in study mode. A non-finite/divergent state stops
  the frame loop, keeps the last good frame on screen and shows a recoverable
  notice instead of throwing.
- The override foundation lives outside the deterministic numerics: it changes
  the inputs to RK4, never the solver contract.

## Non-goals

- Named palettes / colour ramps. Only the four `TraceColorMode` variants; a
  palette system in `attractor-view` stays a roadmap follow-up.
- Editing formulas, the initial state or the catalog ranges themselves.
- Native settings windows (macOS/Windows/Linux) and the sessionStorage
  alternative. The core override type is reusable by them later, but no native
  UI changes here.
- Changing the screensaver's healing behaviour. The shells keep `Full` with
  healing on; captures keep `Full` with healing off.

## Approaches

### A — live apply, URL-first (chosen)

Add a runtime override/apply layer in core and the player; the page applies
changes through wasm and mirrors them into the URL. No reload, the orbit
continues, and the address bar is honest at all times.

### B — URL plus reload

The smallest Rust diff: parse the new keys in `DemoOptions`, apply them in
`selection::build`, and let the existing `navigate()` reload the page. Rejected:
a full reload on every slider movement loses the trace, flashes the canvas and
makes the panel unusable.

### C — recreate the player in wasm on change

No page reload, but every change rebuilds `Player` from the initial state;
the orbit jumps and the trail is lost. Rejected for the same reason: the
requested behaviour is watching the trajectory react live.

## Design

### Core: overrides and live engine state

- `attractor-core/src/simulation_settings.rs`:
  - `SimulationSettingsOverride` with an `Option` per field of
    `SimulationSettings`; `empty()`, `is_empty()`, `apply(&self, base)` and
    per-field validation. An invalid field is dropped individually (the URL is
    tolerant), and the resulting settings must pass
    `SimulationSettings::validation_issues()`.
- `attractor-core/src/trace_buffer.rs`:
  - `TraceBuffer::resize(&mut self, capacity)` keeps the newest
    `min(count, capacity)` points in oldest-first order, clamps capacity to at
    least one and is a no-op when the capacity is unchanged. Growing the
    capacity does not invent history.
- `attractor-core/src/attractor_engine.rs`:
  - `AttractorEngine::set_trail_capacity(capacity)` calls the buffer resize and
    stores the new capacity.
  - `AttractorEngine::advance_if(&mut self, accept)` returns
    `StepOutcome::{Advanced(State), Rejected(State)}`: a rejected candidate is
    not committed, so the engine's state and trace stay at the last accepted
    point. `advance` keeps its current contract and can be expressed through
    the same primitive (accept everything). This is what lets study mode freeze
    on the last good orbit instead of committing the runaway state.
- `SimulationHealthMonitor` itself is unchanged. `DivergenceOnly` mode does
  not consult it at all: the `advance_if` predicate covers the two checks that
  mode cares about, so the expensive structural scan never runs and closed
  orbits are ignored by construction. The monitor remains the `Full`-mode
  policy.

### Player: live apply API

- `HealthChecks` (in `attractor-player`):
  - `Full` — the default monitor (all verdicts).
  - `DivergenceOnly { limit: f64 }` — non-finite and divergence at `limit`
    only.
- `Player::set_health(&mut self, checks: HealthChecks, heal_automatically: bool)`
  rebuilds the monitor with the matching thresholds, updates the healing flag
  and clears any pending restart, so a deferred heal cannot fire after the
  caller switched the policy. `PlayerOptions` itself is unchanged, so every
  existing construction site keeps working; the web calls `set_health`
  immediately after `new`.
- `Player::apply_settings(&mut self, settings: SimulationSettings) -> Result<(), PlayerError>`:
  - validates with `validation_issues()`; an invalid set is rejected and the
    player is left untouched (`PlayerError::Settings(Vec<String>)`, a new
    variant);
  - updates `engine.step_size`, the trail capacity, the scheduler and
    `selection.settings`, then refreshes the view;
  - keeps the engine state and the trace: the orbit continues.
- `Player::apply_parameters(&mut self, parameters: &HashMap<String, f64>) -> Result<(), PlayerError>`:
  - requires exactly the descriptor's declared names and finite values
    (missing/unknown/non-finite values are rejected with a new
    `PlayerError::Parameters(String)`); the wasm layer filters user input
    against the descriptor before calling it;
  - writes the map into both `selection.parameters` and `engine.model.parameters`,
    so the overlay stays in sync;
  - resets the health monitor (history from the previous parameter regime would
    produce false periodicity verdicts in `Full` mode);
  - if the engine state is already non-finite, rebuilds the orbit from the
    initial state; otherwise keeps it, so the trajectory visibly morphs.
- `Player::restart_orbit(&mut self) -> Result<(), PlayerError>`: rebuilds the
  engine from `selection.initial_state` with the current model, method, step
  size and trail capacity, installs a fresh monitor for the current
  `HealthChecks`, clears the colour offset and the pending restart, and keeps
  the camera and the selection (parameters/settings stay).
- `Player::tick` is unchanged in shape: with `DivergenceOnly` and healing off
  it returns `Err(Unhealthy(NonFinite | Diverged))`; the wasm layer turns that
  into a status instead of an exception. In this mode the steps use
  `advance_if` with a "finite and within the study limit" predicate, so a
  rejected step leaves the engine and the trace at the last good orbit. The
  full-check mode keeps the existing advance-then-observe path, because a
  verdict there replaces the whole selection.
- The web player always runs with `heal_automatically = false`, including when
  the health checkbox is on: healing is the page's decision (see below), never
  the player's. `Full` with healing off returns every verdict as an error, so
  the page sees `Collapsed`/`Periodic`/`NonFinite`/`Diverged` uniformly.

### wasm: URL contract, controls JSON and statuses

Native modules (unit-tested on the host):

- `options::DemoOptions` gains:
  - `settings: SimulationSettingsOverride` parsed from
    `step`, `speed`, `cam`, `cspeed`, `trail`, `mode`;
  - `parameters: Vec<(String, f64)>` parsed from `p.<name>`;
  - `health: Option<bool>` from `health` (`0`/`false` = off, `1`/`true` = on).
    When the key is absent, health means "on" unless a dynamics override
    (`step` or any `p.*`) is present; visual keys (`speed`, `cam`, `cspeed`,
    `trail`, `mode`) do not imply study mode. So a hand-written
    `?p.r=27` link starts as an experiment, `?cam=0.2` stays protected, and an
    explicit `health` always wins.
  Every value must be finite; invalid keys, unknown modes, non-numeric values,
  `NaN`/`inf` and `p.` names the attractor does not declare are ignored
  individually. `trail` is an integer; `mode` is one of the four names.
- `selection::build` returns `DemoRun { seed, base, selection }`: `base` is the
  sampled selection, `selection` the same after overrides are applied and
  validated. Settings overrides are **clamped to the descriptor's
  `simulation` ranges** before they reach the player; this is the guard rail
  the roadmap asked for and it also keeps a crafted `trail=9223372036854775807`
  link from attempting a huge allocation. Coefficient values stay unrestricted
  but finite (the study stop is their guard). Unknown parameter names are
  dropped before the model is built.
- A new `controls` module serializes the panel state:
  ```json
  {
    "attractor": { "id": "lorenz", "name": "Lorenz" },
    "health": true,
    "modes": ["trail", "age", "depth", "spatial"],
    "color_mode": { "value": "trail", "base": "trail" },
    "settings": {
      "step":   { "value": 0.005, "base": 0.005, "min": 0.004, "max": 0.01 },
      "speed":  { "value": 1.0,   "base": 1.0,   "min": 1.0,   "max": 3.0 },
      "cam":    { "value": 0.15,  "base": 0.15,  "min": 0.1,   "max": 0.4 },
      "cspeed": { "value": 0.2,   "base": 0.2,   "min": 0.05,  "max": 0.3 },
      "trail":  { "value": 6000,  "base": 6000,  "min": 2000,  "max": 8000 }
    },
    "parameters": [
      { "name": "r", "value": 27.0, "base": 27.0, "min": 24.0, "max": 30.0 }
    ]
  }
  ```
  `base` comes from the sampled `DemoRun::base`; `value` from the running
  player. Ranges come from `descriptor.simulation` and
  `descriptor.parameters`.
- A native `changes` parser turns the panel payload
  `{"settings": {…optional…}, "parameters": {…optional…}, "health": bool}`
  into typed optional changes, so the JSON contract is tested without a
  browser.

Browser half (`web.rs`):

- `Demo` stores the base selection and the current health flag.
- `Demo::controls()` returns the JSON above.
- `Demo::apply(changes) -> Result<String, JsValue>` applies the changes (any
  subset), returns the fresh controls JSON. Settings are clamped to the
  descriptor ranges on this path too. A `health` change calls
  `Player::set_health` with the matching policy, so the very next tick already
  uses it. An invalid value is rejected as a JavaScript error; the page only
  sends values it took from the controls or validated numeric input.
- `Demo::restart_orbit()` wraps the player method.
- `Demo::tick(dt)` returns a status string instead of `()`:
  - `"advanced"` — a normal frame;
  - `"stopped:<issue>"` — `PlayerError::Unhealthy` (the web never heals through
    the player, so this is the only non-advanced outcome). Real errors (GPU,
    model, integration) still throw.
- `Demo::start` applies `DemoOptions` (including `health`) before creating the
  player, then calls `set_health` with `heal_automatically = false` so the
  first frame already uses the right policy.

### Web page

- Toolbar gains a "⚙" toggle and a "Share" button; the panel is a
  `<details>` element directly below the toolbar.
- Panel rendering is driven entirely by `controls()`: sliders use
  `min`/`max`, the numeric readout shows `value`. A coefficient whose value
  lies outside its catalog range (typed by the user) keeps the slider at the
  nearest edge and marks the numeric field.
- Events:
  - slider `input` → one call, `demo.apply({settings:{key:value}})`,
    immediately;
  - coefficient numeric field `change` → the same, with a finite-number check;
  - colour mode `change` → the same with `{settings:{mode:value}}` or, for
    "Attractor default", the base mode;
  - only the edits that can change the orbit — a coefficient or the step size
    — add `health: false` and uncheck the checkbox: taking over the dynamics
    switches to study mode. Speed, trail, colour-mode edits and attractor/seed
    changes leave the checkbox as it is, so a machine-sampled run stays
    protected. "Restart orbit" is an action, not an edit, and also leaves it
    alone;
  - re-checking the health box returns to a machine-sampled orbit: drop the
    dynamics keys (`step`, `p.*`), keep the visual keys, set `health=1` and
    reload with the same seed and attractor (the sampled base is only
    reproducible from a reload). If that run is degenerate, the verdict path
    below moves to a fresh seed;
  - "Restart orbit" → `demo.restart_orbit()`;
  - "Restore defaults" → remove every override key from the URL, send the
    `base` values back with `health: true`, restart the orbit and re-render
    the panel;
  - "Share" → `navigator.clipboard.writeText(location.href)`; on failure the
    notice shows the URL as selectable text.
- URL: `history.replaceState` after every applied change, throttled to one
  write per 100 ms during a slider drag (the last value wins). Keys are only
  written when they differ from the base. Changing the attractor or the seed
  keeps simulation keys and `health`, drops `p.*` keys on an attractor change
  and keeps them on a seed change.
- Health policy mapping (the web never heals inside the player):
  - checked → `Full` checks with healing off. Any verdict means the run is
    degenerate, so the page does what the screensaver does: it navigates to a
    fresh seed with `attractor` removed (`health=1`). Visual overrides are kept
    because they cannot affect the orbit; dynamics keys cannot be present while
    the box is checked, and are dropped defensively. The reload makes the new
    random selection authoritative, so `attractor` + `seed` always reproduce
    the screen, and a repeatedly degenerate draw keeps moving instead of
    looping on the same link.
  - unchecked (the default once a coefficient or the step size is edited) →
    `DivergenceOnly` with `limit = 1e4`, healing off. Closed orbits are
    ordinary results here. A
    sampling pass over the catalog puts the largest in-range orbits (TSUCS2,
    Dequan Li) around 3–4×10² units, so `1e4` leaves an order of magnitude for
    exploratory amplification while still bounding what reaches the camera; the
    screensaver keeps its `1e6` default. The constant is a demo policy, not a
    numerical property.
- Frame loop: on `"stopped:<issue>"` stop calling `tick` but **keep calling
  `render()`** every animation frame. Rendering the unchanged last good state
  is what keeps the picture on a WebGL2 canvas (its drawing buffer is not
  preserved across presents) and across the `ResizeObserver`. The player's
  study-mode stepping never commits the rejected state, so the frozen frame is
  the last good orbit, not the runaway one. The notice explains why the demo
  stopped. The notice's "Restart orbit" and any panel change (apply, then
  `restart_orbit`) resume the tick loop; re-checking health follows the reload
  path above.
- The existing playwright pixel tests hide `#controls` and `#overlay` before a
  canvas screenshot; `#panel` and `#notice` join that list.

### Tests

- `attractor-core`: override apply/validation; `TraceBuffer::resize`
  (shrink/grow/floor/order); engine capacity setter; `advance_if` commits an
  accepted state and leaves state, trace and capacity untouched for a rejected
  one, while `advance` keeps its old behaviour.
- `attractor-player`: live settings apply keeps the orbit and changes the
  scheduler/step/capacity; invalid settings leave the player untouched;
  parameter apply changes the trajectory, resets the monitor and rejects
  missing/unknown/non-finite names; `restart_orbit` returns to the initial
  state with a fresh trace and keeps settings/parameters; `DivergenceOnly`
  stops on a deliberately explosive test selection instead of healing and
  leaves the engine at the last accepted state (the test asserts the frozen
  state is the previous one, not the rejected candidate); switching back to
  `Full` returns the verdict as an error.
- `attractor-wasm` (native): the expanded URL parser (valid, invalid,
  non-finite, unknown, `p.*`, the override-implies-study default and an
  explicit `health=1`); settings clamping to the descriptor ranges;
  `selection::build` applies overrides on top of the sampled base and records
  both; the `changes` parser; the controls JSON shape against a real
  descriptor.
- Playwright: panel opens and keeps the canvas animating; colour mode writes
  `mode=`; the step slider writes `step=` and `health=0`, while a visual
  slider (camera speed) writes its key and leaves `health` absent; a
  coefficient slider writes `p.<name>` and `health=0`; "Restore defaults"
  removes every key; Share copies the current URL (clipboard permission
  granted); a deterministic escape
  (`?attractor=lorenz&seed=42`, set `p.r=1000000000`) shows the notice while
  the page keeps presenting the frozen frame, and restoring `r` resumes. The
  extreme `r` makes Lorenz diverge in one step, so the test does not depend on
  chance.

## Verification

- From `rust/`: `cargo fmt --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.
- Cross-clippy for the Linux, Windows, Android and wasm targets as AGENTS.md
  lists them; `attractor-core` and `attractor-player` changed, so all four are
  affected.
- `bash web/build.sh`, `cd web && npm ci && npm test` in CI (the agent sandbox
  cannot start Chromium; the local server and `WebAssembly.compile` checks
  still work).
- GPU-backed tests keep skipping with a printed reason in the agent sandbox.

## Documentation

- `rust/STATUS.md`: I22 entry with the rulings (study-mode limit, health
  policy, URL keys), verification and any deferred notes.
- `docs/roadmap.md`: items 1 and 2 move to "delivered by I22"; palettes, the
  remaining native settings item and sessionStorage stay unscheduled.
- `web/README.md`: the URL keys, the panel and the health modes.
- The English and Russian READMEs mention the interactive panel and share link
  when the demo's user-facing surface is described.

## What is left to the builder

- CSS layout of the panel and the notice, the throttle interval and the exact
  notice wording.
- How the controls JSON is written in Rust (serde_json is already a wasm crate
  dependency).
- The internal shape of `HealthChecks` (a module-level enum or a method pair),
  as long as the three behaviours above are expressible.
- Slider step granularity and numeric formatting (must round-trip through the
  URL).
- Exact `PlayerError` variant names for invalid settings/parameters.
