# New Attractors Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add ten missing attractors from the Syntopia catalog to `data/attractors.json`, one attractor per atomic commit, without loosening the health contract or breaking the oracle regression fixtures.

**Architecture:** Attractors are pure data, so each addition is a JSON descriptor plus the exact expected-catalog list in `catalog_decoding.rs`; a new CPU-only health sweep integrates every bundled entry across sampled parameters. The three oracle fixtures that depend on the catalog length (`formula_fixtures`, `randomizer_fixtures`, `engine_fixtures`) are first decoupled onto a frozen copy of the current twelve-entry catalog, so they keep checking the deterministic algorithms while the shipped catalog grows.

**Tech Stack:** Rust 2024, `serde_json`, the existing `attractor-core` engine (RK4 + `SimulationHealthMonitor`), no new dependencies.

**Spec:** `docs/reference/strange-attractors-syntopia.md` (formulas, defaults, per-attractor time scale) and `AGENTS.md` (architecture rules, definition of done).

## Global Constraints

- Formulas are strings parsed by `FormulaParser`: only `+ - * / ^`, identifiers, and `sin`/`cos`/`abs`/… from `Expression::SUPPORTED_FUNCTIONS`. No hard-coded attractors in Rust.
- Every parameter must have `min < max`, finite; `initialState` ranges likewise; `trailLength.min >= 2`.
- `ODESolver` (RK4) is unchanged; do not alter stepping or default step sizes.
- A sampled run over any declared range must stay chaotic: no collapse, divergence, non-finite state or confirmed period. The health monitor thresholds are never relaxed to make a range pass.
- Fixtures under `rust/crates/*/tests/fixtures/` stay immutable. `reference_catalog.json` is a frozen snapshot; do not edit it after Task 0.
- Comments and identifiers in English. README EN and RU stay in sync.
- Commits are authored `Khakayu Alexandr <xekchansky@gmail.com>` with **no** attribution trailers, one atomic commit per task, message in English.
- Gate before each commit: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (GPU-backed tests may skip with a printed reason in a sandbox; do not claim they ran).

## Review Focus

- **Sampled parameter inside a declared range collapses to a fixed point or limit cycle** → the screensaver silently restarts. Owned by the ignored monitor diagnostic in `catalog_health.rs` (Task 0), run in every per-attractor workflow step 2; the new id must not appear in its report.
- **Stiff system diverges at the top of its `stepSize` range** → non-finite state / restart. Owned by the permanent finite/bounded sweep in `catalog_health.rs` and the per-attractor step ranges in Tasks 4, 6, 7, 8, 10.
- **Adding entries changes seed → attractor mapping** → oracle randomizer/engine fixtures fail. Owned by Task 0.
- **Formula translation error** (precedence, unary minus, `^`) → wrong dynamics. Owned by the health sweep and `catalog::validate` (parses and binds every bundled formula).
- **Initial-state range misses the basin** → collapse/divergence from random starts. Owned by the health sweep.

---

## Task 0: Freeze oracle fixtures onto a reference catalog and add a health sweep

**Files:**
- Create: `rust/crates/attractor-core/tests/fixtures/reference_catalog.json`
- Modify: `rust/crates/attractor-core/tests/formula_fixtures.rs`
- Modify: `rust/crates/attractor-core/tests/randomizer_fixtures.rs`
- Modify: `rust/crates/attractor-core/tests/engine_fixtures.rs`
- Modify: `rust/crates/attractor-core/tests/catalog_decoding.rs`
- Create: `rust/crates/attractor-core/tests/catalog_health.rs`
- Modify: `rust/crates/attractor-core/tests/fixtures/README.md`

**Interfaces:**
- Consumes: `catalog::decode(json: &str) -> Result<Vec<AttractorDescriptor>, CatalogError>`, `randomizer::select_attractor(&AttractorDescriptor, &mut SplitMix64)`, `AttractorSelection::{build_model(), parameters, settings, initial_state}`, `AttractorEngine::new(model, initial_state, IntegrationMethod::RungeKutta4, step_size: f64, trail_capacity: usize)`, `AttractorEngine::advance() -> Result<State, FormulaError>`, `SimulationHealthMonitor::default()`, `SimulationHealthMonitor::observe(State) -> Option<SimulationHealthIssue>`.
- Produces: `reference_catalog.json`, the `catalog_health` regression test that Tasks 1–10 rely on.

