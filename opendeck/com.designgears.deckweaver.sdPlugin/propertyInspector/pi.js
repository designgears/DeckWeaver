// Settings panel shared by every action. A page only says which rows it has:
//
//   initInspector({ picker: "device", step: "key", meters: true })
//
//   picker      what the action controls: device, app, output, input, route, default, send, filter,
//               clip (save what was heard), sound (play one) or clips (a dial to choose them)
//   step        how its volume step works: dial (size only), key (up, down or mute), slider (which
//               of the two keys this is), or in dB, gain (a key) or gainDial
//   mix, swap, meters, showVolume   rows that are simply there or not

let page = {};
let websocket = null;
let uuid = null;
let settings = {};
let icons = [];

// What the plugin uses for a setting that was never stored.
const STEPS = {
  dial: { initial: 5, max: 20, unit: "%" },
  key: { initial: 5, max: 20, unit: "%" },
  slider: { initial: 5, max: 20, unit: "%" },
  gain: { initial: 3, max: 12, unit: " dB" },
  gainDial: { initial: 1, max: 12, unit: " dB" },
};
const DEFAULT_REPEAT_MS = 400;
const ICON_LIMIT = 120;
// Of the clip and sound actions, whose settings are together in `settings.sound`.
const SOUND_DEFAULTS = { seconds: 30, pick: "file", mode: "stop", gain_db: 0 };

function connectElgatoStreamDeckSocket(inPort, inUUID, inRegisterEvent, inInfo, inActionInfo) {
  uuid = inUUID;
  localize(inInfo);
  settings = JSON.parse(inActionInfo || "{}").payload?.settings || {};
  websocket = new WebSocket(`ws://127.0.0.1:${inPort}`);
  websocket.onopen = () => {
    websocket.send(JSON.stringify({ event: inRegisterEvent, uuid: inUUID }));
    websocket.send(JSON.stringify({ event: "getSettings", context: inUUID }));
  };
  websocket.onmessage = (evt) => {
    const message = JSON.parse(evt.data);
    if (message.event === "didReceiveSettings") {
      settings = message.payload?.settings || {};
      populateFromSettings();
    }
    if (message.event === "sendToPropertyInspector") {
      handlePluginMessage(message.payload || {});
    }
  };
}

const LOCALES = ["en_US", "de_DE", "es_ES", "fr_FR", "zh_CN"];

// Replaces the text of every [data-i18n] element with that key from the bundled locales/ files
// (shared with StreamController). The pages are written in English, so English needs no fetch,
// and any failure leaves the English text in place.
async function localize(inInfo) {
  let language = "";
  try {
    language = JSON.parse(inInfo || "{}").application?.language || "";
  } catch (_) {}
  language = language.replace("-", "_");
  const [lang] = language.split("_");
  const locale = LOCALES.find((code) => code === language) || LOCALES.find((code) => code.startsWith(`${lang}_`));
  if (!locale || locale === "en_US") return;
  try {
    const response = await fetch(`../locales/${locale}.json`);
    if (!response.ok) return;
    const strings = await response.json();
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const text = strings[el.dataset.i18n];
      if (text) el.textContent = text;
    });
  } catch (_) {}
}

function saveSettings(next) {
  settings = { ...settings, ...next };
  websocket?.send(JSON.stringify({ event: "setSettings", context: uuid, payload: settings }));
}

function saveSound(next) {
  saveSettings({ sound: { ...settings.sound, ...next } });
}

const sendToPlugin = (event) =>
  websocket?.send(JSON.stringify({ event: "sendToPlugin", context: uuid, payload: { event } }));

const glyph = (paths) =>
  `<svg class="glyph" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">${paths}</svg>`;

// From Lucide (https://lucide.dev, ISC licence), the same ones the keys show.
const SPEAKER =
  '<path fill="currentColor" d="M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"/>';
