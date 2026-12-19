import { KEY_GROUPS, MODS, keyName } from "./keys.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const appWindow = window.__TAURI__.window.getCurrentWindow();

const $ = (id) => document.getElementById(id);
const h = (tag, props = {}, ...children) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...children.flat().filter((c) => c != null));
  return el;
};

let config;
let macroId = null;

// ---------- persistence ----------
let saveTimer;
function save() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => invoke("save_config", { config }).catch((e) => toast(e, true)), 250);
}

function toast(msg, error = false) {
  const t = $("toast");
  t.textContent = msg;
  t.className = `toast show${error ? " error" : ""}`;
  clearTimeout(t.timer);
  t.timer = setTimeout(() => (t.className = "toast"), 2600);
}

// ---------- glass menu (replaces native <select>) ----------
let openMenu = null;
function closeMenu() {
  openMenu?.remove();
  openMenu = null;
}
document.addEventListener("mousedown", (e) => openMenu && !openMenu.contains(e.target) && !openMenu.anchor.contains(e.target) && closeMenu(), true);
window.addEventListener("keydown", (e) => e.key === "Escape" && closeMenu());
window.addEventListener("blur", closeMenu);
document.addEventListener("scroll", (e) => openMenu && !openMenu.contains(e.target) && closeMenu(), true);

/**
 * Popover under `anchor`. items: {value, label, sub?, icon?, group?, cls?}.
 * `search` adds a filter box; Enter picks the first match, or calls `onEnter(text)` if nothing matches.
 */
function popup(anchor, items, onPick, { search = false, onEnter = null, placeholder = "Search…" } = {}) {
  closeMenu();
  const pick = (v) => { closeMenu(); onPick(v); };
  const list = h("div", { className: "menu-list" });
  const draw = (q = "") => {
    q = q.trim().toLowerCase();
    const out = [];
    let group;
    for (const it of items) {
      if (q && !`${it.label} ${it.sub ?? ""}`.toLowerCase().includes(q)) continue;
      if (it.group && it.group !== group) {
        group = it.group;
        out.push(h("div", { className: "menu-group", textContent: group }));
      }
      out.push(h("button", { className: `menu-item ${it.cls ?? ""}`, onclick: () => pick(it.value) },
        "icon" in it ? (it.icon ? h("img", { src: it.icon }) : h("span", { className: "noicon" })) : null,
        h("span", { className: "menu-label" }, it.label, it.sub ? h("small", { textContent: it.sub }) : null)));
    }
    if (!out.length) out.push(h("div", { className: "menu-empty", textContent: onEnter && q ? `Press Enter to add “${q}”` : "Nothing found" }));
    list.replaceChildren(...out);
  };
  const menu = h("div", { className: "menu glass" });
  if (search) {
    const input = h("input", { className: "menu-search", placeholder, spellcheck: false });
    input.oninput = () => draw(input.value);
    input.onkeydown = (e) => {
      if (e.key !== "Enter") return;
      const first = list.querySelector(".menu-item");
      if (first) first.click();
      else if (onEnter && input.value.trim()) { closeMenu(); onEnter(input.value.trim()); }
    };
    menu.append(input);
    queueMicrotask(() => input.focus());
  }
  menu.append(list);
  draw();

  const r = anchor.getBoundingClientRect();
  const below = innerHeight - r.bottom - 12;
  const up = below < 220 && r.top > below;
  Object.assign(menu.style, {
    left: `${Math.min(r.left, innerWidth - Math.max(r.width, 260) - 8)}px`,
    minWidth: `${Math.max(r.width, 260)}px`,
    maxHeight: `${Math.min(360, up ? r.top - 12 : below)}px`,
    ...(up ? { bottom: `${innerHeight - r.top + 6}px` } : { top: `${r.bottom + 6}px` }),
  });
  document.body.append(menu);
  openMenu = menu;
  menu.anchor = anchor;
  menu.querySelector(".sel")?.scrollIntoView({ block: "center" });
}

/** Segmented pill toggle. */
function pills(items, value, onPick) {
  return h("div", { className: "pills" }, items.map((i) =>
    h("button", { className: i.value === value ? "on" : "", textContent: i.label, onclick: () => onPick(i.value) })));
}

