# Web demo

The GitHub Pages build of the screensaver: the same Rust player
(`attractor-player`) compiled to WebAssembly, drawing into a `<canvas>`.
The overlay is DOM text, not engine text (design decision D8).

## Layout

| Path | Contents |
| --- | --- |
| `index.html`, `styles.css` | The page and its dark, full-screen layout. |
| `app.js` | The `requestAnimationFrame` loop, the DOM overlay and the URL-backed controls. |
| `build.sh` | Builds `rust/crates/attractor-wasm` for `wasm32-unknown-unknown` and runs `wasm-bindgen` into `pkg/`. |
| `tests/` | Playwright checks: non-blank canvas, animation, WebGL2 fallback, clean console. |

`pkg/` is generated and git-ignored. The page imports it directly, so open it
over HTTP (ES modules and WebAssembly do not load from `file://`).

## Build and run

```bash
# once: the wasm target and a matching wasm-bindgen CLI
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # must match the crate

./web/build.sh
cd web && python3 -m http.server 4173
# open http://127.0.0.1:4173/
```

`build.sh` also runs `wasm-opt -Oz` when the binary is on `PATH`; the bundle
works without it.

## URL parameters

The address bar is the whole state, so a link reproduces the frame it shows:

| Parameter | Meaning |
| --- | --- |
| `attractor` | Catalog id (`lorenz`, `chua`, `sprott_a`, …). Missing or unknown means a random attractor. |
| `seed` | Unsigned 64-bit seed for the parameter sampling and the camera. The page invents one and writes it into the URL when the link has none. |
| `backend` | `webgl2` forces the WebGL2 fallback; anything else lets wgpu prefer WebGPU. |
| `step`, `speed`, `cam`, `cspeed`, `trail` | Overrides for the step size, simulation speed, camera rotation speed, trail colour speed and trail length. Clamped to the attractor's declared ranges. |
| `mode` | Colour mode: `trail`, `age`, `depth` or `spatial`. Absent keeps the attractor's sampled mode. |
| `p.<name>` | Attractor coefficient override, e.g. `p.r=27.5`. Names the attractor does not declare are ignored. |
| `health` | `0` turns the health checks off; `1` turns them on. Absent means on, unless `step` or a `p.*` key is present. |
| `overlay` | Comma-separated overlay groups: `name`, `formulas`, `parameters`, `state`; `none` hides the overlay. Absent means all four. |

The page writes every non-default value into the address bar with
`history.replaceState`, so **Share** only copies the current link. Changing the
attractor drops the `p.*` keys (coefficients belong to the old one); changing
the seed keeps everything.

## Controls drawer

**Controls** opens a collapsible drawer with everything the demo exposes. On a
desktop it docks to the right edge; on a narrow screen it becomes a bottom
sheet. Its open state is remembered for the session (UI only, never part of the
shared URL). The sections (all collapsible and open by default, except the
attractor list itself, which is always visible) are:

- **Attractor** — a searchable list (type to filter the catalog); the selected
  entry is highlighted.
- **Attractor coefficients** — one slider and one number field per coefficient;
  the slider spans the catalog range, the number field accepts values beyond
  it.
- **Run** — the seed with **New seed**, and the auto-restart checkbox.
- **Simulation** — step size and simulation speed.
- **Visualisation** — colour mode, trail colour speed, camera rotation speed
  and trail length.
- **Overlay** — checkboxes for the attractor name, formulas, coefficients and
  coordinates; with none selected the corner overlay is hidden.
- **Actions** — **Restart orbit** (back to the initial state, same settings),
  **Restore attractor defaults** (the values the seed sampled) and **Share**.
  The source link sits in the footer.

Edits apply to the running orbit without a reload. Changing the step size or a
coefficient switches to study mode and clears the health checkbox; visual and
speed edits leave it alone. In study mode closed orbits are ordinary results
and a non-finite/diverged state pauses the loop on the last good frame with a
notice. With the checkbox on, a degenerate run reloads with a fresh seed and a
random attractor, so the link always reproduces what is on screen.

## Browser tests

```bash
cd web
npm install
npx playwright install chromium
npm test
```

The suite starts the static server itself. It runs the WebGL2 path explicitly
(`?backend=webgl2`) and asserts the backend actually used, so a browser
without WebGPU still covers the fallback the ADR requires.
