# Native settings — design

Date: 2026-12-20
Status: awaiting approval (I23)

## Intent

The screen savers have a settings model that stores exactly one thing: a
pinned attractor id. This iteration turns it into the model the roadmap asked
for — which attractors the random pool may draw, which colour mode the run
uses, and whether the formula overlay is drawn — ships the first native UI for
it (the Windows `/c` dialog, extended), and makes the macOS host honour the
same file so the model is not Windows-only. It is the first slice of
`docs/roadmap.md` item 3; palettes and the macOS configure sheet stay out.

## Current state

- `Settings` (`rust/crates/attractor-shell/src/settings.rs`) holds only
  `attractor: Option<String>`. Windows and Linux load it; the file is plain
  JSON with unknown keys ignored and a missing file meaning defaults.
- The Windows `/c` dialog (`attractor-windows-saver/src/windows/dialog.rs`)
  is one combo box. `accept` builds `Settings { attractor }` from scratch, so
  any field it does not know about would be silently erased on OK.
- `selection::choose` resolves the pin and otherwise draws from the whole
  catalog; there is no pool.
- The macOS host does not read the settings file at all:
  `create_player` in `attractor-ffi` always draws a random attractor, and
  `Settings::environment_path()` returns `None` on macOS because
  `environment_config_root` has no macOS branch.
- A colour mode already exists as the engine's `TraceColorMode`
  (`trail`, `age`, `depth`, `spatial`) with lowercase serde names, and
  `SimulationSettingsOverride::apply` can replace `color_mode` on a base
  `SimulationSettings`. `Player::new` consumes `selection.settings`, so an
  override applied to the selection before construction is enough.
- `PlayerOptions::show_overlay` already exists. `attractor-shell::Display`
  is the single per-surface construction used by the Windows and Linux
  shells; `attractor-ffi` builds its own player for the macOS host and
  Android.
- A heal does not go through selection: `Player::replace_selection` draws
  `randomizer::select_from_catalog` from the catalog vector handed to
  `Player::new`, so every construction site currently passes the full
  validated catalog. The fresh selection also samples a new colour mode, and
  `PlayerOptions` has no colour-mode field to reapply.
- `attractor-windows-saver` links `windows-sys` 0.61 without the
  `Win32_UI_Controls` feature, which a check-box list view needs.

## Goals

1. Extend `Settings` with a colour mode (`color_mode`) and an overlay toggle
   (`show_overlay`) next to the pin, plus an attractor pool (`attractors`),
   all backwards compatible with existing files.
2. Make selection honour the pool: an explicit pin wins; otherwise the random
   draw is limited to the pooled attractors. The pool also governs
   health-monitor restarts, so an attractor the user unchecked never reaches
   the screen, even after a heal.
3. Give macOS a settings home and make the FFI player honour the file (pin,
   pool, colour mode, overlay) even though macOS gets no UI in this
   iteration.
4. Replace the Windows dialog with the layout in this document: pin combo,
   check-box attractor list, colour-mode combo, overlay checkbox, and
   Select all / Clear all buttons. OK saves atomically, Cancel discards.
5. Apply the colour mode and the overlay toggle in every shell that builds a
   player: Windows and Linux through `attractor-shell::Display`, macOS
   through `attractor-ffi`. The chosen colour mode survives a heal, exactly
   as the overlay toggle does.
6. Cover the schema, the pool rules and the dialog's pure model with tests,
   and document the file in the READMEs that already describe it.

## Non-goals

- Named colour palettes or ramps in `attractor-view` (roadmap item 1's
  remaining half).
- The macOS configure sheet, a Linux settings UI, an Android preferences
  change. Android keeps its `SharedPreferences` and the empty-id rule.
- Per-coefficient or per-hyperparameter settings in the native file; the web
  panel already covers live editing, and the file stays small.
- Any change to the RK4 contract, the catalog format or the health monitor.

## Anti-goals

