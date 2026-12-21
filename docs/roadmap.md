# Roadmap — ideas after the I0–I22 plan

Status: captured wishes, not scheduled. Each item needs its own design spec
and iteration before implementation; nothing here is a commitment about when
or in what order it lands.

Items 1 and 2 were delivered by **I22** (2026-12-13): the web panel now
overrides the colour mode and every simulation setting, each attractor
coefficient is editable live, and the URL is shareable. What remains of item 1
is the palette question. Item 3's first slice was delivered by **I23**
(2026-12-20): the whole native model — attractor pool, colour mode, overlay —
lives in the shared settings file and the Windows dialog edits it; macOS is
sandboxed away from the file, so its settings need `ScreenSaverDefaults`
together with the configure sheet, and a Linux UI remains.

## 1. Web demo: colour-scheme picker — mode picker delivered by I22

**Wish.** Let the visitor choose the colour scheme of the trail in the
browser demo instead of drawing whatever the attractor's catalog entry
specifies.

**Current state.** The web panel now selects one of the engine's four modes
(`trail`, `spatial`, `age`, `depth`) and writes it as the `mode` URL key, with
the catalog value as "Attractor default". The palette/ramp half of the wish is
still open: the view layer computes its colours in `attractor-view/src/trail.rs`
and has no named ramps.

**Shape.** A palette would be a new concept in `attractor-view` (a named ramp
interpolated by the active mode) plus a catalog or URL field, not just another
`TraceColorMode` variant.

**Affected.** `web/index.html`, `web/app.js`, `attractor-wasm`, plus an
override path for `SimulationSettings.color_mode` (see item 3's shared
foundation).

## 2. Web demo: all simulation parameters in a collapsible panel — delivered by I22

**Wish.** A drop-down/side panel where every simulation parameter can be
tuned: step size, simulation speed, camera rotation speed, trail colour
speed, trail length, colour mode, and the attractor's own parameter ranges
where that makes sense.

**Current state.** The values are per-attractor data
(`SimulationSettings` in `attractor-core/src/simulation_settings.rs`); the
web demo takes them as-is and only randomises the orbit within the catalog
ranges.

**Shape.** A `<details>` panel that overrides individual fields, with a
"restore attractor defaults" button and URL-backed state (or sessionStorage,
to keep links short). Guard rails matter: a step size that is too large
produces `Periodic`/`Diverged` health verdicts, so the panel should either
clamp to values the health monitor accepts or surface the verdict instead of
hiding it.

**Affected.** The same web files, plus an explicit override object handed to
the player/wasm instead of mutating the decoded catalog entry.

## 3. Native settings window — first slice delivered by I23

**Wish.** Screen savers on macOS expose an "Options" sheet; ours should let
the user choose:

- which attractors take part in the random pool;
- which colour schemes the saver may use;
- whether the formula overlay is shown in the corner.

**Current state (after I23).**

- The shared `Settings` file stores the pin (`attractor`), the random pool
  (`attractors`), the colour mode (`color_mode`) and the overlay toggle
  (`show_overlay`); unknown keys are ignored and `serde(default)` keeps old
  files readable. The pool limits both the first draw and every
  health-monitor restart, and a pin still wins outside the pool.
- Windows has a settings dialog with all four controls
  (`attractor-windows-saver/src/windows/dialog.rs`, pure rules in
  `dialog_model`).
- Linux has no settings UI; the file is hand-edited (documented in
  `shells/linux/README.md`, recorded as an I10 deferred item).
- The macOS host cannot read the JSON file: `legacyScreenSaver` is a
  sandboxed extension whose home is its container, so the file at
  `~/Library/Application Support/StrangeAttractor/settings.json` is invisible
  (recorded in `rust/STATUS.md`, 2026-12-21). The platform's storage for
  legacy savers is `ScreenSaverDefaults`, which doubles as the storage behind
  a configure sheet. Whether current macOS System Settings still presents a
  configure sheet for a third-party `.saver` still needs checking.

**Shape of what remains.** The macOS configure sheet (feasibility first, then
a UI that renders the existing model), a Linux settings front-end if one is
wanted, and — for "which colour schemes" beyond the engine's four modes —
item 1's named palettes.

**Affected.** `Host/Sources/ScreensaverView.swift` (or a new sheet file) for
the configure sheet, and a Linux settings front-end if one is added.

## Shared foundation — delivered by I22, now used by the native shells

`attractor-core` now has `SimulationSettingsOverride` and `attractor-player`
has `Player::apply_settings`, `apply_parameters`, `restart_orbit` and the
`PlayerOptions::color_mode` override. The web panel exercises the live paths;
the native shells apply the file's mode at construction and after every heal.
The remaining native work is UI: the macOS configure sheet and an optional
Linux front-end.

## Suggested order

1. macOS settings: move them to `ScreenSaverDefaults` (the sandbox-readable
   store), check whether System Settings still presents a configure sheet,
   then build the sheet over the existing settings model.
2. A Linux settings front-end if the hand-edited file proves insufficient.
3. Named colour palettes in `attractor-view`, if the visitor-facing colour
   choice is still wanted after the mode picker.

## Open questions to settle per item

- Colour "scheme": the engine's four modes answer this for now; whether a
  palette/ramp system is wanted on top is item 1's remaining question.
- Should web overrides live in the URL (shareable, long) or only in the
  session (short links, lost on reload)?
- ~~Should the attractor pool filter random selection only, or also restrict
  a pinned attractor?~~ Settled by I23: the pool filters random draws and
  restarts; an explicit pin wins.
- Does macOS still present a configure sheet for a third-party `.saver` on
  macOS 13+, and is it available from System Settings? I23 proved the host
  process can read the settings file; the sheet itself is still unverified.
