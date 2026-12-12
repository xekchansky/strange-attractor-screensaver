// Page glue: the frame loop, the DOM overlay, the URL-backed controls and the
// live simulation panel.
//
// The URL is the single source of state. The attractor, the seed, the backend
// and every non-default simulation value live in the query string, so reloading
// — or sharing the link — reproduces the same run. Rust owns the simulation;
// this file only drives it.

import init, { catalog_json, start } from "./pkg/attractor_wasm.js";

const stage = document.getElementById("stage");
const overlay = document.getElementById("overlay");
const status = document.getElementById("status");
const attractorList = document.getElementById("attractor-list");
const searchInput = document.getElementById("search");
const overlayInputs = [
  ...document.querySelectorAll("#overlay-fields input[data-overlay]"),
];
const seedInput = document.getElementById("seed");
const reseedButton = document.getElementById("reseed");
const panel = document.getElementById("panel");
const drawerToggle = document.getElementById("drawer-toggle");
const simulationFields = document.getElementById("simulation-fields");
const visualFields = document.getElementById("visual-fields");
const parameterFields = document.getElementById("parameter-fields");
const healthInput = document.getElementById("health");
const restartButton = document.getElementById("restart-orbit");
const restoreButton = document.getElementById("restore-defaults");
const shareButton = document.getElementById("share");
const notice = document.getElementById("notice");
const noticeText = document.getElementById("notice-text");
const noticeRestart = document.getElementById("notice-restart");

const SHARE_LABEL = "Copy run link";

const query = new URLSearchParams(location.search);

const SETTING_LABELS = {
  step: "Step size",
  speed: "Sim speed",
  cam: "Camera speed",
  cspeed: "Colour speed",
  trail: "Trail length",
};
const OVERRIDE_KEYS = [
  "step",
  "speed",
  "cam",
  "cspeed",
  "trail",
  "mode",
  "health",
  "overlay",
];

/** A fresh 64-bit seed as a decimal string. */
function randomSeed() {
  const words = new Uint32Array(2);
  crypto.getRandomValues(words);
  return ((BigInt(words[0]) << 32n) | BigInt(words[1])).toString();
}

/**
 * Resize the canvas to its CSS size in device pixels.
 * @returns {[number, number]} backing-store size
 */
function fitCanvas() {
  const ratio = Math.min(window.devicePixelRatio || 1, 2);
  const width = Math.max(1, Math.round(stage.clientWidth * ratio));
  const height = Math.max(1, Math.round(stage.clientHeight * ratio));
  if (stage.width !== width || stage.height !== height) {
    stage.width = width;
    stage.height = height;
  }
  return [width, height];
}

/** Show a fatal message instead of a canvas. */
function showStatus(message) {
  status.textContent = message;
  status.hidden = false;
}

/** Stop the frame loop after a real failure. */
function fatal(error) {
  state.stage = "failed";
  state.error = String(error);
  console.error(error);
  showStatus(`The demo stopped: ${error}`);
}

let catalogEntries = [];
let selectedAttractor = "";

/** Rebuild the picker list so only entries matching `filter` are offered. */
function fillPicker(entries, selected, filter = "") {
  catalogEntries = entries;
  selectedAttractor = selected;

  const needle = filter.trim().toLowerCase();
  const matches = entries.filter(
    (entry) =>
      !needle ||
      entry.id.includes(needle) ||
      entry.name.toLowerCase().includes(needle),
  );
  const options = [{ id: "", name: "Random each time" }, ...matches];
  attractorList.replaceChildren(
    ...options.map((entry) => {
      const item = document.createElement("li");
      const button = document.createElement("button");
      button.type = "button";
      button.setAttribute("role", "option");
      button.setAttribute("aria-selected", String(entry.id === selected));
      button.textContent = entry.name;
      button.addEventListener("click", () => chooseAttractor(entry.id));
      item.append(button);
      return item;
    }),
  );
}