const GLYPHS = {
  up: glyph(`${SPEAKER}<path d="M15.5 12h7M19 8.5v7"/>`),
  down: glyph(`${SPEAKER}<path d="M15.5 12h7"/>`),
  mute: glyph(`${SPEAKER}<path d="m16 9 6 6M22 9l-6 6"/>`),
  louder: glyph('<path d="m17 11-5-5-5 5M17 18l-5-5-5 5"/>'),
  quieter: glyph('<path d="m7 6 5 5 5-5M7 13l5 5 5-5"/>'),
  gain: glyph('<path d="m12 14 4-4M3.34 19a10 10 0 1 1 17.32 0"/>'),
  noise: glyph('<path d="M2 10v3M6 6v11M10 3v18M14 8v7M18 5v13M22 10v3"/>'),
  bleep: glyph(
    '<path d="M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2zM14.5 8.5l-5 5M9.5 8.5l5 5"/>',
  ),
  power: glyph('<path d="M12 2v10M18.4 6.6a9 9 0 1 1-12.77.04"/>'),
  output: glyph(
    '<path d="M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"/>',
  ),
  input: glyph(
    '<path d="M12 19v3M19 10v2a7 7 0 0 1-14 0v-2"/><rect x="9" y="2" width="6" height="13" rx="3"/>',
  ),
  file: glyph('<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>'),
  folder: glyph(
    '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z"/>',
  ),
  scissors: glyph(
    '<circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M8.12 8.12 12 12M20 4 8.12 15.88M14.8 14.8 20 20"/>',
  ),
  refresh: glyph(
    '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8M21 3v5h-5M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16M8 16H3v5"/>',
  ),
};

// Rows. `key` names a string in the bundled locales/ files.
const label = (text, key) => `<span${key ? ` data-i18n="${key}"` : ""}>${text}</span>`;

const selectRow = (id, text, key, hint = "") => `
  <div class="field">
    <label class="label" for="${id}">${label(text, key)}</label>
    <select id="${id}"><option value="">Not available yet</option></select>
    ${hint && `<p class="hint">${hint}</p>`}
  </div>`;

const rangeRow = (id, text, key, { min, max, step }, hint = "") => `
  <div class="field">
    <div class="label-row">
      <label class="label" for="${id}">${label(text, key)}</label>
      <output id="${id}Value" for="${id}"></output>
    </div>
    <input id="${id}" type="range" min="${min}" max="${max}" step="${step}" />
    ${hint && `<p class="hint">${hint}</p>`}
  </div>`;

const switchRow = (id, text, key) => `
  <label class="switch-row" for="${id}">
    ${label(text, key)}
    <input id="${id}" type="checkbox" role="switch" />
  </label>`;

// Opens a dialog of the plugin's, and says what was chosen there.
const buttonRow = (id, text, key, icon) => `
  <div class="field" id="${id}Row">
    <span class="label" id="${id}Label">${label(text, key)}</span>
    <button type="button" class="picker-button" id="${id}" aria-labelledby="${id}Label ${id}Name">
      ${icon}<span class="picker-name" id="${id}Name"></span>
    </button>
  </div>`;

// One choice out of a few, as [value, text, glyph].
const choiceRow = (name, text, options) => `
  <fieldset class="field" id="${name}Row">
    <legend class="label">${text}</legend>
    <div class="choice" data-choice="${name}">
      ${options
        .map(
          ([value, optionText, icon = ""]) => `
        <label>
          <input type="radio" name="${name}" value="${value}" />
          <span class="choice-face">${icon}<span id="${name}-${value}">${optionText}</span></span>
        </label>`,
        )
        .join("")}
    </div>
  </fieldset>`;

const ICON_ROW = `
  <div class="field">
    <div class="label-row">
      <span class="label" id="iconLabel">Icon</span>
      <button type="button" id="clearIcon" class="link">Clear</button>
    </div>
    <div class="icon-picker" id="iconPicker">
      <button type="button" class="picker-button" id="iconTrigger" aria-labelledby="iconLabel iconName" aria-expanded="false">
        <span class="icon-preview" id="iconPreview" aria-hidden="true"></span>
        <span class="picker-name" id="iconName"></span>
      </button>
      <div class="icon-panel" id="iconPanel" hidden>
        <input type="search" id="iconSearch" placeholder="Search icons…" aria-label="Search icons" autocomplete="off" />
        <div class="icon-grid" id="iconGrid"></div>
        <p class="hint" id="iconHint"></p>
      </div>
    </div>
  </div>`;

const FILTERS = [
  ["gain", label("Gain", "ui.filter.gain"), GLYPHS.gain],
  ["noise", label("Noise", "ui.filter.noise"), GLYPHS.noise],
  ["bleep", label("Bleep", "ui.filter.bleep"), GLYPHS.bleep],
];