- No new crate and no new dependency.
- Do not mutate catalog entries; the colour mode is applied as an override.
- Do not break old settings files, the Android JNI path or the fed-in id.
- Do not add a settings field that a running saver cannot honour.
- Do not make the saver fail to start because of a settings problem; a
  corrupt file logs, defaults apply, and the dialog is the repair path.

## Constraints

- `Settings` stays plain JSON: `serde(default)`, unknown keys ignored,
  absent keys mean defaults, `{}` is the documented "everything defaults".
- macOS uses the platform's conventional directory:
  `~/Library/Application Support/StrangeAttractor/settings.json`
  (`DIRECTORY_NAME` becomes `StrangeAttractor` for `windows` and `macos`;
  only Linux keeps `strange-attractor`).
- The Windows shell stays raw Win32 through `windows-sys`; no winit, no MFC
  resources file. Dialog geometry stays in 96-DPI units scaled by the
  existing `scaled`/`bounds` helpers.
- `attractor-core` is not expected to change: `TraceColorMode` already
  serializes as lowercase names.

## Approaches

**Where the schema lives.** (a) Extend `Settings` in place with typed
optional fields — chosen: one file, one type, shells already share it.
(b) A separate `Preferences` type converted into `Settings` — an extra layer
with no consumer. (c) Per-shell formats — rejected: the duplicate JSON
schemas already cost us the field mismatch that made the macOS host ignore
the file.

**The pool UI.** (a) A `SysListView32` with `LVS_EX_CHECKBOXES`, one column,
scrolling — chosen: it scales with the catalog, reads as checkboxes, and the
Controls feature is a one-line dependency change. (b) A multi-selection
list box (`LBS_MULTIPLESEL`) — Ctrl-click semantics are unfamiliar and a
selection looks like a highlight, not a checkbox. (c) One `BS_AUTOCHECKBOX`
per attractor — fine at twelve entries, but the dialog would need a scroll
container and hand-made focus handling as the catalog grows.

**How macOS learns its settings.** (a) `attractor-ffi::create_player` loads
`Settings` through `attractor-shell` and applies it — chosen: the parsing
and the rules stay in Rust, the Swift host stays a thin layer, and Android is
unaffected because its environment path is `None`. (b) The Swift host parses
the JSON and passes fields through the C ABI — rejected: a second parser on
the wrong side of the ABI, plus ABI growth for a file the shell does not
need to understand.

**Where the override is applied.** (a) The construction sites pass the pooled
catalog as the player's restart catalog, and `PlayerOptions` gains a
`color_mode` field that the player applies at construction and to every
replacement selection — chosen. (b) Overriding `selection.settings.color_mode`
before construction — works for the first frame but does not survive
`replace_selection`. (c) Calling `Player::apply_settings` after construction
— works, but re-validates paths not needed at startup and also does not
survive `replace_selection`.

## The settings file

```json
{
  "attractor": "lorenz",
  "attractors": ["lorenz", "aizawa", "hadley"],
  "color_mode": "age",
  "show_overlay": false
}
```

- `attractor` — pin; unknown or blank id means random, as today.
- `attractors` — the random pool. Absent or empty means the whole catalog.
  Ids not in the catalog are ignored; duplicates are ignored. Order is
  irrelevant, and the draw still walks the catalog in catalog order, so a
  seed reproduces the same run for a given pool.
- `color_mode` — one of `trail`, `age`, `depth`, `spatial`; absent means "use
  the attractor's catalog value".
- `show_overlay` — `false` hides the formula overlay; absent means shown.
  Serialization omits it when `true` and omits an empty pool, so the default
  file stays `{}`.

New API in `attractor-shell`:

- `Settings::resolve_pool(&self, catalog) -> Vec<AttractorDescriptor>` —
  owned clones of the pooled descriptors in catalog order; the whole catalog
  when the pool is absent, empty or names nothing valid (the last case logs
  one warning).