function chooseAttractor(id) {
  if (id === selectedAttractor) {
    return;
  }
  // Coefficients belong to the old attractor; the simulation settings and the
  // visual choices carry over.
  const next = new URLSearchParams(location.search);
  if (id === "") {
    next.delete("attractor");
  } else {
    next.set("attractor", id);
  }
  for (const key of [...next.keys()]) {
    if (key.startsWith("p.")) {
      next.delete(key);
    }
  }
  location.search = next.toString();
}

/** Navigate to the same page with one query parameter changed. */
function navigate(changes) {
  const next = new URLSearchParams(location.search);
  for (const [key, value] of Object.entries(changes)) {
    if (value === null || value === "") {
      next.delete(key);
    } else {
      next.set(key, value);
    }
  }
  location.search = next.toString();
}

// Give the page a seed even when the link carries none, so what is on screen
// can be shared by copying the address bar.
let seed = query.get("seed");
if (!seed || !/^\d+$/.test(seed)) {
  seed = randomSeed();
  query.set("seed", seed);
  history.replaceState(null, "", `?${query.toString()}`);
}
seedInput.value = seed;

const selected = query.get("attractor") || "";
fitCanvas();

// `stage` and `error` are diagnostics: a browser test that times out waiting
// for frames reads them to tell "the bundle loaded", "the GPU refused the
// canvas" and "a frame raised" apart.
const state = {
  frames: 0,
  backend: "starting",
  adapter: "",
  attractorId: selected,
  attractorName: "",
  seed,
  stage: "module",
  error: "",
  paused: false,
};
window.__attractorDemo = state;

let demo;
let controls = null;
let paused = false;
let urlTimer = null;

/**
 * Set a slider's granularity from its declared range: a hundred steps, and
 * whole points for the trail length.
 */
function rangeStep(key, field) {
  const span = field.max - field.min;
  if (key === "trail") {
    return String(Math.max(1, Math.round(span / 100)));
  }
  if (!(span > 0)) {
    return "any";
  }
  // A decimal step (a hundredth of the range's magnitude) keeps slider values
  // round and exactly representable, e.g. 0.01 for [24, 30] so 25 is exact.
  const magnitude = 10 ** Math.floor(Math.log10(span));
  return String(magnitude / 100);
}

let settingsView = null;

function buildSettings() {
  simulationFields.replaceChildren();
  visualFields.replaceChildren();

  const modeLabel = document.createElement("label");
  modeLabel.className = "field-row";
  modeLabel.textContent = "Colour mode";
  const modeSelect = document.createElement("select");
  modeSelect.append(new Option("Attractor default", ""));
  for (const mode of controls.modes) {
    modeSelect.append(new Option(mode, mode));
  }
  modeSelect.addEventListener("change", () => {
    const value = modeSelect.value || controls.color_mode.base;
    apply({ settings: { mode: value } });
  });
  modeLabel.append(modeSelect);
  visualFields.append(modeLabel);

  const ranges = {};
  const readouts = {};
  for (const key of Object.keys(SETTING_LABELS)) {
    const field = controls.settings[key];
    const label = document.createElement("label");
    label.className = "field-row";
    label.textContent = SETTING_LABELS[key];
    const input = document.createElement("input");
    input.type = "range";
    input.dataset.key = key;
    input.min = field.min;
    input.max = field.max;
    input.step = rangeStep(key, field);
    const readout = document.createElement("span");
    input.addEventListener("input", () => {
      const value =
        key === "trail" ? Math.round(Number(input.value)) : Number(input.value);
      const changes = { settings: { [key]: value } };
      if (key === "step") {
        changes.health = false;
      }
      apply(changes);
    });
    label.append(input, readout);
    // Step size and simulation speed change the numerical dynamics; the rest
    // changes only what the camera and the ribbon draw.
    const container =
      key === "step" || key === "speed" ? simulationFields : visualFields;
    container.append(label);
    ranges[key] = input;
    readouts[key] = readout;
  }
  return { modeSelect, ranges, readouts };
}

