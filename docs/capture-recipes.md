# Capture recipes

Exact reproductions of capture candidates that the human partner liked, kept
in case a future document (for example a colour-mode table) reuses them.
Each command pins every sampled value, so it does not depend on the seed →
parameter mapping staying stable as the catalog grows.

The values were sampled from the catalog on 2026-12-01 with the TSUCS1
descriptor. `--cam-speed 0` freezes the camera, matching the sweep script;
`--warmup-steps 60000 --frames 90` are the CLI defaults used by the sweep.

## TSUCS1, seed 47, azimuth 180, elevation 20 (Depth colour mode)

Landed as `docs/images/attractor-tsucs1-simulation.png`.

```bash
cargo run --release --manifest-path rust/Cargo.toml -p attractor-cli -- \
  --attractor tsucs1 \
  -p a=39.93284710901749 -p c=0.813144240978211 \
  -p d=0.4873934449389772 -p e=0.6318214097683938 \
  -p f=19.60247755529089 \
  --initial-state 0.599254774,0.544168498,-0.654415211 \
  --step 0.000207090 --speed 1.198028350 \
  --trail-color-speed 0.195152359 --trail-length 121539 --color-mode depth \
  --cam-azimuth 180 --cam-elevation 20 --cam-speed 0 \
  --capture-scale 1 --no-overlay --warmup-steps 60000 --frames 90 \
  --screenshot docs/previews/tsucs1/recipe-seed47-az180-el20.png
```

## TSUCS1, seed 48, azimuth 45, elevation 35 (Age colour mode)

Black-and-white candidate; the selection is shared with the next recipe, only
the camera differs.

```bash
cargo run --release --manifest-path rust/Cargo.toml -p attractor-cli -- \
  --attractor tsucs1 \
  -p a=38.06311809174815 -p c=0.8430688687442693 \
  -p d=0.5017553049652267 -p e=0.6462841420530979 \
  -p f=19.49136010817202 \
  --initial-state -0.112537800,-0.490280252,0.894493511 \
  --step 0.000235600 --speed 2.241333700 \
  --trail-color-speed 0.102491598 --trail-length 94303 --color-mode age \
  --cam-azimuth 45 --cam-elevation 35 --cam-speed 0 \
  --capture-scale 1 --no-overlay --warmup-steps 60000 --frames 90 \
  --screenshot docs/previews/tsucs1/recipe-seed48-az45-el35.png
```

## TSUCS1, seed 48, azimuth 180, elevation 20 (Age colour mode)

```bash
cargo run --release --manifest-path rust/Cargo.toml -p attractor-cli -- \
  --attractor tsucs1 \
  -p a=38.06311809174815 -p c=0.8430688687442693 \
  -p d=0.5017553049652267 -p e=0.6462841420530979 \
  -p f=19.49136010817202 \
  --initial-state -0.112537800,-0.490280252,0.894493511 \
  --step 0.000235600 --speed 2.241333700 \
  --trail-color-speed 0.102491598 --trail-length 94303 --color-mode age \
  --cam-azimuth 180 --cam-elevation 20 --cam-speed 0 \
  --capture-scale 1 --no-overlay --warmup-steps 60000 --frames 90 \
  --screenshot docs/previews/tsucs1/recipe-seed48-az180-el20.png
```