`selection::choose` keeps its signature and its pin behaviour; it uses
`resolve_pool` for the random branch. The colour mode is not part of the
selection: `PlayerOptions::color_mode` is authoritative (see below).

"Attractor default" means "do not override": the mode stays whatever the
randomizer or the catalog produced. No colour mode is added to the catalog.

## Restarts and heals

The pool governs every draw, not only the first one: each construction site
passes the pooled descriptors as the player's restart catalog, so a
`Restarted` tick stays inside the pool. A pin determines the first run only;
a heal legitimately replaces a degenerate pinned attractor with a pooled one.
`RestartLimiter` keeps a one-attractor pool from thrashing.

The chosen colour mode is a visual preference and outlives a heal:
`PlayerOptions` gains `color_mode: Option<TraceColorMode>`, the player stores
it, and `replace_selection` applies it on top of the sampled selection
instead of using the sampled mode. Live callers of `apply_settings` keep
working unchanged; that path already replaces `selection.settings` wholesale.

Android keeps today's behaviour: its Kotlin picker passes one id, the JNI
path passes the full catalog, and no pool is read.

## The Windows dialog

Opened from Screen Saver Settings → Settings (Windows runs the `.scr` with
`/c`) or directly as `StrangeAttractor.scr /c`. Client area 460×560 at
96 DPI, scaled by the system/window DPI as today.

```
┌─ Strange Attractor ─────────────────────────────────────┐
│ Attractor:                                              │
│ ┌─────────────────────────────────────────────────────┐ │
│ │ Random each time                                  ▾ │ │
│ └─────────────────────────────────────────────────────┘ │
│                                                         │
│ Random pool  (all or none checked = every attractor)    │
│ ┌─────────────────────────────────────────────────────┐ │
│ │ ☑ Aizawa                                            │ │
│ │ ☑ Bouali                                            │ │
│ │ ☐ Chen–Lee                                          │ │
│ │ ☑ Hadley                                            │ │
│ │ ☑ Lorenz                                            │ │
│ │ …                                     (scroll)      │ │
│ └─────────────────────────────────────────────────────┘ │
│ [ Select all ]  [ Clear all ]                           │
│                                                         │
│ Colour mode:                                            │
│ ┌─────────────────────────────────────────────────────┐ │
│ │ Attractor default                                 ▾ │ │
│ └─────────────────────────────────────────────────────┘ │
│                                                         │
│ ☑ Show the formula overlay                              │
│                                                         │
│                                  [ OK ]   [ Cancel ]    │
└─────────────────────────────────────────────────────────┘
```

Behaviour:

- The pin combo keeps today's contents: "Random each time" plus the catalog
  in catalog order, preselected from `attractor`.
- The list view shows every validated attractor name in catalog order. The
  box is checked unless the file names a non-empty pool that excludes it.
  `LVS_EX_CHECKBOXES` state images are toggled by the default list-view
  behaviour (click on the box or the space bar).
- Select all / Clear all set every check box at once.
- OK builds the whole `Settings` and saves it with the existing
  temp-file-plus-rename path. A pool that is all checked or none checked is
  saved as absent (the documented "every attractor" spelling); a private
  subset is saved as the checked ids in catalog order.
- A failed save shows the same message box as today and keeps the window
  open. Cancel, the close box and Escape discard.
- A corrupt settings file starts the dialog from defaults and is repaired by
  OK; a stale pin shows as "Random each time". Stale pool ids are filtered
  through the catalog before the check rule runs, so the dialog shows the
  same set the runtime would draw from; a pool that names only stale ids
  therefore shows every box checked, like an absent pool.
- The colour mode combo offers "Attractor default" followed by the four
  `TraceColorMode` values in declaration order, with human names
  ("Trail (rainbow along the trace)", "Age (black to white fade)",
  "Depth (distance to camera)", "Spatial (x/y/z as red/green/blue)").
- The overlay check box reflects `show_overlay`.