function renderSettings() {
  if (settingsView === null) {
    settingsView = buildSettings();
  }
  const mode = controls.color_mode;
  settingsView.modeSelect.value = mode.value === mode.base ? "" : mode.value;
  settingsView.modeSelect.dataset.base = mode.base;
  for (const [key, input] of Object.entries(settingsView.ranges)) {
    const field = controls.settings[key];
    input.min = field.min;
    input.max = field.max;
    input.value = field.value;
    input.step = rangeStep(key, field);
    settingsView.readouts[key].textContent = String(field.value);
  }
}

let parameterView = null;

function parameterValue(name) {
  return controls.parameters.find((parameter) => parameter.name === name)?.value;
}

function buildParameters() {
  parameterFields.replaceChildren();
  if (controls.parameters.length === 0) {
    const empty = document.createElement("p");
    empty.textContent = "This attractor has no coefficients.";
    parameterFields.append(empty);
    return [];
  }

  return controls.parameters.map((parameter) => {
    const label = document.createElement("label");
    label.className = "parameter-row";
    label.dataset.name = parameter.name;
    label.textContent = parameter.name;

    const range = document.createElement("input");
    range.type = "range";
    range.min = parameter.min;
    range.max = parameter.max;
    range.step = rangeStep("coef", parameter);
    range.addEventListener("input", () => {
      const value = Number(range.value);
      number.value = String(value);
      apply({ parameters: { [parameter.name]: value }, health: false });
    });

    const number = document.createElement("input");
    number.type = "number";
    number.step = "any";
    let numberTimer = null;
    const applyNumber = () => {
      if (number.value === "") {
        return;
      }
      const value = Number(number.value);
      if (!Number.isFinite(value)) {
        number.value = String(parameterValue(parameter.name));
        return;
      }
      apply({ parameters: { [parameter.name]: value }, health: false });
    };
    // Apply while typing, but only after a short pause, so an intermediate
    // "1" in "1e9" does not become the value. Blur or Enter applies at once.
    number.addEventListener("input", () => {
      clearTimeout(numberTimer);
      numberTimer = setTimeout(applyNumber, 200);
    });
    number.addEventListener("change", () => {
      clearTimeout(numberTimer);
      applyNumber();
    });

    label.append(range, number);
    parameterFields.append(label);
    return { name: parameter.name, range, number };
  });
}

function renderParameters() {
  if (parameterView === null) {
    parameterView = buildParameters();
  }
  for (const view of parameterView) {
    // `controls` is replaced after every apply, so read the value fresh
    // instead of keeping the snapshot the row was built from.
    const parameter = controls.parameters.find(
      (candidate) => candidate.name === view.name,
    );
    if (parameter === undefined) {
      continue;
    }
    view.range.min = parameter.min;
    view.range.max = parameter.max;
    view.range.value = String(
      Math.min(Math.max(parameter.value, parameter.min), parameter.max),
    );
    view.number.value = String(parameter.value);
    view.number.dataset.outOfRange = String(
      parameter.value < parameter.min || parameter.value > parameter.max,
    );
  }
}

function renderControls() {
  healthInput.checked = controls.health;
  for (const input of overlayInputs) {
    input.checked = controls.overlay.includes(input.dataset.overlay);
  }
  overlay.hidden = controls.overlay.length === 0;
  renderSettings();
  renderParameters();
}

/** Apply a partial panel update and mirror the result into the page. */
function apply(changes) {
  let updated;
  try {
    updated = demo.apply(JSON.stringify(changes));
  } catch (error) {
    showNotice(`Cannot apply the change: ${error}`, { restart: false });
    return;
  }
  controls = JSON.parse(updated);
  renderControls();
  scheduleUrlWrite();
  if (paused) {
    restartOrbit();
  }
}

