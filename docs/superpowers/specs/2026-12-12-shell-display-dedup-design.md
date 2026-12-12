# Shell `Display` and seed dedup — design

Date: 2026-12-12
Status: approved by the human partner

## Intent

Close the I17 deferred item "consolidating the duplicated per-surface `Display`
and `time_seed` helpers into `attractor-shell` (four crates)": one seed module
and one surface-display type shared by the shells, with no user-visible change.
This is iteration I21.

## Current state

- `time_seed()` exists four times: `attractor-cli/src/run.rs`,
  `attractor-ffi/src/lib.rs`, `attractor-linux-saver/src/session.rs` and
  `attractor-windows-saver/src/windows/session.rs`. The two shell copies fall
  back to `0x5EED`, the CLI and FFI copies to
  `0x9E37_79B9_7F4A_7C15 ^ pid`.
- `seed_for(seed, index)` exists only in the Linux shell; the Windows shell
  inlines the same formula in `run_session`.
- `Display` (player + swap chain + zero-size guards + once-per-failure warn) is
  duplicated between the Linux and Windows shells. Linux takes `overlay_scale`
  on `new` and `resize`; Windows stores it and reads DPI at creation.
- `attractor-shell` already depends on `attractor-gpu` and `attractor-player`,
  so both pieces fit its stated scope: everything the OSes have in common.

## Goals

- `attractor-shell::seed` with `time_seed()` and `seed_for()`; all four crates
  use it and their copies disappear.
- `attractor-shell::display` with `Display` and `DisplayError`; both shells use
  it and their copies disappear.
- The moved unit tests (`seed_for` stability and uniqueness) live next to the
  code.
- Crate docs and the `AGENTS.md` layout row mention the new modules.

## Non-goals

- Lazy `TextOverlay` construction, `PlayerError::Integration` restarts, the
  I9–I11 minor findings, `docs/previews` cleanup, release work and the manual
  platform passes. They stay where STATUS records them.

## Approaches

### A — new modules in `attractor-shell` (chosen)

Add `seed.rs` and `display.rs` to the crate that already owns the shared shell
pieces. `Display` moves over in the Linux shape; the Windows shell keeps a thin
`WindowDisplay` wrapper because `hwnd` and the DPI-derived scale are Win32
concerns. Cost: imports and one new dependency edge (`attractor-cli` →
`attractor-shell`, whose own dependencies the CLI already uses).

### B — dedup seeds only

A tiny diff, but the ~100-line frame loop stays duplicated and will keep
drifting; it does not close the deferred item.

### C — put `Display` in `attractor-player`

`Display` is player plus surface, but the player deliberately does not own
windows or swap chains; that seam is the shell. Rejected.

## Design

- `attractor-shell/src/seed.rs`:
  - `pub fn time_seed() -> u64` — nanoseconds since the epoch mixed with the
    process id, falling back to `0x9E37_79B9_7F4A_7C15 ^ pid`. Ruling: the two
    saver copies used `0x5EED`, but that branch is only reachable when the
    system clock is before 1970, which no supported OS allows; one
    implementation is worth more than preserving it.
  - `pub fn seed_for(seed: u64, index: usize) -> u64` — the current formula,
    `seed ^ index * 0x9E37_79B9_7F4A_7C15`. Behaviour of multi-monitor
    sessions is unchanged.
- `attractor-shell/src/display.rs`:
  - `DisplayError { message }` with `new`, `Display`, `Error` — the same
    message-only shape as the existing `SessionError`.
  - `Display { player, target, width, height, reporting_failure }` with
    `new(target, width, height, overlay_scale, settings, catalog, seed)`,
    `draw(context, dt)` and `resize(width, height, overlay_scale)`, moved
    verbatim from the Linux shell (zero-size guards included). No stored
    `overlay_scale`, because `resize` receives it, as Linux does today.
- Linux shell: `session.rs` is deleted — after the move it holds only
  `Display`, the seeds and `SessionError`, and nothing outside it uses
  `SessionError`. `lib.rs` re-exports `Display` from `attractor_shell`;
  `x11.rs` and `runner.rs` import the seed helpers and `Display` from the shell
  crate; `From<DisplayError> for ShellError` replaces the two-hop
  `SessionError` mapping so `?` keeps working.
- Windows shell: `WindowDisplay { hwnd, overlay_scale, display }`; `new`
  resolves the DPI scale and the `SurfaceTarget`, then delegates; `draw` and
  `resize` delegate. `From<DisplayError> for WindowsError` keeps `?` working.
  `Session::resize` finds the window by `hwnd` as before.
- CLI: replaces its helper with `attractor_shell::seed::time_seed`; adds the
  crate dependency.
- FFI: replaces its helper the same way; no new dependency (it already uses
  `attractor-shell`).
- Tests: the two `seed_for` tests move from the Linux session module to
  `attractor-shell/src/seed.rs`. `Display` gains no headless test because
  `SurfaceTarget` needs a real window; that is unchanged from today, and the
  shells' existing self-tests and cross-compilation checks cover the wiring.

## Verification

- `cargo fmt --check`, workspace clippy and `cargo test --workspace` in
  `rust/`.
- Cross-clippy for the Linux, Windows, Android and wasm targets, as AGENTS.md
  lists them: this iteration touches three of the four shells.
- GPU-backed tests skip with a printed reason in the agent sandbox; the
  Windows and Linux runtime manual passes stay with the reviewer, as recorded
  in STATUS.
- No user-visible change: the same attractors are picked, every launch still
  gets a fresh seed, and every display of one session still gets a distinct
  one.

## What is left to the builder

Nothing beyond the mechanical moves above; open questions from the review were
settled as recorded in the design.