The dialog's pure decisions — `checked` vector from a pool, pool from a
checked vector, combo item names — live in a platform-neutral module of the
Windows crate so they are unit-tested on every OS; the Win32 procedure only
moves data between controls and those functions. The list view needs
`InitCommonControlsEx(ICC_LISTVIEW_CLASSES)` and the `Win32_UI_Controls`
feature.

## macOS

`Settings::environment_config_root` gains a `macos` branch returning
`HOME/Library/Application Support`. `attractor-ffi::create_player` loads the
file (missing or unreadable means defaults, with a warning), builds the
selection through `selection::choose`, passes `settings.resolve_pool` as the
restart catalog and `show_overlay` / `color_mode` in `PlayerOptions`.
No Swift change is needed; the host keeps calling
`attractor_player_create`. The Android JNI path keeps its own
`settings_from_id` and does not read a file because its environment path is
`None`.

**Feasibility check (part of this iteration).** Whether the
`legacyScreenSaver` process can read `~/Library/Application Support` is the
roadmap item's open risk. The check is behavioural: deliver the built
`.saver`, write a settings file with a pin, `"show_overlay": false` and
`"color_mode": "age"`, start the saver from System Settings, and confirm the
pinned attractor draws in the grayscale age mode with no corner text. The
overlay default is on, so its absence alone proves the file was read; a miss
shows a random attractor in a sampled mode with the overlay. The FFI logs the
path at `info` level, but the `log` crate has no logger installed in the
`.saver` process, so that line is a no-op there and is not part of the check.
If the read fails, the fallback is to have the Swift host pass the four
values into the existing options struct (a small ABI extension); that
fallback is only taken if the check fails and is a separate commit.

`Application Support` is not TCC-protected and the `.saver` carries no App
Sandbox entitlement, so the expected outcome is a successful read; the check
exists to make that expectation evidence.

## Testing

- `attractor-shell`: schema round-trip and defaults; unknown keys ignored;
  `resolve_pool` for absent, empty, subset, stale and duplicate ids; pin
  beats pool; a pooled-seed run is reproducible and stays inside the pool;
  macOS path rule as a pure function tested on every OS.
- `attractor-player`: a heal keeps the chosen colour mode and draws from the
  catalog the player was constructed with, so the pool test can assert that a
  restarted run stays inside it.
- `attractor-windows-saver`: the platform-neutral dialog model (stale ids
  filtered, checks from pool, pool from checks, all/none collapse to `None`,
  combo labels); the existing DPI layout test stays.
- `attractor-ffi`: a platform-neutral `apply` test that a loaded `Settings`
  produces the expected selection and overlay flag without a GPU, or the
  same through a fake settings value if file IO is awkward; the header
  drift test must stay green (no ABI change is expected).
- The workspace gate: `cargo fmt --check`, clippy, `cargo test --workspace`,
  plus the Windows and Apple cross-clippy commands from `AGENTS.md`. The
  dialog itself is manual on Windows; the checklist in the crate README
  gains the new controls.

## Documentation

- `rust/crates/attractor-windows-saver/README.md`: the new dialog.
- `rust/shells/linux/README.md`: the two new JSON keys and the macOS path.
- `rust/STATUS.md`: the I23 entry with rulings and deferred items.
- `docs/roadmap.md`: item 3 records the delivered slice and what remains
  (palettes, macOS sheet, Linux UI).

## Left to the builder

- Exact control ids, pixel coordinates and margins inside the sketch.
- Whether `InitCommonControlsEx` is called once per process or per dialog
  (either is correct; prefer once, guarded).
- Whether the mode labels live in the dialog model or an adjacent table.
- How the FFI test fakes a settings value without touching the user's home
  directory (a settings value passed directly to a pure helper is the likely
  shape; the file read itself may stay untested by unit tests and be covered
  by the macOS feasibility check).
- Whether the macOS "file loaded" log line belongs in `attractor-ffi` or in
  the host (the FFI side is expected).
- README wording.
