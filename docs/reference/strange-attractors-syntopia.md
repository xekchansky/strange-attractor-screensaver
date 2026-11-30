# Reference: Syntopia — Strange Attractors (WebGL)

External inspiration for future visualization settings and parameters.

- Live: <https://syntopia.github.io/StrangeAttractors/>
- Source: <https://github.com/Syntopia/StrangeAttractors>
- Author: Mikael Hvidtfeldt Christensen (Syntopia)
- Stack: three.js (WebGL) + dat.gui, EffectComposer post-processing, HDR
  environment cube map with PMREM, `OrbitControls`, `stats.js`.
- Output: high-resolution PNG, plus OBJ and STL geometry export.

## Geometry

The attractor path is extruded into a **swept circular tube** (not a flat
ribbon):

- `steps` — number of path samples; `stepSize` — integration increment
  (`count * 1000` samples are built; each sample advances two half-steps after
  a 1000-iteration warm-up).
- `radius` — profile radius; `facets` — number of profile segments (the ring
  repeats one point so it closes).
- A propagated frame is built per sample: a side vector is advanced from the
  previous sample, projected perpendicular to the current direction and
  normalized; the second frame vector is `direction × side`.
- Vertex normals come from the profile; end caps add a fan per path end.
- No UVs; a color array is allocated but left empty (the material is a single
  lit color).

## Visualization controls (dat.gui defaults)

| Group | Control | Default |
| --- | --- | --- |
| Scene | projection (`normal`/other), background, showFPS | normal, off, off |
| Post | bloomEnabled / threshold / strength / radius | on, 0.849, 0.794, 1 |
| Post | vignetteEnabled (0.95, 2.0), filmEnabled | off, on |
| Post | ssaoEnabled, fxaoEnabled, onlyAO, aoRadius, aoClamp | on, on, off, 22.586, 1 |
| Post | exposure, nIntensity, sIntensity, lumInfluence | 1.23, 0.099, 0.154, 1 |
| Material | metalness, roughness, reflectivity | 0.286, 0.507, 0.1 |
| Material | clearCoat, clearCoatRoughness | 0.33, 0.363 |
| Material | color, groundColor, wireframe | white, olive, off |
| Geometry | steps, radius, stepSize, facets | 50, 0.1, 0.02, 4 |
| Export | exportScale (1–10) | 2 |

Extra: a ground plane with soft shadows, a roughness map, an HDR environment,
and tone mapping + gamma. Camera is a 40° perspective orbit at `(0, 25, 50)`.

## Attractor catalog and parameters

Each entry also carries a step-scale `τ` (useful analogue to our `step_size`,
especially for stiff systems): Lorenz and Nose–Hoover use `1/5`, Rössler
`1/10.1`, Chen Lee / Dequan Li / Liu Chen / TSUCS2 `1/10`, TSUCS1 `1/100.1`,
Hadley `1/2`. Full list with defaults and formulas:

| Attractor | Parameters (defaults) | τ |
| --- | --- | --- |
| Aizawa | a 0.95, b 0.7, e 0.25, c 0.6, d 3.5, f 0.1 | 1 |
| Rucklidge | kappa 2, alpha 6.7 | 1 |
| Lorenz | a 10, b 28, c 8/3 | 1/5 |
| Chen Lee | a 5, b −10, c −0.38 | 1/10 |
| Arneodo | a −6, b 4.3, c −2 | 1 |
| Bouali | a 4, b 1, alfa 0.3, beta 0.05, c 1.5, s 1 | 1 |
| Dequan Li | a 40, b 1.833, d 0.16, e 0.65, p 55, g 20 | 1/10 |
| Liu Chen | a 2.4, b −3.78, c 14, d −11, e 4.0, f 5.58, g −1 | 1/10 |
| Nose–Hoover | a 0.750 | 1/5 |
| Halvorsen | a 1.4 | 1/5 |
| Hadley | a 0.2, b 4.0, f 8.0, g 1.0 | 1/2 |
| TSUCS2 | a 40, b 55, c 1.833, d 0.16, e 0.65, f 20 | 1/10 |
| Rössler | a 0.2, b 0.2, c 5.7 | 1/10.1 |
| TSUCS1 | a 40.0, c 0.833, d 0.5, e 0.65, f 20.0 | 1/100.1 |

Formulas follow the Meier reference pages
(<http://www.3d-meier.de/tut19/Seite0.html>).

## What we could borrow

- **More catalog entries.** Attractors are pure data for us, so Rucklidge,
  Arneodo, Bouali, Dequan Li, Liu Chen, Nose–Hoover, Hadley and TSUCS1/2 can
  be added as JSON entries without code (need formula-parser coverage and
  golden fixtures).
- **Per-attractor time scaling.** Their τ per attractor is the same idea our
  `step_size` range encodes; a per-attractor default is easy to expose.
- **Optional tube geometry.** Our trail is a camera-facing ribbon; a swept tube
  with `radius` + `facets` is an alternative look that reads well under
  lighting.
- **Post-processing.** Bloom, vignette, SSAO, film grain and exposure are
  cheap visual upgrades in a wgpu pipeline.
- **Material controls.** metalness / roughness / reflectivity / clear coat
  would give the ribbon a lit, physical surface instead of flat vertex colors.
- **High-resolution and mesh export.** `exportScale` 1–10 for stills; OBJ/STL
  export turns the trail into printable geometry.
- **Live tuning panel.** A dat.gui-style overlay for parameters would speed up
  visual exploration; we already have the CLI overrides to back it.

## Differences

- They render one lit white tube with lighting and shadows; our value is the
  color-mode machinery (trail / age / depth / spatial) and the bounded,
  real-time trail.
- Their color array is unused, so there is no along-curve gradient to compare
  with our modes.