function showNotice(text, { restart = true } = {}) {
  noticeText.textContent = text;
  noticeRestart.hidden = !restart;
  notice.hidden = false;
}

function restartOrbit() {
  try {
    demo.restart_orbit();
  } catch (error) {
    fatal(error);
    return;
  }
  paused = false;
  state.paused = false;
  notice.hidden = true;
}

/** The query string that describes the current on-screen state. */
function overrideQuery() {
  const next = new URLSearchParams(location.search);
  for (const key of OVERRIDE_KEYS) {
    next.delete(key);
  }
  for (const key of [...next.keys()]) {
    if (key.startsWith("p.")) {
      next.delete(key);
    }
  }
  if (controls !== null) {
    for (const [key, field] of Object.entries(controls.settings)) {
      if (field.value !== field.base) {
        next.set(key, String(field.value));
      }
    }
    if (controls.color_mode.value !== controls.color_mode.base) {
      next.set("mode", controls.color_mode.value);
    }
    for (const parameter of controls.parameters) {
      if (parameter.value !== parameter.base) {
        next.set(`p.${parameter.name}`, String(parameter.value));
      }
    }
    if (!controls.health) {
      next.set("health", "0");
    }
    if (controls.overlay.length < 4) {
      next.set(
        "overlay",
        controls.overlay.length === 0 ? "none" : controls.overlay.join(","),
      );
    }
  }
  return next;
}

function writeUrlNow() {
  if (urlTimer !== null) {
    clearTimeout(urlTimer);
    urlTimer = null;
  }
  const search = overrideQuery().toString();
  if (`?${search}` !== location.search) {
    history.replaceState(null, "", `?${search}`);
  }
}

function scheduleUrlWrite() {
  if (urlTimer !== null) {
    clearTimeout(urlTimer);
  }
  urlTimer = setTimeout(writeUrlNow, 100);
}

const DRAWER_KEY = "strange-attractor-drawer-visible";

function drawerOpen() {
  return panel.classList.contains("open");
}

function setDrawer(open, remember = true) {
  panel.classList.toggle("open", open);
  panel.toggleAttribute("inert", !open);
  panel.setAttribute("aria-hidden", String(!open));
  drawerToggle.textContent = open ? "Close" : "Controls";
  drawerToggle.setAttribute("aria-expanded", String(open));
  if (remember) {
    try {
      sessionStorage.setItem(DRAWER_KEY, open ? "1" : "0");
    } catch {
      // Private modes may refuse storage; the drawer just starts closed.
    }
  }
}

// Restore the drawer's UI state. This is presentation only and never enters
// the shared URL. A first visit opens the drawer on a desktop so the controls
// are discoverable, and leaves it closed on a phone where the sheet would
// cover most of the canvas; an explicit choice is remembered for the session.
let storedDrawer = null;
try {
  storedDrawer = sessionStorage.getItem(DRAWER_KEY);
} catch {
  storedDrawer = null;
}
const drawerStartsOpen =
  storedDrawer === null
    ? window.matchMedia("(min-width: 721px)").matches
    : storedDrawer === "1";
setDrawer(drawerStartsOpen, false);

drawerToggle.addEventListener("click", () => {
  setDrawer(!drawerOpen());
});

document.addEventListener("click", (event) => {
  if (
    drawerOpen() &&
    event.target instanceof Element &&
    !panel.contains(event.target) &&
    !drawerToggle.contains(event.target)
  ) {
    setDrawer(false);
  }
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    setDrawer(false);
  }
});

searchInput.addEventListener("input", () => {
  fillPicker(catalogEntries, selectedAttractor, searchInput.value);
});

for (const input of overlayInputs) {
  input.addEventListener("change", () => {
    const parts = overlayInputs
      .filter((entry) => entry.checked)
      .map((entry) => entry.dataset.overlay);
    apply({ overlay: parts });
  });
}

