# Roadmap — ideas after the I0–I21 plan

Status: captured wishes, not scheduled. Each item needs its own design spec
and iteration before implementation; nothing here is a commitment about when
or in what order it lands.

## 1. Web demo: colour-scheme picker

**Wish.** Let the visitor choose the colour scheme of the trail in the
browser demo instead of drawing whatever the attractor's catalog entry
specifies.

**Current state.** The engine already has the modes (`TraceColorMode`:
`trail`, `spatial`, `age`, `depth`), but they come from each attractor's
`SimulationSettings.color_mode` in `data/attractors.json`. The web toolbar
(`web/index.html`) exposes only the attractor, a search field and a seed.

**Shape.** A control next to the attractor picker, backed by the URL like the
existing controls, with the catalog value as the default ("Attractor
default") and a reset. Two possible meanings to settle in the spec:

- the engine's four colour modes; or
- named palettes/ramps, which the view layer does not have yet and which
  would be a larger change (`attractor-view` colour ramps).

**Affected.** `web/index.html`, `web/app.js`, `attractor-wasm`, plus an
override path for `SimulationSettings.color_mode` (see item 3's shared
foundation).

## 2. Web demo: all simulation parameters in a collapsible panel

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

## Shared foundation

Items 1–3 all need one piece the engine does not have yet: a user-level
override layer on top of the per-attractor `SimulationSettings`, constructed
once from settings/URL and applied after selection. Doing that in
`attractor-shell` (or a small core type) avoids three separate ad-hoc paths.
The override must stay out of `attractor-core`'s deterministic numerics: it
changes inputs, not the RK4 contract.

## Suggested order

1. Override layer for `SimulationSettings` (foundation).
2. Web colour-scheme picker (small, exercises the override).
3. Web parameter panel (same plumbing, bigger UI).
4. Native settings: schema + Windows dialog first (existing UI), then the
   macOS configure sheet once its feasibility is confirmed, then Linux.

## Open questions to settle per item

- Colour "scheme": engine mode or a new palette/ramp system?
- Should web overrides live in the URL (shareable, long) or only in the
  session (short links, lost on reload)?
- Should the attractor pool filter random selection only, or also restrict
  a pinned attractor?
- Does macOS still present a configure sheet for a third-party `.saver` on
  macOS 13+, and is it available from System Settings?