const PICKER_ROWS = {
  device: selectRow("device", "Device", "ui.device.title"),
  app: selectRow("app", "Application", "", "Apps are listed while they play sound."),
  output:
    selectRow("switchDevice", "Hardware output", "ui.output_device.title") +
    selectRow("physicalDevice", "Switch it to", "ui.physical_device.title"),
  input:
    selectRow("switchDevice", "Hardware input", "ui.input_device.title") +
    selectRow("physicalDevice", "Switch it to", "ui.physical_input_device.title"),
  route:
    selectRow("routeSource", "Source", "ui.route_source.title") +
    selectRow(
      "routeTarget",
      "Target",
      "ui.route_target.title",
      "Each press turns the route from this source into this target on or off.",
    ),
  default:
    choiceRow("defaultFor", label("System default", "ui.default_for.title"), [
      ["output", label("Output", "ui.default_for.output"), GLYPHS.output],
      ["input", label("Input", "ui.default_for.input"), GLYPHS.input],
    ]) +
    selectRow(
      "defaultDevice",
      "Device",
      "ui.device.title",
      label("Apps that don't have a device of their own use this one.", "ui.default_device.hint"),
    ),
  send:
    selectRow("app", "Application", "ui.app.title") +
    selectRow(
      "channel",
      "Channel",
      "ui.channel.title",
      label("PipeWeaver remembers it, so the app plays there next time too.", "ui.channel.hint"),
    ),
  filter: "",
  clip:
    selectRow(
      "soundSource",
      "Record",
      "ui.sound_source.title",
      label("It listens all the time, but keeps nothing until you press the key.", "ui.sound_source.hint"),
    ) +
    rangeRow("clipSeconds", "Length", "ui.clip_seconds.title", { min: 5, max: 120, step: 5 }),
  sound:
    choiceRow("pick", label("Play", "ui.sound_pick.title"), [
      ["file", label("A file", "ui.sound_pick.file")],
      ["newest", label("Newest clip", "ui.sound_pick.newest")],
      ["random", label("Random", "ui.sound_pick.random")],
    ]) +
    buttonRow("chooseFile", "File", "ui.sound_file.title", GLYPHS.file) +
    buttonRow("trimFile", "Part", "ui.sound_part.title", GLYPHS.scissors),
  clips: "",
};

const FOLDER_ROW = buttonRow("chooseFolder", "Folder", "ui.clip_folder.title", GLYPHS.folder);
const BOOST_ROW = rangeRow("boost", "Boost", "ui.sound_boost.title", { min: -30, max: 30, step: 1 });
const OUTPUT_ROW = selectRow("soundOutput", "Play into", "ui.sound_output.title");

// What the clip and sound actions do, as opposed to what with.
const SOUND_ROWS = {
  clip:
    choiceRow("trim", label("When pressed", "ui.pressed.title"), [
      ["save", label("Save", "ui.clip_trim.off")],
      ["trim", label("Trim first", "ui.clip_trim.on"), GLYPHS.scissors],
    ]) +
    FOLDER_ROW +
    BOOST_ROW,
  sound:
    `<div class="field">
      <label class="label" for="playMode">${label("When pressed", "ui.pressed.title")}</label>
      <select id="playMode">
        <option value="stop" data-i18n="ui.play_mode.stop">Play, or stop if it plays</option>
        <option value="restart" data-i18n="ui.play_mode.restart">Play from the start</option>
        <option value="overlap" data-i18n="ui.play_mode.overlap">Play on top of itself</option>
        <option value="loop" data-i18n="ui.play_mode.loop">Repeat until pressed again</option>
        <option value="hold" data-i18n="ui.play_mode.hold">Play while held</option>
      </select>
    </div>` +
    BOOST_ROW +
    OUTPUT_ROW,
  clips: BOOST_ROW + OUTPUT_ROW,
};

// A dial has nothing to do for a bleep, which is on while a key is held.
const filterRows = () =>
  selectRow("device", "Device", "ui.device.title") +
  choiceRow(
    "filter",
    label("Filter", "ui.filter.title"),
    page.step === "gainDial" ? FILTERS.slice(0, 2) : FILTERS,
  ) +
  `<p class="hint" id="bleepHint">${label("Plays a tone instead of the sound while you hold the key.", "ui.filter.bleep_hint")}</p>
  <p class="hint warning" id="filterWarning" hidden>${label("Filters need a newer version of PipeWeaver.", "ui.filter.unsupported")}</p>`;

const STEP_CHOICES = {
  key: choiceRow("direction", "When pressed", [
    ["up", "Up", GLYPHS.up],
    ["down", "Down", GLYPHS.down],
    ["mute", "Mute", GLYPHS.mute],
  ]),
  slider: choiceRow("direction", "This key is the", [
    ["up", "Top half"],
    ["down", "Bottom half"],
  ]),
  gain: choiceRow("direction", "When pressed", [
    ["up", "Up", GLYPHS.louder],
    ["down", "Down", GLYPHS.quieter],
    ["mute", label("On/off", "ui.gain.toggle"), GLYPHS.power],
  ]),
};
const isDial = () => page.step === "dial" || page.step === "gainDial";