/** Button that shows the current choice and opens a glass menu. */
function dropdown(items, value, onPick, opts = {}) {
  const cur = items.find((i) => i.value === value);
  const btn = h("button", { className: "dd" },
    cur?.icon ? h("img", { src: cur.icon }) : null,
    h("span", { className: "dd-label", textContent: cur?.label ?? opts.empty ?? "Choose…" }),
    h("span", { className: "chev", textContent: "\uE70D" }));
  btn.onclick = () => openMenu?.anchor === btn ? closeMenu() : popup(btn, items.map((i) => ({ ...i, cls: `${i.cls ?? ""}${i.value === value ? " sel" : ""}` })), onPick, opts);
  return btn;
}

// ---------- pedals tab ----------
function modeOf(p) {
  const n = p.apps.length;
  if (p.global && n) return [`GLOBAL + ${n} APP${n > 1 ? "S" : ""}`, "mixed"];
  if (p.global) return ["GLOBAL", "global"];
  if (n) return [`APPS ONLY · ${n}`, "apps"];
  return ["UNASSIGNED", "none"];
}

function rerender() {
  save();
  renderCards();
  renderMacros();
}

function renderCards() {
  $("pedal-cards").replaceChildren(...config.pedals.map(pedalCard));
}

const exeName = (t) => { t = t.toLowerCase(); return t.includes(".") ? t : `${t}.exe`; };

function pedalCard(p, i) {
  const [mode, modeClass] = modeOf(p);

  const rows = p.apps.map((row, r) => {
    const el = h("div", { className: "app-row" },
      h("div", { className: "app-row-head" },
        row.icon ? h("img", { className: "app-icon", src: row.icon }) : h("span", { className: "app-icon noicon" }),
        h("span", { className: "exe", textContent: row.exe }),
        h("button", { className: "x", textContent: "✕", title: "Remove", onclick: () => { p.apps.splice(r, 1); rerender(); } })),
      actionEditor(row.action, (a) => { row.action = a; rerender(); }, null));
    el.dataset.exe = row.exe;
    return el;
  });

  const addApp = (exe, icon) => {
    if (!p.apps.some((a) => a.exe === exe)) p.apps.push({ exe, icon, action: { type: "key", vk: 0x7c, mods: 0 } });
    rerender();
  };
  const add = h("button", { className: "btn add", textContent: "+ Add app" });
  add.onclick = async () => {
    if (openMenu?.anchor === add) return closeMenu();
    const used = new Set(p.apps.map((a) => a.exe));
    const apps = (await invoke("list_apps")).filter((a) => !used.has(a.exe));
    popup(add, apps.map((a) => ({ value: a, label: a.title, sub: a.exe, icon: a.icon })),
      (a) => addApp(a.exe, a.icon),
      { search: true, placeholder: "Search open apps, or type an exe name", onEnter: (t) => addApp(exeName(t), null) });
  };

  return h("div", { className: "glass card", id: `card-${i}` },
    h("div", { className: "card-head" },
      h("div", { className: "pedal-no", textContent: i + 1 }),
      h("div", {}, h("div", { className: "label", textContent: `PEDAL ${i + 1}` }),
        h("div", { className: `badge ${modeClass}`, textContent: mode })),
      h("div", { className: "led", title: "Lights up while you press this pedal" })),
    h("h4", { textContent: "Everywhere" }),
    actionEditor(p.global, (a) => { p.global = a; rerender(); }, "Nothing"),
    h("h4", { textContent: "Per app" }),
    rows,
    add);
}

/** Type picker + editor. `emptyLabel` null = action required (app rows), which also offers "Block". */
function actionEditor(action, set, emptyLabel) {
  const types = [
    ...(emptyLabel ? [{ value: "", label: emptyLabel }] : []),
    { value: "key", label: "Key" },
    { value: "macro", label: "Macro" },
    { value: "run", label: "Run" },
    ...(emptyLabel ? [] : [{ value: "nothing", label: "Block" }]),
  ];
  const type = pills(types, action?.type ?? "", (t) => {
    if (t === (action?.type ?? "")) return;
    if (!t) set(null);
    else if (t === "nothing") set({ type: "nothing" });
    else if (t === "key") set({ type: "key", vk: 0x7c, mods: 0 });
    else if (t === "run") set({ type: "run", path: "", args: "" });
    else set({ type: "macro", id: config.macros[0]?.id ?? "" });
  });
  let body = null;
  if (action?.type === "key") body = keyEditor(action, set);
  if (action?.type === "macro") body = macroPicker(action, set);
  if (action?.type === "run") body = runEditor(action, set);
  return h("div", { className: "editor" }, type, body);
}

