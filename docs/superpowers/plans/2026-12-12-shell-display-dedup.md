# Shell `Display` and seed dedup — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the duplicated `time_seed`/`seed_for` helpers and the per-surface `Display` into `attractor-shell`, deleting the copies from the CLI, the FFI and the Linux and Windows shells.

**Architecture:** `attractor-shell` already depends on `attractor-gpu` and `attractor-player` and owns everything the OSes share. Two new modules — `seed` (launch seeds) and `display` (player + swap chain) — become the single home; shells keep only their platform glue (`hwnd`, DPI, window handles) around the shared types.

**Tech Stack:** Rust 2024, Cargo workspace, `wgpu` through `attractor-gpu`, `attractor-player`; no new external dependencies.

**Spec:** `docs/superpowers/specs/2026-12-12-shell-display-dedup-design.md`

## Global Constraints

- No user-visible behaviour change: the same attractor-selection rules and per-launch/per-display seed semantics as today.
- The fallback in the single `time_seed` is `0x9E37_79B9_7F4A_7C15 ^ u64::from(std::process::id())`; the `0x5EED` branches are removed (only reachable on a pre-1970 clock).
- `attractor-core` stays free of GPU/platform code; `attractor-view` stays GPU-free. Only `attractor-shell` gains the shared surface type.
- Every public symbol gets a unit test where the environment allows it; `Display` has no headless test because `SurfaceTarget` needs a real window (unchanged from today).
- One atomic commit for the whole iteration (AGENTS.md), English message, no attribution trailers.
- Workspace gate from `rust/`: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Review Focus

- Two displays of one session must never share a seed: `every_display_gets_a_different_seed` moves with `seed_for` and must stay green.
- The Windows preview window keeps the DPI scale captured at creation; `WindowDisplay::resize` must pass the stored scale, or the ribbon size drifts from the overlay on a preview resize.
- A zero-size display must still produce the same "a display has no pixels" error from `Display::new`, not a surface panic.
- Drop order matters: the player must drop before its swap chain and every display before the `GpuContext`; keep `player` before `target` in `Display` and `displays` before `context` in the Windows `Session`.
- Error text stays stable: `DisplayError` carries the same messages the shells map into `ShellError`/`WindowsError` today.

---

### Task 1: `attractor-shell::seed`

**Files:**
- Create: `rust/crates/attractor-shell/src/seed.rs`
- Modify: `rust/crates/attractor-shell/src/lib.rs`
- Test: inline `#[cfg(test)] mod tests` in `seed.rs`

**Interfaces:**
- Produces: `attractor_shell::seed::{time_seed, seed_for}` and re-exports `attractor_shell::{time_seed, seed_for}`.
  - `pub fn time_seed() -> u64`
  - `pub fn seed_for(seed: u64, index: usize) -> u64`

- [ ] **Step 1: Write the module with the tests and stub bodies**

Create `seed.rs` with the module doc ("Launch seeds shared by every shell."), the two tests copied verbatim from `attractor-linux-saver/src/session.rs`, and bodies that are `todo!()` so the tests run and fail. Declare `pub mod seed;` and the re-exports in `lib.rs`, and add the module to the crate doc sentence.

```rust
#[test]
fn every_display_gets_a_different_seed() {
    let seed = 42;
    let seeds: Vec<u64> = (0..4).map(|index| seed_for(seed, index)).collect();
    assert_eq!(seeds[0], seed);
    for (index, first) in seeds.iter().enumerate() {
        for second in seeds.iter().skip(index + 1) {
            assert_ne!(first, second);
        }
    }
}

#[test]
fn a_display_seed_is_stable() {
    assert_eq!(seed_for(42, 2), seed_for(42, 2));
    assert_eq!(seed_for(42, 1), 42 ^ 0x9E37_79B9_7F4A_7C15);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p attractor-shell seed`
Expected: FAIL — the tests panic in `todo!()`.

- [ ] **Step 3: Implement both functions**

`time_seed`: `SystemTime::now().duration_since(UNIX_EPOCH)`, nanoseconds as `u64`, `unwrap_or` the constant, XOR the process id.
`seed_for`: `seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p attractor-shell seed`
Expected: PASS — 2 tests.

---

### Task 2: Switch every shell to the shared seed helpers

**Files:**
- Modify: `rust/crates/attractor-cli/Cargo.toml`
- Modify: `rust/crates/attractor-cli/src/run.rs` (delete `time_seed` at ~474 and the `std::time` import at ~8)
- Modify: `rust/crates/attractor-ffi/src/lib.rs` (delete `time_seed` at ~506 and the `std::time` import at ~23)
- Modify: `rust/crates/attractor-ffi/src/android_support.rs` (`resolve_seed` delegates to `time_seed`)
- Modify: `rust/crates/attractor-linux-saver/src/session.rs` (delete `time_seed`/`seed_for` and their tests)
- Modify: `rust/crates/attractor-linux-saver/src/runner.rs:25` and `src/x11.rs:24`
- Modify: `rust/crates/attractor-windows-saver/src/windows/session.rs` (delete the local `time_seed` and replace the inline formula in `run_session` with `seed_for`)