function pageHtml() {
  const card = (...rows) => {
    const content = rows.filter(Boolean).join("");
    return content && `<section class="card">${content}</section>`;
  };
  const orientationRow = choiceRow("orientation", "Orientation", [
    ["vertical", "Vertical"],
    ["horizontal", "Horizontal"],
  ]);
  const mixRow = choiceRow("mix", "Mix", [
    ["A", "A"],
    ["B", "B"],
  ]);
  const stepRows =
    page.step &&
    `<div id="stepRows">
      ${rangeRow(
        "volumeStep",
        page.picker === "filter" ? "Step" : "Volume step",
        page.picker === "filter" ? "ui.filter_step.title" : "ui.volume_step.title",
        { min: 1, max: STEPS[page.step].max, step: 1 },
      )}
      ${
        isDial()
          ? ""
          : rangeRow(
              "holdRepeatMs",
              "Repeat while held",
              "",
              { min: 50, max: 1000, step: 50 },
              label("Time between steps while the key is held. Lower is faster.", "ui.hold_repeat.subtitle"),
            )
      }
    </div>`;
  return `
    <header>
      <p class="status" id="status" role="status">Connecting…</p>
      <button type="button" id="refresh" class="refresh">${GLYPHS.refresh}Refresh</button>
    </header>
    <main>
      ${card(
        page.picker === "filter" ? filterRows() : PICKER_ROWS[page.picker],
        page.mix && mixRow,
        (page.picker === "sound" || page.picker === "clips") && FOLDER_ROW,
      )}
      ${card(SOUND_ROWS[page.picker])}
      ${card(
        STEP_CHOICES[page.step],
        stepRows,
        page.swap &&
          switchRow(
            "swapPressAndTap",
            "Tap the strip to mute, press the dial to switch the mute target",
            "ui.swap_press_and_tap.title",
          ),
      )}
      ${card(
        // A slider has no room for an icon.
        page.step !== "slider" && ICON_ROW,
        page.step === "slider" && orientationRow,
        page.showVolume &&
          (page.picker === "filter"
            ? switchRow("showVolume", "Number", "ui.show_amount.title")
            : switchRow("showVolume", "Volume percentage", "ui.show_volume.title")),
        page.meters && switchRow("metersEnabled", "Level meter"),
      )}
    </main>`;
}

const byId = (id) => document.getElementById(id);

function onChange(id, handler) {
  byId(id)?.addEventListener("change", (event) => handler(event.target));
}

const choiceInputs = (name) => [...document.querySelectorAll(`input[name="${name}"]`)];
const getChoice = (name) => choiceInputs(name).find((input) => input.checked)?.value;

function setChoice(name, value) {
  for (const input of choiceInputs(name)) input.checked = input.value === value;
}

function onChoice(name, handler) {
  for (const input of choiceInputs(name)) input.addEventListener("change", () => handler(input.value));
}

// The value beside a range and the filled part of its track.
const RANGE_UNITS = { holdRepeatMs: " ms", clipSeconds: " s", boost: " dB" };
const rangeUnit = (id) => RANGE_UNITS[id] || STEPS[page.step].unit;

function showRange(input) {
  byId(`${input.id}Value`).textContent = `${input.value}${rangeUnit(input.id)}`;
  input.style.setProperty("--fill", (input.value - input.min) / (input.max - input.min));
}

function setRange(id, value) {
  const input = byId(id);
  if (!input) return;
  input.value = String(value);
  showRange(input);
}

