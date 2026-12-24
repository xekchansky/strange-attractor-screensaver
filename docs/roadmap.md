# Roadmap — ideas after the I0–I22 plan

Status: captured wishes, not scheduled. Each item needs its own design spec
and iteration before implementation; nothing here is a commitment about when
or in what order it lands.

Items 1 and 2 were delivered by **I22** (2026-12-13): the web panel now
overrides the colour mode and every simulation setting, each attractor
coefficient is editable live, and the URL is shareable. What remains of item 1
is the palette question. Item 3 was delivered in two slices: **I23**
(2026-12-20) put the whole native model — attractor pool, colour mode,
overlay — into the shared settings file and the Windows dialog, and the
macOS native settings iteration (2026-12-23) moved the macOS saver onto
`ScreenSaverDefaults` with a configure sheet behind System Settings'
**Options**. A Linux settings front-end remains.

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

**Current state (after I23 and the macOS native settings iteration).**

- The shared `Settings` model stores the pin (`attractor`), the random pool
  (`attractors`), the colour mode (`color_mode`) and the overlay toggle
  (`show_overlay`); unknown keys are ignored and `serde(default)` keeps old
  files readable. The pool limits both the first draw and every
  health-monitor restart, and a pin still wins outside the pool.
- Windows has a settings dialog with all four controls
  (`attractor-windows-saver/src/windows/dialog.rs`, pure rules in
  `dialog_model`).
- macOS stores the same four values in `ScreenSaverDefaults` and edits them
  through the configure sheet behind System Settings' **Options**
  (`Host/Sources/{SaverSettings,SheetModel,ConfigureSheet}.swift`); the
  sandboxed extension cannot see a file in the real home directory, so the
  macOS branch of the file path is gone. A macOS 26 quirk — the sheet shows
  nothing after a full-screen run until System Settings is reopened — is
  documented in the README and `rust/STATUS.md`.
- Linux has no settings UI; the file is hand-edited (documented in
  `shells/linux/README.md`, recorded as an I10 deferred item).

**Shape of what remains.** A Linux settings front-end if one is wanted, and —
for "which colour schemes" beyond the engine's four modes — item 1's named
palettes.

**Affected.** A Linux settings front-end if one is added.

## 4. Colour mode: "Attractor default" is really the sampled mode

**Wish (raised after I24's manual pass).** "Attractor default" should mean a
scheme fixed per attractor, and a random scheme should be a separate choice —
ideally with its own pool — so a pinned attractor does not change colours on
every launch.

**Current state.** `randomizer::select_attractor` draws the colour mode
uniformly from the four modes (`rust/crates/attractor-core/src/randomizer.rs:95`)
on every selection; `data/attractors.json` carries no per-attractor mode.
"Attractor default" therefore means "whatever this seed drew", which is why a
pinned attractor still changes scheme from launch to launch. The settings
`color_mode` override (I23) pins one mode for good.

**Shape.** Either add a per-attractor `color_mode` to the catalog data (then
"Attractor default" becomes deterministic and the randomizer stops drawing
one), or rename the option and add an explicit "random mode" choice with a
pool. Both change the seeded draw order: the mode is drawn before the initial
state, so the randomizer and engine fixtures must be regenerated, and the
catalog schema/validation, both settings UIs and the web `mode` key move with
it.

## 5. Android settings: pool, colour mode and overlay

**Wish (2026-12-23).** Bring the live wallpaper to parity with the desktop
shells: let the picker choose the random pool, the colour mode and the
overlay, not just the pinned attractor.

**Current state.** The picker Activity (`rust/shells/android`) lists the
catalog through the JNI `catalog` call, stores the pin in `SharedPreferences`
under `attractor`, and treats an empty or unknown id as "random each time".
`attractor-ffi`'s `android_support::settings_from_id` builds the model from
that one id, so the I23 fields (`attractors`, `color_mode`, `show_overlay`)
never reach Android. A change applies when the wallpaper engine restarts.

**Shape.** Store the three extra values under the same keys the JSON file
uses; extend the picker with a pooled checklist (rules mirrored from
`dialog_model`/`SheetModel`, with Kotlin tests), a colour-mode list and an
overlay switch; widen the JNI `create` contract to carry the whole model —
either a JSON string deserialised into `Settings` or explicit arguments,
decided in the design. `tests/android_bridge.rs` keeps the Kotlin and Rust
names in sync. Like the desktop shells, the settings take effect on the next
engine start; pushing them into a running engine is a separate task.

**Affected.** `rust/shells/android` (picker, preferences, strings),
`attractor-ffi`'s Android bridge and `android_support`, `tests/android_bridge.rs`,
`shells/android/README.md` and `rust/STATUS.md`; the manual emulator/phone
checklist gates the iteration because CI only builds and lints the APK.

## Shared foundation — delivered by I22, now used by the native shells

`attractor-core` now has `SimulationSettingsOverride` and `attractor-player`
has `Player::apply_settings`, `apply_parameters`, `restart_orbit` and the
`PlayerOptions::color_mode` override. The web panel exercises the live paths;
the native shells apply the file's mode at construction and after every heal.
The remaining native work is UI: the Android picker (item 5) and an optional
Linux front-end.

## Suggested order

1. Android settings: pool, colour mode and overlay (item 5) — the last native
   shell without parity.
2. A Linux settings front-end if the hand-edited file proves insufficient.
3. Named colour palettes in `attractor-view`, if the visitor-facing colour
   choice is still wanted after the mode picker.

## Open questions to settle per item

- Colour "scheme": the engine's four modes answer this for now; whether a
  palette/ramp system is wanted on top is item 1's remaining question.
- Should web overrides live in the URL (shareable, long) or only in the
  session (short links, lost on reload)?
- Android settings transport: one JSON string deserialised into `Settings`
  (reuses the file's serde contract, one JNI argument) or explicit typed
  arguments (longer signature). Decided in the item 5 design.
- ~~Should the attractor pool filter random selection only, or also restrict
  a pinned attractor?~~ Settled by I23: the pool filters random draws and
  restarts; an explicit pin wins.
- ~~Does macOS still present a configure sheet for a third-party `.saver` on
  macOS 13+, and is it available from System Settings?~~ Answered by the
  macOS native settings iteration: System Settings shows **Options**, the
  sheet opens, and its writes reach the saver. The detached-preview quirk is
  recorded in the README and `rust/STATUS.md`.

## Account homepage — delivered (2026-12-24)

`https://xekchansky.github.io/` now carries a bilingual three-project
showcase (`strange-attractor-screensaver`, `Debayering`, `N-body-problem`)
with `robots.txt` and `sitemap.xml`, built from
`docs/superpowers/specs/2026-12-24-homepage-design.md` and its plan. Yandex
has verified the domain. The Google Search Console verification file is also
at the root (`google184269c46a2c3d11.html`, the token the demo already uses);
the owner confirms the property in the console.