**Interfaces:**
- Consumes: `attractor_shell::seed::{time_seed, seed_for}` from Task 1.
- Produces: no new API; the four local copies are gone.

- [ ] **Step 1: Wire the CLI**

Add `attractor-shell = { path = "../attractor-shell" }` to `[dependencies]`; import `attractor_shell::seed::time_seed`; delete the local function and the now-unused `std::time::{SystemTime, UNIX_EPOCH}` import.

- [ ] **Step 2: Wire the FFI**

Import `attractor_shell::seed::time_seed` in `lib.rs`; delete the local function and the unused `std::time` import. In `android_support.rs`, make `resolve_seed` call `time_seed()` for the zero case and drop the `std::time` import.

- [ ] **Step 3: Wire the Linux shell**

Delete `time_seed`, `seed_for` and their `#[cfg(test)] mod tests` from `session.rs` (the tests now live in Task 1) and the `std::time` import. Change `runner.rs` to `use crate::session::Display;` plus `use attractor_shell::seed::{seed_for, time_seed};`; change `x11.rs` to `use crate::session::Display;` plus `use attractor_shell::seed::time_seed;`.

- [ ] **Step 4: Wire the Windows shell**

Import `attractor_shell::seed::{seed_for, time_seed}` in `windows/session.rs`; delete the local `time_seed` and the `SystemTime, UNIX_EPOCH` part of the `std::time` import. Replace the inline `seed ^ (index as u64).wrapping_mul(...)` with `seed_for(seed, index)`.

- [ ] **Step 5: Verify**

Run: `cargo test -p attractor-cli -p attractor-ffi -p attractor-linux-saver -p attractor-windows-saver`
Expected: PASS (GPU-backed tests may skip with a printed reason).
Run the Linux, Windows and Android cross-clippy commands from AGENTS.md with the local toolchain (`CARGO_HOME=$PWD/.toolchain/cargo RUSTUP_HOME=$PWD/.toolchain/rustup .toolchain/cargo/bin/cargo clippy …`).
Expected: no warnings.

---

### Task 3: `attractor-shell::display`

**Files:**
- Create: `rust/crates/attractor-shell/src/display.rs`
- Modify: `rust/crates/attractor-shell/src/lib.rs`
- Test: inline `#[cfg(test)] mod tests` in `display.rs`

**Interfaces:**
- Produces: `attractor_shell::display::{Display, DisplayError}` and re-exports `attractor_shell::{Display, DisplayError}`.
  - `pub struct DisplayError` with `pub fn new(message: impl Into<String>) -> Self`, `fmt::Display`, `std::error::Error`
  - `pub struct Display`
  - `impl Display { pub fn new(target: SurfaceTarget, width: u32, height: u32, overlay_scale: f32, settings: &Settings, catalog: &[AttractorDescriptor], seed: u64) -> Result<Self, DisplayError>; pub fn draw(&mut self, context: &GpuContext, dt: f64); pub fn resize(&mut self, width: u32, height: u32, overlay_scale: f32) }`

- [ ] **Step 1: Write the `DisplayError` test**

```rust
#[test]
fn a_display_error_carries_its_message() {
    let error = DisplayError::new("a display has no pixels");
    assert_eq!(error.to_string(), "a display has no pixels");
}
```

- [ ] **Step 2: Add the module and run the test to verify it fails**

Create `display.rs` with the test and a `DisplayError` whose `new` is `todo!()`. Declare `pub mod display;` and the re-exports in `lib.rs`.
Run: `cargo test -p attractor-shell display`
Expected: FAIL — panic in `todo!()`.

- [ ] **Step 3: Implement `DisplayError` and move `Display`**