function initInspector(options) {
  page = options;
  document.body.insertAdjacentHTML("beforeend", pageHtml());

  onChange("device", (select) => {
    saveSettings({
      device_id: select.value || null,
      device_type: select.selectedOptions[0]?.dataset.deviceType || null,
    });
    updateVisibility();
  });
  onChange("app", (select) => saveSettings({ device_id: select.value || null, device_type: "source" }));
  onChange("switchDevice", (select) => {
    saveSettings({ device_id: select.value || null, device_type: page.picker === "input" ? "source" : "target" });
  });
  onChange("physicalDevice", (select) => {
    const selected = select.selectedOptions[0];
    saveSettings({
      hardware_device_node_id: selected?.value ? Number(selected.value) : null,
      hardware_device_description: selected?.dataset.description || null,
      hardware_device_name: selected?.dataset.name || null,
    });
  });
  onChange("routeSource", (select) => saveSettings({ device_id: select.value || null, device_type: "source" }));
  onChange("routeTarget", (select) => saveSettings({ route_target_id: select.value || null }));

  onChange("channel", (select) => saveSettings({ route_target_id: select.value || null }));
  onChange("defaultDevice", (select) => {
    const option = select.selectedOptions[0];
    saveSettings({
      device_id: select.value || null,
      hardware_device_description: option?.dataset.description || null,
    });
  });
  onChoice("defaultFor", (value) => {
    saveSettings({ is_input: value === "input", device_id: null, hardware_device_description: null });
    fillDefaults();
  });
  onChoice("filter", (value) => {
    saveSettings({ filter: value });
    updateVisibility();
  });

  onChoice("mix", (value) => saveSettings({ source_mix: value }));
  onChoice("direction", saveStep);
  onChoice("orientation", (value) => {
    saveSettings({ orientation: value });
    updateVisibility();
  });
  onChange("volumeStep", saveStep);
  onChange("holdRepeatMs", (input) => saveSettings({ hold_repeat_ms: Number(input.value) }));
  for (const input of document.querySelectorAll('input[type="range"]')) {
    input.addEventListener("input", () => showRange(input));
  }
  onChange("metersEnabled", (input) => saveSettings({ meters_enabled: input.checked }));
  onChange("showVolume", (input) => saveSettings({ show_volume: input.checked }));
  onChange("swapPressAndTap", (input) => saveSettings({ swap_press_and_tap: input.checked }));

  if (page.picker in SOUND_ROWS) wireSound();

  // Asks the plugin to send the device or app list again.
  byId("refresh").addEventListener("click", () => {
    const events = { app: ["refreshApps"], send: ["refreshDevices", "refreshApps"] };
    const sound = page.picker in SOUND_ROWS && ["refreshSoundDevices"];
    (sound || events[page.picker] || ["refreshDevices"]).forEach(sendToPlugin);
  });
  if (byId("iconPicker")) wireIconPicker();
  populateFromSettings();
}

function wireSound() {
  onChange("soundSource", (select) => saveSound({ source: select.value || null }));
  onChange("soundOutput", (select) => saveSound({ output: select.value || null }));
  onChange("clipSeconds", (input) => saveSound({ seconds: Number(input.value) }));
  onChange("boost", (input) => saveSound({ gain_db: Number(input.value) }));
  onChange("playMode", (select) => saveSound({ mode: select.value }));
  onChoice("trim", (value) => saveSound({ trim: value === "trim" }));
  onChoice("pick", (value) => {
    saveSound({ pick: value });
    updateVisibility();
  });
  // The plugin opens the dialog and stores what is chosen, which arrives as new settings.
  for (const id of ["chooseFile", "chooseFolder", "trimFile"]) {
    byId(id)?.addEventListener("click", () => sendToPlugin(id));
  }
}

function populateSound() {
  const sound = { ...SOUND_DEFAULTS, ...settings.sound };
  setRange("clipSeconds", sound.seconds);
  setRange("boost", sound.gain_db);
  setChoice("trim", sound.trim ? "trim" : "save");
  setChoice("pick", sound.pick);
  if (byId("playMode")) byId("playMode").value = sound.mode;
  const name = (id, text) => {
    if (byId(id)) byId(`${id}Name`).textContent = text;
  };
  name("chooseFile", sound.file?.split("/").pop() || "Choose a file…");
  name("chooseFolder", sound.folder?.replace(/^\/home\/[^/]+(?=\/|$)/, "~") || "~/clips");
  const time = (seconds) => `${Math.floor(seconds / 60)}:${(seconds % 60).toFixed(1).padStart(4, "0")}`;
  const { start, end } = sound;
  const part = `${time(start || 0)} – ${end == null ? "end" : time(end)}`;
  name("trimFile", start == null && end == null ? "All of it" : part);
  fillSoundDevices();
}

// The plugin stores direction and size as one signed step, in which 0 stands for mute.
function saveStep() {
  const size = Number(byId("volumeStep").value);
  const step = { mute: 0, down: -size }[getChoice("direction")] ?? size;
  saveSettings({ volume_step: step });
  updateVisibility();
}