const KEY_ITEMS = [
  { value: 0, label: "None" },
  ...KEY_GROUPS.flatMap(([group, keys]) => keys.map(([vk, name]) => ({ value: vk, label: name, group }))),
];

function keyEditor(action, set) {
  const mods = h("div", { className: "mods" }, MODS.map(([bit, name]) =>
    h("button", {
      className: `mod${action.mods & bit ? " on" : ""}`, textContent: name,
      onclick: () => set({ ...action, mods: action.mods ^ bit }),
    })));
  const key = dropdown(KEY_ITEMS, action.vk, (vk) => set({ ...action, vk }),
    { search: true, placeholder: "Search keys (e.g. F13, Enter, Volume)", empty: keyName(action.vk) });

  const capture = h("button", { className: "btn ghost", textContent: "Capture" });
  capture.onclick = () => {
    capture.textContent = "Press…";
    capture.classList.add("armed");
    const onKey = (e) => {
      e.preventDefault();
      window.removeEventListener("keydown", onKey, true);
      const lr = { 16: e.location === 2 ? 0xa1 : 0xa0, 17: e.location === 2 ? 0xa3 : 0xa2, 18: e.location === 2 ? 0xa5 : 0xa4 };
      set({ ...action, vk: lr[e.keyCode] ?? e.keyCode });
    };
    window.addEventListener("keydown", onKey, true);
  };
  const press = pills([
    { value: "tap", label: "Tap" },
    { value: "hold", label: "Hold" },
    { value: "toggle", label: "Toggle" },
  ], action.press ?? "hold", (p) => set({ ...action, press: p }));
  press.classList.add("small");
  press.title = "Tap: one press · Hold: down while your foot is · Toggle: press to hold, press again to release";
  const holding = (action.press ?? "hold") === "hold";
  const repeat = holding ? h("button", {
    className: `mod repeat${action.repeat ? " on" : ""}`, textContent: "↻ Repeat",
    title: "Repeat the key while held, using your Windows keyboard repeat delay and rate",
    onclick: () => set({ ...action, repeat: !action.repeat }),
  }) : null;
  return h("div", { className: "editor" }, mods, h("div", { className: "row" }, key, capture), h("div", { className: "row" }, press, repeat));
}

/** Program, file, folder or URL to open, plus optional arguments. Typing saves without redrawing. */
function runEditor(action, set) {
  const field = (key, placeholder) => {
    const input = h("input", { value: action[key] ?? "", placeholder, spellcheck: false });
    input.oninput = () => { action[key] = input.value; save(); };
    return input;
  };
  const path = field("path", "Program, file or URL");
  const browse = h("button", { className: "btn ghost", textContent: "Browse…" });
  browse.onclick = async () => {
    const file = await invoke("pick_file");
    if (file) set({ ...action, path: file });
  };
  return h("div", { className: "editor" }, h("div", { className: "row" }, path, browse), field("args", "Arguments (optional)"));
}

function macroPicker(action, set) {
  const record = () => recordMacro(null, (m) => set({ ...action, id: m.id }));
  if (!config.macros.length) return h("button", { className: "btn rec-btn", textContent: "● Record a macro", onclick: record });
  const items = [
    ...config.macros.map((m) => ({ value: m.id, label: m.name, sub: stepCount(m) })),
    { value: "\0record", label: "● Record new macro…", cls: "rec-item" },
  ];
  return dropdown(items, action.id, (id) => (id === "\0record" ? record() : set({ ...action, id })));
}