try {
  await init();
  state.stage = "wasm-ready";

  const catalog = JSON.parse(catalog_json());
  fillPicker(catalog, selected);

  state.stage = "starting";
  demo = await start(stage, location.search, BigInt(seed));
  controls = JSON.parse(demo.controls());
  renderControls();
  state.stage = "running";
} catch (error) {
  state.stage = "failed";
  state.error = String(error);
  console.error(error);
  showStatus(`Cannot start the demo: ${error}`);
  throw error;
}

state.backend = demo.backend();
state.adapter = demo.adapter();
state.attractorName = demo.attractor_name();

seedInput.addEventListener("change", () => {
  if (/^\d+$/.test(seedInput.value)) {
    navigate({ seed: seedInput.value });
  } else {
    seedInput.value = seed;
  }
});

reseedButton.addEventListener("click", () => {
  navigate({ seed: randomSeed() });
});

healthInput.addEventListener("change", () => {
  if (!healthInput.checked) {
    apply({ health: false });
    return;
  }
  // Re-checking the box returns to a machine-sampled orbit: drop the dynamics
  // overrides, keep the visual ones, and reload so the sampled base wins.
  const next = overrideQuery();
  next.delete("step");
  for (const key of [...next.keys()]) {
    if (key.startsWith("p.")) {
      next.delete(key);
    }
  }
  next.set("health", "1");
  location.search = next.toString();
});

restartButton.addEventListener("click", restartOrbit);
noticeRestart.addEventListener("click", restartOrbit);

restoreButton.addEventListener("click", () => {
  const settings = {};
  for (const [key, field] of Object.entries(controls.settings)) {
    settings[key] = field.base;
  }
  settings.mode = controls.color_mode.base;
  const parameters = {};
  for (const parameter of controls.parameters) {
    parameters[parameter.name] = parameter.base;
  }
  apply({ settings, parameters, health: true });
  restartOrbit();
});

shareButton.addEventListener("click", async () => {
  writeUrlNow();
  try {
    await navigator.clipboard.writeText(location.href);
    shareButton.textContent = "Copied!";
    setTimeout(() => {
      shareButton.textContent = SHARE_LABEL;
    }, 1200);
  } catch {
    showNotice(location.href, { restart: false });
  }
});

new ResizeObserver(() => {
  const [width, height] = fitCanvas();
  demo.resize(width, height);
}).observe(stage);

// The first callback establishes the clock origin: the animation must not
// depend on the epoch offset between performance.now() and Date.now().
let previous = null;
let overlayDrawnAt = 0;

function frame(timestamp) {
  const dt = previous === null ? 0 : Math.min((timestamp - previous) / 1000, 0.1);
  previous = timestamp;

  if (!paused) {
    let result;
    try {
      result = demo.tick(dt);
    } catch (error) {
      fatal(error);
      return;
    }

    if (result.startsWith("stopped:")) {
      const issue = result.slice("stopped:".length);
      if (controls.health) {
        // A machine-sampled run: replace it with a fresh random one. The seed
        // makes the replacement authoritative and reproducible.
        const next = overrideQuery();
        next.delete("attractor");
        next.delete("step");
        for (const key of [...next.keys()]) {
          if (key.startsWith("p.")) {
            next.delete(key);
          }
        }
        next.set("seed", randomSeed());
        next.set("health", "1");
        location.search = next.toString();
        return;
      }
      paused = true;
      state.paused = true;
      showNotice(
        `The orbit stopped (${issue}). Adjust the controls or restart the orbit.`,
      );
    } else {
      state.frames = demo.frames();
      state.attractorId = demo.attractor_id();
      state.attractorName = demo.attractor_name();
    }
  }

  try {
    demo.render();
  } catch (error) {
    fatal(error);
    return;
  }

  if (timestamp - overlayDrawnAt > 200) {
    overlay.textContent = demo.overlay();
    overlayDrawnAt = timestamp;
  }
  requestAnimationFrame(frame);
}

requestAnimationFrame(frame);