function populateFromSettings() {
  const initial = STEPS[page.step]?.initial;
  const step = settings.volume_step ?? initial;
  if ((page.step === "key" || page.step === "gain") && step === 0) {
    setChoice("direction", "mute");
  } else {
    setChoice("direction", step < 0 ? "down" : "up");
  }
  // Only a key can be a mute key. Anywhere else the plugin reads 0 as the default too.
  setRange("volumeStep", Math.abs(step) || initial);
  setRange("holdRepeatMs", settings.hold_repeat_ms ?? DEFAULT_REPEAT_MS);
  setChoice("defaultFor", settings.is_input ? "input" : "output");
  setChoice("filter", settings.filter || "gain");
  setChoice("mix", settings.source_mix === "B" ? "B" : "A");
  setChoice("orientation", settings.orientation === "horizontal" ? "horizontal" : "vertical");
  const check = (id, checked) => {
    if (byId(id)) byId(id).checked = checked;
  };
  check("metersEnabled", settings.meters_enabled !== false);
  check("showVolume", settings.show_volume !== false);
  check("swapPressAndTap", settings.swap_press_and_tap === true);
  if (page.picker in SOUND_ROWS) populateSound();
  updateVisibility();
  if (byId("iconPicker")) showSelectedIcon();
}

// Rows that mean nothing for the current choice.
function updateVisibility() {
  // A target has no mix of its own to pick.
  if (byId("mixRow")) byId("mixRow").hidden = settings.device_type === "target";
  if (byId("stepRows")) byId("stepRows").hidden = getChoice("direction") === "mute";
  if (page.picker === "filter" && page.step === "gain") {
    // The other two filters are only on or off.
    const isGain = getChoice("filter") === "gain";
    byId("directionRow").hidden = !isGain;
    byId("directionRow").closest(".card").hidden = !isGain;
  }
  if (byId("bleepHint")) byId("bleepHint").hidden = getChoice("filter") !== "bleep";
  if (page.picker === "sound") {
    const isFile = getChoice("pick") === "file";
    byId("chooseFileRow").hidden = !isFile;
    byId("trimFileRow").hidden = !isFile || !settings.sound?.file;
    byId("chooseFolderRow").hidden = isFile;
  }
  if (page.step === "slider") {
    const horizontal = getChoice("orientation") === "horizontal";
    byId("direction-up").textContent = horizontal ? "Right half" : "Top half";
    byId("direction-down").textContent = horizontal ? "Left half" : "Bottom half";
  }
}

function setStatus(text, state) {
  byId("status").textContent = text;
  byId("status").dataset.state = state;
}

function handlePluginMessage(payload) {
  if (payload.event === "apps") {
    handleApps(payload);
  } else if (payload.event === "devices") {
    handleDevices(payload);
  } else if (payload.event === "soundDevices") {
    devices = payload;
    if (payload.available) setStatus("Connected to the sound server", "ok");
    else setStatus("No sound server available", "error");
    fillSoundDevices();
  }
}

function addOption(parent, value, text, selected = false) {
  const option = document.createElement("option");
  option.value = value;
  option.textContent = text;
  option.selected = selected;
  parent.appendChild(option);
  return option;
}

// Empty a picker down to its "nothing selected" entry.
function resetSelect(select, placeholder) {
  select.replaceChildren();
  addOption(select, "", placeholder);
}

// PipeWeaver devices, with the id shown only where the name alone does not tell two apart.
function addDevices(parent, devices, selectedId) {
  for (const device of devices) {
    const unique = devices.filter((other) => other.name === device.name).length === 1;
    const name = unique ? device.name : `${device.name} (${device.id})`;
    const option = addOption(parent, device.id, name, device.id === selectedId);
    option.dataset.deviceType = device.device_type === "Source" ? "source" : "target";
  }
}

function fillDevices(id, devices, selectedId) {
  resetSelect(byId(id), "Select a device…");
  addDevices(byId(id), devices, selectedId);
}

// The last list the plugin sent, for pages that show another part of it when a choice changes.
let devices = {};

// PipeWeaver's channels can be the default output, and its mixes the default input. Hardware is
// saved by name, because PipeWeaver gives it a new id every time it appears.
function fillDefaults() {
  const { sources = [], targets = [], inputHardware = [], outputHardware = [] } = devices;
  const isInput = settings.is_input === true;
  const select = byId("defaultDevice");
  resetSelect(select, "Select a device…");
  const group = (title) => {
    const element = document.createElement("optgroup");
    element.label = title;
    select.appendChild(element);
    return element;
  };
  const channels = (isInput ? targets : sources).filter((device) => !device.is_physical);
  if (channels.length) addDevices(group("PipeWeaver"), channels, settings.device_id);
  const hardware = isInput ? inputHardware : outputHardware;
  const hardwareGroup = group("Hardware");
  for (const device of hardware) {
    const id = `hw:${device.name || device.description || ""}`;
    const name = device.description || device.name;
    addOption(hardwareGroup, id, name, id === settings.device_id).dataset.description = name || "";
  }
  // One that is unplugged stays selected.
  if (settings.device_id?.startsWith("hw:") && select.value !== settings.device_id) {
    const name = settings.hardware_device_description || settings.device_id.slice(3);
    addOption(hardwareGroup, settings.device_id, `${name} · not connected`, true).dataset.description = name;
  }
}