- [ ] **Step 1: Snapshot the current catalog**

Run:

```bash
cp data/attractors.json rust/crates/attractor-core/tests/fixtures/reference_catalog.json
```

- [ ] **Step 2: Point the formula oracle test at the snapshot**

In `formula_fixtures.rs`, add near the other constants:

```rust
const REFERENCE_CATALOG: &str = include_str!("fixtures/reference_catalog.json");

fn reference_catalog() -> Vec<attractor_core::AttractorDescriptor> {
    catalog::decode(REFERENCE_CATALOG).expect("the reference catalog decodes")
}
```

Replace each of the three `catalog::bundled().expect("the embedded catalog decodes")` calls (around lines 52, 88, 121) with `reference_catalog()`.

- [ ] **Step 3: Point the randomizer oracle test at the snapshot**

In `randomizer_fixtures.rs`, add the same `REFERENCE_CATALOG` constant and `reference_catalog()` helper. Replace the `catalog::bundled()` inside `seeded_selections_match_the_swift_oracle` (around line 88) with `reference_catalog()`. Leave `every_bundled_attractor_can_be_sampled` (around line 168) on `catalog::bundled()` — it must cover the shipped catalog.

Add a test:

```rust
#[test]
fn the_reference_catalog_has_the_twelve_oracle_attractors() {
    let catalog = reference_catalog();
    assert_eq!(catalog.len(), 12);
    assert_eq!(catalog[0].id, "lorenz");
    assert_eq!(catalog[11].id, "moore_spiegel");
}
```

- [ ] **Step 4: Point the engine oracle test at the snapshot**

In `engine_fixtures.rs`, add the same `REFERENCE_CATALOG` constant and `reference_catalog()` helper, and replace the `catalog::bundled().unwrap()` used to reproduce the seeded selections (around line 114) with `reference_catalog()`.

- [ ] **Step 5: Rename the shipped-catalog list test**

In `catalog_decoding.rs`, rename `bundled_catalog_contains_the_reference_attractors` to `bundled_catalog_contains_the_expected_attractors`; its assertions stay as they are.

- [ ] **Step 6: Add the health sweep**

Create `rust/crates/attractor-core/tests/catalog_health.rs` with a permanent
test and a manual diagnostic sharing two helpers, `selection(descriptor, seed)`
and `engine(&selection)`:

- `every_bundled_attractor_stays_finite_across_sampled_parameters` — permanent.
  For each descriptor and `SEEDS = 4` deterministic seeds, integrate
  `STEPS = 12_000` RK4 steps and assert every coordinate stays finite and
  `|coord| <= 1e6` (the monitor's divergence ceiling). Catches a stiff range
  that needs a smaller step, without false positives from the legacy catalog's
  non-chaotic islands.
- `report_runs_the_monitor_rejects` — `#[ignore]`, manual. The same loop with
  `SimulationHealthMonitor::default()`, printing every rejected run instead of
  asserting. During tuning, legacy ids may appear; the newly added id must not.

The permanent test must pass for the current twelve before the commit.

- [ ] **Step 7: Document the snapshot**

In `tests/fixtures/README.md`, add `reference_catalog.json` to the file table as: "a frozen copy of the twelve-attractor catalog the oracle fixtures were generated against; not produced by the oracle and never edited once frozen." Note that the three oracle tests load it instead of the shipped catalog so catalog growth does not invalidate them.

- [ ] **Step 8: Verify and commit**

Run:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p attractor-core
cargo test --workspace
```

Expected: all green; `catalog_health` passes for the current twelve.

```bash
git add rust/crates/attractor-core/tests
git commit -m "refactor(core): pin oracle fixtures to a frozen reference catalog"
```

---

## Per-attractor workflow (used by Tasks 1–10)

Each attractor goes through this loop. Steps marked **owner** pause for the
human partner.

1. **Implement (RED → GREEN).** In
   `catalog_decoding.rs::bundled_catalog_contains_the_expected_attractors`,
   append `"x_id"` to `ids` and `"X"` to `names` (both at the end, matching
   catalog order). Run:

   ```bash
   cargo test -p attractor-core --test catalog_decoding bundled_catalog_contains_the_expected_attractors
   ```

   Expected FAIL. Then append the descriptor from the task to the end of
   `data/attractors.json` (add a comma to the previous element) and re-run:
   expected PASS.

2. **Automated gate.** Run:

   ```bash
   cargo test -p attractor-core --test catalog_health
   cargo test -p attractor-core --test catalog_health -- --ignored --nocapture
   cargo fmt --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

   The permanent test must pass. In the ignored diagnostic, legacy ids may
   appear but the new id must not: if it does, narrow the parameter range that
   moved furthest from the Syntopia default by half (keep `min < max`) or halve
   `stepSize.max`, then re-check. Never relax the monitor or the bounds. Record
   the final ranges for Task 11.

3. **Live check — owner.** Rebuild the browser bundle and serve the live demo;
   the partner opens it and confirms the attractor renders instead of
   collapsing, blanking or restarting (the CLI capture in step 4 remains the
   fallback if the browser is unavailable):

   ```bash
   bash web/build.sh
   cd web && python3 -m http.server 4173 --bind 127.0.0.1
   ```

   Open `http://127.0.0.1:4173/?attractor=x_id&seed=42` and a second seed.
   Wait for their confirmation before continuing.

4. **Variant capture — owner.** Provide this command; it writes candidates into
   the git-ignored `docs/previews/<id>/`:

   ```bash
   cd /Users/akhakayu/Projects/personal/strange-attractor-screensaver
   ID=x_id
   OUT="docs/previews/$ID"
   rm -rf "$OUT" && mkdir -p "$OUT"
   for seed in 42 43 44 45; do
     for view in "45 25" "135 35"; do
       az=${view% *}; el=${view#* }
       cargo run --manifest-path rust/Cargo.toml -p attractor-cli -- \
         --attractor "$ID" --seed "$seed" \
         --cam-azimuth "$az" --cam-elevation "$el" --cam-speed 0 \
         --capture-scale 1 --no-overlay \
         --screenshot "$OUT/seed${seed}-az${az}-el${el}.png"
     done
   done
   ```

   Then write `docs/previews/<id>/contact-sheet.html`: a plain HTML page with
   one table row per `seed*-az*-el*.png`, a thumbnail plus a caption with the
   seed, azimuth and elevation. Give the partner
   `open docs/previews/<id>/contact-sheet.html` and wait for their pick.

5. **Land the choice.** Copy the chosen variant to
   `docs/images/attractor-<id>-simulation.png`. In `README.md` and
   `README.ru.md`, append the catalog table row (equations in the existing
   typographic style, parameters, the new image), bump the count in the
   Features bullet, and extend the one-line name list. Keep both languages in
   sync.

6. **Commit and push.** One atomic commit, authored
   `Khakayu Alexandr <xekchansky@gmail.com>` with no attribution trailers:

   ```bash
   git add data/attractors.json rust/crates/attractor-core/tests/catalog_decoding.rs \
     README.md README.ru.md docs/images/attractor-<id>-simulation.png
   git commit -m "feat(catalog): add the X attractor"
   git push
   ```

   Run `git push` as its own bare command from the repository root (no pipes or
   `cd` prefix).

---

## Task 1: Rucklidge

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `rucklidge`, name `Rucklidge`, with:

```json
{
  "id": "rucklidge",
  "name": "Rucklidge",
  "dx": "-kappa * x + alpha * y - y * z",
  "dy": "x",
  "dz": "-z + y ^ 2",
  "parameters": [
    { "name": "kappa", "min": 1.9, "max": 2.1 },
    { "name": "alpha", "min": 6.5, "max": 6.9 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": -1.0, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.004, "max": 0.01 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 2000, "max": 8000 }
  }
}
```

## Task 2: Arneodo

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `arneodo`, name `Arneodo`, with:

```json
{
  "id": "arneodo",
  "name": "Arneodo",
  "dx": "y",
  "dy": "z",
  "dz": "-a * x - b * y - z + c * (x ^ 3)",
  "parameters": [
    { "name": "a", "min": -6.3, "max": -5.7 },
    { "name": "b", "min": 4.1, "max": 4.5 },
    { "name": "c", "min": -2.1, "max": -1.9 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": -1.0, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.004, "max": 0.005 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 8000, "max": 20000 }
  }
}
```

## Task 3: Bouali

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `bouali`, name `Bouali`, with:

```json
{
  "id": "bouali",
  "name": "Bouali",
  "dx": "x * (a - y) + alfa * z",
  "dy": "-y * (b - x * x)",
  "dz": "-x * (c - s * z) - beta * z",
  "parameters": [
    { "name": "a", "min": 3.8, "max": 4.2 },
    { "name": "b", "min": 0.95, "max": 1.05 },
    { "name": "alfa", "min": 0.28, "max": 0.32 },
    { "name": "beta", "min": 0.045, "max": 0.055 },
    { "name": "c", "min": 1.42, "max": 1.58 },
    { "name": "s", "min": 0.95, "max": 1.05 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": 0.5, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.001, "max": 0.002 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 20000, "max": 40000 }
  }
}
```

## Task 4: Chen–Lee

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `chen_lee`, name `Chen–Lee`, with:

```json
{
  "id": "chen_lee",
  "name": "Chen–Lee",
  "dx": "a * x - y * z",
  "dy": "b * y + x * z",
  "dz": "c * z + x * y",
  "parameters": [
    { "name": "a", "min": 4.8, "max": 5.2 },
    { "name": "b", "min": -10.4, "max": -9.6 },
    { "name": "c", "min": -0.42, "max": -0.34 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": -1.0, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.001, "max": 0.0015 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 20000, "max": 40000 }
  }
}
```

## Task 5: Hadley

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `hadley`, name `Hadley`, with:

```json
{
  "id": "hadley",
  "name": "Hadley",
  "dx": "-y * y - z * z - a * x + a * f",
  "dy": "x * y - b * x * z - y + g",
  "dz": "b * x * y + x * z - z",
  "parameters": [
    { "name": "a", "min": 0.19, "max": 0.21 },
    { "name": "b", "min": 3.8, "max": 4.2 },
    { "name": "f", "min": 7.6, "max": 8.4 },
    { "name": "g", "min": 0.95, "max": 1.05 }
  ],
  "initialState": {
    "x": { "min": 0.05, "max": 0.15 },
    "y": { "min": 0.05, "max": 0.15 },
    "z": { "min": 0.05, "max": 0.15 }
  },
  "simulation": {
    "stepSize": { "min": 0.0005, "max": 0.0007 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 40000, "max": 80000 }
  }
}
```

## Task 6: Dequan Li

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `dequan_li`, name `Dequan Li`, with:

```json
{
  "id": "dequan_li",
  "name": "Dequan Li",
  "dx": "a * (y - x) + d * x * z",
  "dy": "p * x + g * y - x * z",
  "dz": "b * z + x * y - e * x * x",
  "parameters": [
    { "name": "a", "min": 38.0, "max": 42.0 },
    { "name": "b", "min": 1.75, "max": 1.835 },
    { "name": "d", "min": 0.15, "max": 0.16 },
    { "name": "e", "min": 0.62, "max": 0.65 },
    { "name": "p", "min": 52.0, "max": 58.0 },
    { "name": "g", "min": 19.0, "max": 21.0 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": -1.0, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.0004, "max": 0.0007 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 20000, "max": 40000 }
  }
}
```

## Task 7: Liu Chen

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `liu_chen`, name `Liu Chen`, with:

```json
{
  "id": "liu_chen",
  "name": "Liu Chen",
  "dx": "a * y + b * x + c * y * z",
  "dy": "d * y - z + e * x * z",
  "dz": "f * z + g * x * y",
  "parameters": [
    { "name": "a", "min": 2.3, "max": 2.5 },
    { "name": "b", "min": -3.9, "max": -3.66 },
    { "name": "c", "min": 13.5, "max": 14.5 },
    { "name": "d", "min": -11.3, "max": -10.7 },
    { "name": "e", "min": 3.8, "max": 4.2 },
    { "name": "f", "min": 5.4, "max": 5.8 },
    { "name": "g", "min": -1.05, "max": -0.95 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": -1.0, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.0002, "max": 0.0003 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 80000, "max": 160000 }
  }
}
```

## Task 8: TSUCS2

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `tsucs2`, name `TSUCS2`, with:

```json
{
  "id": "tsucs2",
  "name": "TSUCS2",
  "dx": "a * (y - x) + d * x * z",
  "dy": "b * x - x * z + f * y",
  "dz": "c * z + x * y - e * x * x",
  "parameters": [
    { "name": "a", "min": 38.0, "max": 42.0 },
    { "name": "b", "min": 52.0, "max": 58.0 },
    { "name": "c", "min": 1.835, "max": 1.92 },
    { "name": "d", "min": 0.16, "max": 0.17 },
    { "name": "e", "min": 0.65, "max": 0.68 },
    { "name": "f", "min": 19.0, "max": 21.0 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": -1.0, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.0002, "max": 0.0005 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 80000, "max": 160000 }
  }
}
```

## Task 9: Nose–Hoover

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `nose_hoover`, name `Nose–Hoover`, with:

```json
{
  "id": "nose_hoover",
  "name": "Nose–Hoover",
  "dx": "y",
  "dy": "-x + y * z",
  "dz": "a - y * y",
  "parameters": [
    { "name": "a", "min": 0.72, "max": 0.78 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": -1.0, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.001, "max": 0.003 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 40000, "max": 80000 }
  }
}
```

## Task 10: TSUCS1

**Files:** Modify `data/attractors.json`; Modify `rust/crates/attractor-core/tests/catalog_decoding.rs`

- [ ] **Step 1:** Apply the per-attractor procedure for id `tsucs1`, name `TSUCS1`, with:

```json
{
  "id": "tsucs1",
  "name": "TSUCS1",
  "dx": "a * (y - x) + d * x * z",
  "dy": "f * y - x * z",
  "dz": "c * z + x * y - e * x * x",
  "parameters": [
    { "name": "a", "min": 38.0, "max": 42.0 },
    { "name": "c", "min": 0.79, "max": 0.87 },
    { "name": "d", "min": 0.47, "max": 0.53 },
    { "name": "e", "min": 0.62, "max": 0.68 },
    { "name": "f", "min": 19.0, "max": 21.0 }
  ],
  "initialState": {
    "x": { "min": -1.0, "max": 1.0 },
    "y": { "min": -1.0, "max": 1.0 },
    "z": { "min": -1.0, "max": 1.0 }
  },
  "simulation": {
    "stepSize": { "min": 0.0002, "max": 0.0006 },
    "simulationSpeed": { "min": 1.0, "max": 3.0 },
    "cameraRotationSpeed": { "min": 0.1, "max": 0.4 },
    "trailColorSpeed": { "min": 0.05, "max": 0.3 },
    "trailLength": { "min": 80000, "max": 160000 }
  }
}
```

---

## Task 11: Final roll-up

**Files:**
- Modify: `docs/capture_all.sh`
- Modify: `rust/STATUS.md`

- [ ] **Step 1:** In `docs/capture_all.sh`, append the new ids to the
  `ATTRACTORS` default list. Do not add special `capture_args` cases; the
  default seed path covers them.

- [ ] **Step 2:** In `rust/STATUS.md`, add an iteration bullet recording: the
  ten added ids, the reference-catalog decoupling, the health sweep, any range
  that had to be narrowed, and any attractor that was dropped instead.

- [ ] **Step 3:** Run the full gate, commit and push:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
git add docs/capture_all.sh rust/STATUS.md
git commit -m "docs: record the expanded attractor catalog"
git push
```

---

## Follow-up (separate session): audit the test suite for meaningless tests

**Goal:** find and remove tests that cannot fail for a behavioural reason, and
strengthen the ones that assert too little.

**Method:**
1. List every test: `cargo test --workspace -- --list`.
2. For each test, ask: *what production change would make this fail?* If there
   is no honest answer, it is a candidate for deletion.
3. Flag and review:
   - tests with no assertions, or only `is_ok()` / `is_some()` where the value
     is the contract;
   - tautologies where the expected value is produced by the same code under
     test;
   - duplicates that cover the same branch and inputs with no distinct contract;
   - tests of trivial constructors, getters, `Default`, `Clone` or `PartialEq`
     that no behaviour depends on;
   - `#[ignore]` tests that never run and are not documented manual tools;
   - fixture cases that are loaded but never asserted, or skipped without an
     explicit comment.
4. For every flag choose one: keep and add a comment explaining the contract,
   strengthen the assertion, or delete. Deleting is preferred when no contract
   is protected.
5. Re-run the full gate. Each public symbol must still have at least one test
   that would fail if the symbol's behaviour changed.

**Out of scope:** the deliberate `#[ignore]` chaos diagnostic in
`catalog_health.rs` and the intentionally skipped oracle `age` case in
`view_fixtures.rs`; both are documented and must stay.

**Deliverable:** one commit `test: remove tests that assert nothing` (or
`test: strengthen weak assertions`), with the list of removed/strengthened
tests recorded in `rust/STATUS.md`.