/** state: "on" (key held down), "off", or "flash" (tap, macro, block). */
listen("pedal", ({ payload: [i, state, exe] }) => {
  const card = $(`card-${i}`);
  if (!card) return;
  const on = state !== "off";
  card.classList.toggle("pressed", on);
  for (const r of card.querySelectorAll(".app-row")) r.classList.toggle("hit", on && r.dataset.exe === exe);
  clearTimeout(card.flash);
  if (state === "flash") {
    card.flash = setTimeout(() => {
      card.classList.remove("pressed");
      for (const r of card.querySelectorAll(".app-row.hit")) r.classList.remove("hit");
    }, 180);
  }
});

// ---------- recording window (used from both tabs) ----------
/**
 * Record into `target` (re-record) or a new macro; `onSaved(macro)` runs after saving.
 * Recording appends to the list; clicking into the list pauses it so steps can be edited.
 */
async function recordMacro(target, onSaved) {
  closeMenu();
  document.activeElement?.blur();
  const modal = $("rec-modal");
  const list = $("rec-steps");
  let steps = target ? structuredClone(target.steps) : [];
  let live = []; // steps of the running take, from the backend
  let poll = null; // set while recording

  const draw = () => renderSteps(list, [...steps, ...live], async (i) => {
    await pause();
    steps.splice(i, 1);
    draw();
  });
  const ui = () => {
    const rec = !!poll;
    modal.className = rec ? "modal live" : "modal";
    $("rec-toggle").textContent = rec ? "■ Stop" : steps.length ? "● Record more" : "● Record";
    $("rec-toggle").classList.toggle("live", rec);
    $("rec-name").disabled = rec;
  };
  const start = async () => {
    await invoke("start_recording");
    live = [];
    poll = setInterval(async () => {
      const now = await invoke("recorded_steps");
      if (poll && JSON.stringify(now) !== JSON.stringify(live)) { live = now; draw(); }
    }, 80);
    ui();
    draw();
  };
  /** Stop recording; `keep` false throws the take away. */
  const pause = async (keep = true) => {
    if (!poll) return;
    clearInterval(poll);
    poll = null;
    const final = await invoke("stop_recording");
    const same = JSON.stringify(final) === JSON.stringify(live);
    if (keep) steps.push(...(same ? live : final)); // same objects = the rows on screen stay valid
    live = [];
    if (!keep || !same) draw();
    ui();
  };
  const close = async () => {
    await pause(false);
    modal.className = "modal hidden";
    window.removeEventListener("keydown", onEsc, true);
  };
  const onEsc = (e) => e.key === "Escape" && !poll && close(); // while recording, Esc is recorded
  window.addEventListener("keydown", onEsc, true);

  list.onmousedown = () => pause();
  $("rec-toggle").onclick = () => (poll ? pause() : start());
  $("rec-retake").onclick = async () => { await pause(false); steps = []; start(); };
  $("rec-cancel").onclick = () => (poll ? pause(false) : close());
  const save = async () => {
    await pause();
    const m = target ?? { id: crypto.randomUUID() };
    Object.assign(m, { name: $("rec-name").value.trim() || "Macro", steps });
    if (!target) config.macros.push(m);
    await close();
    onSaved?.(m);
    rerender();
  };
  $("rec-save").onclick = save;
  $("rec-name").onkeydown = (e) => e.key === "Enter" && save();
  $("rec-name").value = target?.name ?? `Macro ${config.macros.length + 1}`;
  await start();
}

/** One row per step: `Ctrl + 1 + 2` = held together, `Ctrl + 1 then 2` = Ctrl held while tapping 1 and 2. */
function renderSteps(container, steps, onDelete) {
  const sep = (t) => h("span", { className: "plus", textContent: t });
  const caps = (s) => {
    const out = [];
    for (const vk of s.hold) out.push(h("kbd", { textContent: keyName(vk) }), sep("+"));
    s.taps.forEach((vk, k) => { out.push(k ? sep("then") : null, h("kbd", { textContent: keyName(vk) })); });
    if (!s.taps.length) out.pop();
    return out;
  };
  container.replaceChildren(...steps.map((s, i) => {
    let wait = null;
    if (i) {
      const delay = h("input", { type: "number", min: 0, value: s.delay, className: "num", disabled: !onDelete });
      delay.onchange = () => { s.delay = Math.max(0, Number(delay.value) || 0); save(); };
      wait = h("span", { className: "wait" }, "after ", delay, " ms");
    }
    return h("li", { className: "step" },
      h("span", { className: "idx", textContent: i + 1 }),
      h("span", { className: "keys" }, caps(s)),
      wait,
      onDelete ? h("button", { className: "x", textContent: "✕", title: "Remove", onclick: () => onDelete(i) }) : null);
  }));
  if (!steps.length) container.append(h("li", { className: "hint", textContent: "Waiting for keys…" }));
  container.lastElementChild?.scrollIntoView({ block: "nearest" });
}