function handleDevices(payload) {
  const { available, sources = [], targets = [], inputHardware = [], outputHardware = [] } = payload;
  devices = payload;
  if (!available) {
    setStatus("PipeWeaver is not running on localhost:14565", "error");
    return;
  }
  setStatus("Connected to PipeWeaver", "ok");

  if (byId("filterWarning")) byId("filterWarning").hidden = payload.filtersSupported !== false;

  if (page.picker === "default") {
    fillDefaults();
  } else if (page.picker === "send") {
    const channels = sources.filter((device) => !device.is_physical);
    resetSelect(byId("channel"), "Select a channel…");
    addDevices(byId("channel"), channels, settings.route_target_id);
  } else if (page.picker === "device" || page.picker === "filter") {
    const select = byId("device");
    resetSelect(select, "Select a device…");
    for (const [title, type, devices] of [
      ["Sources", "source", sources],
      ["Targets", "target", targets],
    ]) {
      if (!devices.length) continue;
      const group = document.createElement("optgroup");
      group.label = title;
      select.appendChild(group);
      const isType = !settings.device_type || settings.device_type === type;
      addDevices(group, devices, isType ? settings.device_id : null);
    }
  } else if (page.picker === "route") {
    fillDevices("routeSource", sources, settings.device_id);
    fillDevices("routeTarget", targets, settings.route_target_id);
  } else {
    const isInput = page.picker === "input";
    fillDevices("switchDevice", isInput ? sources : targets, settings.device_id);
    fillHardware(isInput ? inputHardware : outputHardware);
  }
}

function fillSoundDevices() {
  const { sources = [], outputs = [] } = devices;
  const fill = (id, first, groups, saved) => {
    const select = byId(id);
    if (!select) return;
    resetSelect(select, first);
    for (const [title, list] of groups) {
      if (!list.length) continue;
      const group = document.createElement("optgroup");
      group.label = title;
      select.appendChild(group);
      for (const device of list) addOption(group, device.id, device.name, device.id === saved);
    }
    // One that is gone stays selected.
    if (saved && select.value !== saved) addOption(select, saved, `${saved} · not connected`, true);
  };
  const microphones = sources.filter((device) => !device.isMonitor);
  const monitors = sources.filter((device) => device.isMonitor);
  const sound = settings.sound || {};
  const recorded = [
    ["What plays into", monitors],
    ["Inputs", microphones],
  ];
  fill("soundSource", "Everything you hear", recorded, sound.source);
  fill("soundOutput", "Default output", [["Outputs", outputs]], sound.output);
}

function fillHardware(hardware) {
  const select = byId("physicalDevice");
  resetSelect(select, "Select a physical device…");
  // Node ids change across reboots and replugs, so the description identifies the saved device, and
  // its name, or before that was saved its id, decides between two that share it.
  const {
    hardware_device_description: description,
    hardware_device_name: savedName,
    hardware_device_node_id: nodeId,
  } = settings;
  const candidates = description
    ? hardware.filter((device) => device.description === description)
    : hardware.filter((device) => device.node_id === nodeId);
  const saved =
    candidates.find((device) => savedName && device.name === savedName) ||
    candidates.find((device) => device.node_id === nodeId) ||
    candidates[0];
  for (const device of hardware) {
    const name = device.description || device.name || `Node ${device.node_id}`;
    const option = addOption(select, String(device.node_id ?? ""), name, device === saved);
    option.dataset.description = device.description || "";
    option.dataset.name = device.name || "";
  }
}

