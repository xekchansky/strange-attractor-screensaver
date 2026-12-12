# Roadmap — ideas after the I0–I22 plan

Status: captured wishes, not scheduled. Each item needs its own design spec
and iteration before implementation; nothing here is a commitment about when
or in what order it lands.

Items 1 and 2 were delivered by **I22** (2026-12-13): the web panel now
overrides the colour mode and every simulation setting, each attractor
coefficient is editable live, and the URL is shareable. What remains of item 1
is the palette question; item 3 (native settings) is still open.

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

## 3. Native settings window (macOS first, then Windows/Linux)

**Wish.** Screen savers on macOS expose an "Options" sheet; ours should let
the user choose:

- which attractors take part in the random pool;
- which colour schemes the saver may use;
- whether the formula overlay is shown in the corner.

**Current state.**

- The shared `Settings` file stores only a pinned attractor id
  (`attractor-shell/src/settings.rs`); unknown keys are ignored and
  `serde(default)` keeps old files readable, so extending it is
  backward-compatible.
- Windows already has a settings dialog (`attractor-windows-saver/src/windows/dialog.rs`),
  but it exposes only the attractor choice.
- Linux has no settings UI; the file is hand-edited (recorded as an I10
  deferred item).
- The macOS host (`Host/Sources/ScreensaverView.swift`) has no options UI.
  A legacy `ScreenSaverView` can provide a configure sheet; whether current
  macOS System Settings still presents it for a third-party `.saver`, and
  what a screen-saver extension may configure, needs checking first — this
  is the main feasibility risk of the item.

**Shape.** Extend `Settings` with an attractor allow-list (empty = all), a
colour-scheme preference, and an overlay toggle; the shells render the same
model in their own UI. "Which colour schemes" only becomes meaningful after
the engine supports a user-level scheme override, so item 1's override path
is a dependency.

**Affected.** `attractor-shell` settings model and selection,
`attractor-windows-saver` dialog, the macOS host, and a Linux settings
front-end if one is added.

## Shared foundation — delivered by I22

`attractor-core` now has `SimulationSettingsOverride` and `attractor-player`
has `Player::apply_settings`, `apply_parameters` and `restart_orbit`, all
exercised by the web panel. Native settings can reuse them: the override
changes inputs, never the RK4 contract. The remaining native work is the
settings schema, the shell UIs and the macOS configure-sheet feasibility check.

## Suggested order

1. Native settings: schema + Windows dialog first (existing UI), then the
   macOS configure sheet once its feasibility is confirmed, then Linux.
2. Named colour palettes in `attractor-view`, if the visitor-facing colour
   choice is still wanted after the mode picker.

## Open questions to settle per item

- Colour "scheme": engine mode or a new palette/ramp system?
- Should web overrides live in the URL (shareable, long) or only in the
  session (short links, lost on reload)?
- Should the attractor pool filter random selection only, or also restrict
  a pinned attractor?
- Does macOS still present a configure sheet for a third-party `.saver` on
  macOS 13+, and is it available from System Settings?