Move the struct and its `new`/`draw`/`resize` bodies verbatim from `attractor-linux-saver/src/session.rs`; keep the fields in the order `player, target, width, height, reporting_failure`; use `crate::selection::choose` and `crate::Settings`; keep the "a display has no pixels" message and the once-per-failure `log::warn!`.

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test -p attractor-shell`
Expected: PASS — seed and `DisplayError` tests green.

---

### Task 4: Migrate the Linux shell to the shared `Display`

**Files:**
- Delete: `rust/crates/attractor-linux-saver/src/session.rs` (now empty apart from `SessionError`)
- Modify: `rust/crates/attractor-linux-saver/src/lib.rs` (remove `pub mod session;`, re-export `Display` from `attractor_shell`)
- Modify: `rust/crates/attractor-linux-saver/src/error.rs` (drop `SessionError`, add `From<DisplayError> for ShellError`)
- Modify: `rust/crates/attractor-linux-saver/src/runner.rs` and `src/x11.rs` (import `Display` from `attractor_shell::display`)

**Interfaces:**
- Consumes: `attractor_shell::display::{Display, DisplayError}` from Task 3.
- Produces: `attractor_linux_saver::Display` remains available as a re-export.

- [ ] **Step 1: Replace the imports**

In `runner.rs` and `x11.rs`: `use attractor_shell::display::Display;` instead of `use crate::session::Display;`.

- [ ] **Step 2: Delete `session.rs` and its exports**

Remove `pub mod session;` and change the `pub use` to:

```rust
pub use attractor_shell::Display;
```

- [ ] **Step 3: Map the error**

In `error.rs`, replace `impl From<SessionError> for ShellError` with `impl From<DisplayError> for ShellError` (`Self::new(error.to_string())`) and import `attractor_shell::display::DisplayError`.

- [ ] **Step 4: Verify**

Run: `cargo test -p attractor-linux-saver`
Expected: PASS.
Run the Linux cross-clippy from AGENTS.md with the local toolchain.
Expected: no warnings.

---

### Task 5: Migrate the Windows shell to a `WindowDisplay` wrapper

**Files:**
- Modify: `rust/crates/attractor-windows-saver/src/windows/session.rs`
- Modify: `rust/crates/attractor-windows-saver/src/windows/mod.rs` (add `From<DisplayError> for WindowsError`)

**Interfaces:**
- Consumes: `attractor_shell::display::{Display, DisplayError}` from Task 3.
- Produces: private `WindowDisplay { hwnd: HWND, overlay_scale: f32, display: attractor_shell::Display }` with `new`, `draw`, `resize`.

- [ ] **Step 1: Rename the struct and delegate**

Replace the Win32 `Display` struct/impl with:

```rust
struct WindowDisplay {
    hwnd: HWND,
    overlay_scale: f32,
    display: Display,
}
```

`new` keeps the DPI read (`GetDpiForWindow`), does the zero-size check with the same message, builds the `SurfaceTarget`, then calls `Display::new(target, width, height, overlay_scale, settings, catalog, seed)?`. `draw` delegates to `self.display.draw(context, dt)`. `resize(width, height)` delegates with `self.overlay_scale`, which keeps the creation-time DPI behaviour. Update `Session::displays`, `Session::render` and `Session::resize` to `WindowDisplay`; `display.hwnd` still works.

- [ ] **Step 2: Map the error**

In `windows/mod.rs`, add `impl From<attractor_shell::display::DisplayError> for WindowsError` using `Self::new(error.to_string())`, so `?` in `WindowDisplay::new` compiles.

- [ ] **Step 3: Verify**

Run: `cargo test -p attractor-windows-saver`
Expected: PASS (Win32 code is not compiled on the host; the shared modules and args tests run).
Run the Windows cross-clippy from AGENTS.md with the local toolchain.
Expected: no warnings.

---

### Task 6: Documentation, status and the atomic commit

**Files:**
- Modify: `AGENTS.md` (the `attractor-shell` row: add display and seeds)
- Modify: `rust/crates/attractor-shell/src/lib.rs` (crate doc: mention display and seeds)
- Modify: `docs/superpowers/specs/2026-12-12-shell-display-dedup-design.md` (status: approved)
- Modify: `rust/STATUS.md`

- [ ] **Step 1: Update the docs**

`AGENTS.md`: `attractor-shell` becomes "settings, selection, input policy, shared display type, launch seeds, offscreen self-test". `lib.rs`: one sentence naming the new modules. Spec: `Status: approved by the human partner`.

- [ ] **Step 2: Record the iteration in `rust/STATUS.md`**

- `Current state`: last completed iteration/change `I21 — shell display and seed dedup` (2026-12-12); next iteration none.
- Iterations list: `- [x] I21 — shell display and seed dedup (done; 2026-12-12)`.
- Notes: a bullet recording that `time_seed`/`seed_for` and `Display` moved to `attractor-shell`, `android_support::resolve_seed` now delegates, `SessionError`/`session.rs` disappeared, the Windows `WindowDisplay` wrapper, the unified fallback ruling, and which checks ran. Mark the I17 deferred bullet as closed in I21.

- [ ] **Step 3: Run the full workspace gate**

```bash
cd rust
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: all green; GPU-backed tests may skip with a printed reason in the agent sandbox.

- [ ] **Step 4: Run all four cross-clippy commands from AGENTS.md**

Linux, Windows, Android and wasm, with `CARGO_HOME=$PWD/.toolchain/cargo RUSTUP_HOME=$PWD/.toolchain/rustup` and `.toolchain/cargo/bin/cargo`.
Expected: no warnings for any target.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "refactor(shell): share the display and seed helpers"
```

One commit for the iteration; no attribution trailers.