function handleApps(payload) {
  if (!payload.available) {
    setStatus("No sound server available", "error");
    return;
  }
  const apps = payload.apps || [];
  const count = apps.length === 1 ? "1 app is" : `${apps.length || "No"} apps are`;
  // Where the app goes to a channel, whether PipeWeaver is there matters more.
  if (page.picker !== "send") setStatus(`${count} playing sound`, apps.length ? "ok" : "idle");

  const select = byId("app");
  if (!select) return;
  resetSelect(select, "Select an application…");

  // Offered only where the compositor can actually report focus, so it can't be selected on a
  // desktop where it would silently never resolve.
  if (payload.focusAvailable && payload.focusId) {
    const now = payload.focusedApp ? ` (now ${payload.focusedApp})` : "";
    // What a send key uses until an app is chosen.
    const chosen = settings.device_id || (page.picker === "send" ? payload.focusId : null);
    addOption(select, payload.focusId, `Focused application${now}`, payload.focusId === chosen);
  }

  for (const app of apps) {
    const parts = [app.name, app.muted ? "muted" : `${app.volume}%`, app.routedTo];
    addOption(select, app.id, parts.filter(Boolean).join(" · "), app.id === settings.device_id);
  }

  // Apps only appear here while they hold a stream, so a configured app that is closed (or just
  // silent) would otherwise drop out of the list and reset the binding to "none" the next time
  // this panel opened. Keep it selectable and say why it looks inert.
  if (
    settings.device_id &&
    settings.device_id !== payload.focusId &&
    !apps.some((app) => app.id === settings.device_id)
  ) {
    addOption(select, settings.device_id, `${appNameFromId(settings.device_id)} · not playing`, true);
  }
}

// Device ids are "app:<key>", and the key is the process binary, which is a reasonable label to
// fall back on when the app is not running to tell us its display name.
function appNameFromId(deviceId) {
  return String(deviceId).replace(/^app:/, "") || deviceId;
}

// Icon picker

function wireIconPicker() {
  loadIcons();
  byId("iconTrigger").addEventListener("click", () => toggleIconPanel(byId("iconPanel").hidden));
  byId("iconSearch").addEventListener("input", renderIconGrid);
  byId("iconPicker").addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      toggleIconPanel(false);
      byId("iconTrigger").focus();
    } else if (event.key === "Enter" && event.target.id === "iconSearch") {
      byId("iconGrid").querySelector("button")?.click();
    }
  });
  byId("clearIcon").addEventListener("click", () => selectIcon(null));
  document.addEventListener("mousedown", (event) => {
    if (!byId("iconPicker").contains(event.target)) toggleIconPanel(false);
  });
}

async function loadIcons() {
  try {
    const response = await fetch("fontawesome-icons.json");
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    icons = await response.json();
    showSelectedIcon();
    if (!byId("iconPanel").hidden) renderIconGrid();
  } catch (error) {
    setStatus(`Failed to load Font Awesome icons: ${error.message}`, "error");
  }
}

function toggleIconPanel(open) {
  const panel = byId("iconPanel");
  if (panel.hidden === !open) return;
  panel.hidden = !open;
  byId("iconTrigger").setAttribute("aria-expanded", String(open));
  if (!open) return;
  byId("iconSearch").value = "";
  renderIconGrid();
  byId("iconSearch").focus({ preventScroll: true });
  panel.scrollIntoView({ block: "nearest" });
}

function selectIcon(slug) {
  saveSettings({ icon_fa: slug, icon_path: null });
  showSelectedIcon();
  toggleIconPanel(false);
}

function showSelectedIcon() {
  const slug = settings.icon_fa;
  const icon = icons.find((candidate) => candidate.slug === slug);
  byId("iconPreview").innerHTML = icon?.svg || "";
  byId("iconPreview").hidden = !icon?.svg;
  byId("iconName").textContent = slug
    ? icon?.label || slug.split("/").pop().replace(/-/g, " ")
    : "Choose an icon…";
  byId("clearIcon").hidden = !slug;
}

function renderIconGrid() {
  const query = byId("iconSearch").value.trim().toLowerCase();
  const matches = icons.filter((icon) => `${icon.label} ${icon.slug}`.toLowerCase().includes(query));
  const shown = matches.slice(0, ICON_LIMIT);
  byId("iconGrid").replaceChildren(
    ...shown.map((icon) => {
      const button = document.createElement("button");
      button.type = "button";
      button.title = icon.label;
      button.setAttribute("aria-label", icon.label);
      button.setAttribute("aria-pressed", String(icon.slug === settings.icon_fa));
      button.innerHTML = icon.svg;
      button.addEventListener("click", () => selectIcon(icon.slug));
      return button;
    }),
  );
  byId("iconHint").textContent = !matches.length
    ? "No matching icons"
    : matches.length > shown.length
      ? `Showing ${shown.length} of ${matches.length}. Type to narrow it down.`
      : "";
}