// ---------- macros tab ----------
function stepCount(m) { return `${m.steps.length} step${m.steps.length === 1 ? "" : "s"}`; }

function renderMacros() {
  if (!config.macros.some((m) => m.id === macroId)) macroId = config.macros[0]?.id ?? null;
  $("macro-list").replaceChildren(...config.macros.map((m) =>
    h("li", { className: `item${m.id === macroId ? " active" : ""}`, role: "button", tabIndex: 0,
      onclick: () => { macroId = m.id; renderMacros(); },
      onkeydown: (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); macroId = m.id; renderMacros(); } } },
      h("span", { className: "name", textContent: m.name }),
      h("span", { className: "sub", textContent: stepCount(m) }))));
  const m = config.macros.find((x) => x.id === macroId);
  $("macro-editor").classList.toggle("hidden", !m);
  $("macro-empty").classList.toggle("hidden", !!m);
  if (!m) return;
  if (document.activeElement !== $("macro-name")) $("macro-name").value = m.name;
  renderSteps($("steps"), m.steps, (i) => { m.steps.splice(i, 1); save(); renderMacros(); });
}

$("btn-new-macro").onclick = () => recordMacro(null, (m) => (macroId = m.id));
$("btn-record").onclick = () => recordMacro(config.macros.find((x) => x.id === macroId));
$("macro-name").oninput = () => {
  config.macros.find((m) => m.id === macroId).name = $("macro-name").value;
  save();
  renderMacros();
};
$("btn-delete-macro").onclick = () => {
  const i = config.macros.findIndex((m) => m.id === macroId);
  config.macros.splice(i, 1);
  macroId = (config.macros[i] ?? config.macros[i - 1])?.id ?? null; // next, else previous
  rerender();
};
$("btn-fixed-delay").onclick = () => {
  const ms = Math.max(0, Number($("fixed-delay").value) || 0);
  config.macros.find((m) => m.id === macroId).steps.forEach((s, i) => { s.delay = i ? ms : 0; });
  save();
  renderMacros();
};

// ---------- device ----------
/** Title-bar chip. Reading the status also makes the app listen for the keys the pedal sends. */
async function refreshDevice() {
  const chip = $("device-chip");
  try {
    const s = await invoke("pedal_status");
    const version = s.firmware.match(/_V([\d.]+)$/)?.[1];
    chip.replaceChildren("CONNECTED", version ? h("span", { className: "fw", textContent: `FW ${version}` }) : "");
    chip.className = "chip ok";
    chip.title = `${s.firmware}\n${s.slots.map((t, i) => `Pedal ${i + 1}: ${t}`).join("\n")}`;
  } catch {
    chip.textContent = "NOT CONNECTED";
    chip.className = "chip bad";
    chip.title = "Plug in the foot pedal";
  }
}

// ---------- shell ----------
for (const tab of document.querySelectorAll(".tab")) {
  tab.onclick = () => {
    for (const t of document.querySelectorAll(".tab")) t.classList.toggle("active", t === tab);
    for (const v of document.querySelectorAll(".view")) v.classList.toggle("active", v.id === `tab-${tab.dataset.tab}`);
    if (tab.dataset.tab === "pedals") renderCards();
  };
}
$("btn-min").onclick = () => appWindow.minimize();
$("btn-close").onclick = () => appWindow.hide();

(async () => {
  config = await invoke("get_config");
  renderCards();
  renderMacros();
  refreshDevice();
  setInterval(refreshDevice, 3000);
})();
