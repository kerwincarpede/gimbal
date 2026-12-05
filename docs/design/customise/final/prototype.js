// The final Customise design as one working page. Fixtures only: nothing is
// saved outside this browser tab and nothing leaves the page. The right pane's
// width and the folded list are remembered in localStorage when it's available.
(() => {
  "use strict";

  const root = document.getElementById("root");
  const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  const store = {
    get(k, d) { try { const v = localStorage.getItem(`nimble-customise-final:${k}`); return v == null ? d : JSON.parse(v); } catch { return d; } },
    set(k, v) { try { localStorage.setItem(`nimble-customise-final:${k}`, JSON.stringify(v)); } catch { /* storage is optional */ } },
  };

  // ---------- fixtures ----------
  const DISPLAYS = [
    { id: "dell", name: "DELL", full: "DELL U2723QE", kind: "portrait", main: false, res: "1440 × 2560", w: 172, h: 300, notch: false, x: 0, seen: "2 Dec" },
    { id: "hisense", name: "HISENSE", full: "HISENSE", kind: "monitor", main: true, res: "2560 × 1440", w: 430, h: 242, notch: false, x: 1, seen: "now" },
    { id: "builtin", name: "Built-in", full: "Built-in Retina Display", kind: "laptop", main: false, res: "1512 × 982", w: 312, h: 203, notch: true, x: 2, seen: "now" },
    { id: "lg", name: "LG", full: "LG UltraFine", kind: "monitor", main: false, res: "3840 × 2160", w: 380, h: 214, notch: false, x: 3, seen: "28 Nov" },
  ];
  // Which displays each scenario has connected. Nimble remembers the rest.
  const CONNECTED = { two: ["hisense", "builtin"], four: ["dell", "hisense", "builtin", "lg"], unplugged: ["builtin"], first: ["hisense", "builtin"], paused: ["hisense", "builtin"] };
  // Sample windows: the map shows configuration, not your real windows.
  const SAMPLE = { monitor: 3, laptop: 2, portrait: 2 };
  const APPS = { Zed: [1, "Z"], Ghostty: [6, "G"], "T3 Code": [2, "T"], Safari: [1, "S"], Mail: [5, "M"], Calendar: [5, "C"], Notes: [4, "N"], Figma: [6, "F"], Slack: [3, "S"], Finder: [1, "F"], Music: [5, "M"], "1Password": [1, "1"], OpenWhispr: [2, "O"] };
  const WIDGETS = {
    frontApp: { label: "Front app", side: "left", ic: "ic-app" },
    ai: { label: "AI usage", side: "left", ic: "ic-sparkle" },
    cpu: { label: "CPU", side: "right", ic: "ic-bar" },
    memory: { label: "Memory", side: "right", ic: "ic-bar" },
    battery: { label: "Battery", side: "right", ic: "ic-power" },
    volume: { label: "Volume", side: "right", ic: "ic-bar" },
    clock: { label: "Clock", side: "right", ic: "ic-clock" },
  };
  const LAYOUTS = [["auto", "Default"], ["capsules", "Capsules"], ["centre-wing", "Centre wing"], ["full", "Full bar"], ["rail-left", "Left rail"], ["rail-right", "Right rail"]];
  const FOCUS_STYLES = [["frame", "Frame"], ["aura", "Aura"], ["spot", "Spotlight"], ["corners", "Corners"], ["tag", "Tag"], ["flash", "Flash"]];
  const RULES = { float: "Float", out: "Keep out", ws: "Send to a Workspace" };
  const DIGITS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

  const workspacesFixture = () => [
    { id: "code", name: "Code", colour: 1, display: "hisense", key: "1", windows: ["Zed", "Ghostty", "T3 Code"], enter: [{ kind: "bench", title: "Switch to Bench Coding", detail: "Opens anything missing", result: "ok", when: "Ran 4 min ago" }], leave: [], benches: ["Coding"] },
    { id: "web", name: "Web", colour: 2, display: "hisense", key: "2", windows: ["Safari"], enter: [], leave: [], benches: [] },
    { id: "chat", name: "Chat", colour: 3, display: "hisense", key: "3", windows: ["Slack"], enter: [], leave: [], benches: [] },
    { id: "design", name: "Design", colour: 6, display: "hisense", key: "4", windows: ["Figma"], enter: [], leave: [], benches: [] },
    { id: "docs", name: "Docs", colour: 4, display: "hisense", key: "5", windows: [], enter: [], leave: [], benches: [] },
    { id: "mail", name: "Mail", colour: 5, display: "builtin", key: "6", windows: ["Mail", "Calendar"], enter: [], leave: [{ kind: "url", title: "Open a URL", detail: "linear.app/inbox", result: "bad", when: "Failed · Couldn’t open the URL" }], benches: [] },
    { id: "notes", name: "Notes", colour: 3, display: "builtin", key: "7", windows: ["Notes"], enter: [], leave: [], benches: [] },
  ];

  function fresh(scenario, keep = {}) {
    const first = scenario === "first";
    return {
      scenario,
      platform: keep.platform ?? "mac",
      narrow: keep.narrow ?? false,
      sel: first ? "guide" : "desktop",
      ws: first ? [] : workspacesFixture().map((w) => (scenario === "four" && w.id === "design" ? { ...w, display: "dell" } : scenario === "four" && w.id === "docs" ? { ...w, display: "lg" } : w)),
      current: { hisense: "code", builtin: "mail", dell: "design", lg: "docs" },
      forgotten: [],
      focusDisplay: scenario === "unplugged" ? "builtin" : "hisense",
      managing: first ? "off" : scenario === "paused" ? "paused" : "on",
      bar: {
        on: !first, look: "Night", looks: ["Default", "Night"], theme: "glass", current: "pill", position: "notch", notch: "black",
        layout: { hisense: "auto", builtin: "auto", dell: "rail-left", lg: "full" },
        widgets: { hisense: ["frontApp", "ai", "cpu", "memory", "clock"], builtin: ["frontApp", "battery", "clock"], dell: ["frontApp", "clock"], lg: ["frontApp", "cpu", "memory", "volume", "clock"] },
        providers: ["Claude", "Codex"], interval: "10",
      },
      look: { capsules: "grouped", sit: "edges", rail: "centred", dividers: true, flare: 6, slot: 18, blur: 24, tint: 30, radius: 10, padding: 8, camgap: 6, size: 13, speed: 1.5, bounce: 30, stagger: 40, opening: true, sweep: true, panels: "capsule" },
      focus: { on: !first, style: "frame", colour: "accent", custom: "#e2557a", width: 2, corners: true, placement: "outside", opacity: 100, dim: false, motion: "glide", signals: true, fullscreen: true, moving: false, skip: "" },
      // Layout and gaps: the defaults, and the displays that have their own.
      space: { inner: 8, outer: 12, layout: "tiles", animate: true, duration: 180, easing: "ease-out", own: { dell: { layout: "accordion", inner: 6, outer: 8 }, lg: { layout: "zones", inner: 10, outer: 16, zones: "priority" } } },
      rules: [{ app: "Calendar", rule: "float" }, { app: "1Password", rule: "out" }, { app: "Slack", rule: "ws", ws: "chat" }],
      events: { workspace: "sketchybar --trigger nimble_workspace_change", window: "" },
      keyView: "switch",
      matchDigits: true,
      guideHidden: false,
      dialog: null, menu: null, toast: null, rec: null,
    };
  }

  let K = 1;
  let S = fresh(new URLSearchParams(location.search).get("scenario") || "two");
  let undo = null;
  let toastTimer = 0;
  let folded = store.get("folded", false);
  let rightWidth = store.get("rw", 352);

  // ---------- derived ----------
  const mac = () => S.platform === "mac";
  const connected = () => DISPLAYS.filter((d) => CONNECTED[S.scenario].includes(d.id));
  const remembered = () => DISPLAYS.filter((d) => !CONNECTED[S.scenario].includes(d.id) && !S.forgotten.includes(d.id));
  const disp = (id) => DISPLAYS.find((d) => d.id === id);
  const isConnected = (id) => connected().some((d) => d.id === id);
  const mainDisplay = () => connected().find((d) => d.main) ?? connected()[0];
  const resolved = (w) => (w.display === "main" ? mainDisplay().id : isConnected(w.display) ? w.display : mainDisplay().id);
  const waiting = (w) => w.display !== "main" && !isConnected(w.display);
  const order = (w) => S.ws.indexOf(w) + 1;
  const wsById = (id) => S.ws.find((w) => w.id === id);
  const plate = (w) => (w.colour === "auto" ? (S.ws.indexOf(w) % 6) + 1 : w.colour);
  const currentWs = (did) => {
    const here = S.ws.filter((w) => resolved(w) === did);
    return here.find((w) => w.id === S.current[did]) ?? here[0] ?? null;
  };
  const focusedWs = () => currentWs(S.focusDisplay);
  const freeDigit = () => DIGITS.find((d) => !S.ws.some((w) => w.key === d)) ?? null;
  const ruleFor = (app) => S.rules.find((r) => r.app === app);
  const spacing = (did) => S.space.own[did] ?? { inner: S.space.inner, outer: S.space.outer, layout: S.space.layout };
  const parse = (sel = S.sel) => { const [kind, a, b] = sel.split(":"); return { kind, a, b }; };
  const displayName = (id) => (id === "main" ? "Main display" : disp(id)?.name ?? id);
  const guideSteps = () => [
    S.ws.length > 0,
    S.ws.some((w) => w.key),
    S.ws.length > 0,
    S.bar.on || !mac(),
    S.focus.on,
  ];
  const guideDone = () => guideSteps().filter(Boolean).length;

  // ---------- small builders ----------
  const ic = (name, cls = "") => `<span class="ic ${name} ${cls}"></span>`;
  const bigic = (name) => `<span class="bigic">${ic(name)}</span>`;
  const hint = (text, plain = false) => `<div class="hintl ${plain ? "plain" : ""}">${ic("ic-info", "sm")}<span>${text}</span></div>`;
  const sw = (on, act, label, extra = "") => `<button type="button" class="sw" role="switch" aria-checked="${on}" aria-label="${esc(label)}" data-act="${act}" ${extra}></button>`;
  const seg = (act, value, options, extra = "") => `<div class="seg" role="radiogroup">${options.map(([v, l]) => `<button type="button" role="radio" aria-checked="${String(v) === String(value)}" data-act="${act}" data-arg="${v}" ${extra}>${l}</button>`).join("")}</div>`;
  const card = (title, body, extra = "") => `<div class="card"><div class="card-head"><h3>${title}</h3>${extra}</div>${body}</div>`;
  const chord = (...keys) => `<span class="chord">${keys.map((k) => `<kbd class="kc xs">${k}</kbd>`).join("")}</span>`;
  const select = (act, value, options, extra = "") => `<select data-act="${act}" ${extra}>${options.map(([v, l]) => `<option value="${esc(v)}" ${String(v) === String(value) ? "selected" : ""}>${esc(l)}</option>`).join("")}</select>`;
  const slider = (act, label, value, min, max, unit = "", extra = "") => `<div class="field"><label>${label}</label><div class="slider"><input type="range" min="${min}" max="${max}" value="${value}" data-act="${act}" aria-label="${esc(label)}" ${extra}><output>${value}${unit}</output></div></div>`;
  const wchip = (w, extra = "") => `<button type="button" class="wchip ${waiting(w) ? "wait" : ""} ${S.sel === `ws:${w.id}` ? "sel" : ""}" data-sel="ws:${w.id}" draggable="true" data-drag="${w.id}" ${extra}><span class="plate c${plate(w)}">${order(w)}</span>${esc(w.name)}${w === focusedWs() && !waiting(w) ? '<span class="mark-focused"></span>' : S.current[resolved(w)] === w.id && currentWs(resolved(w)) === w ? '<span class="mark-active"></span>' : ""}</button>`;
  const appTile = (app, size = 44) => { const [t, l] = APPS[app] ?? [1, app[0]]; return `<span class="tile t${t}" style="width:${size}px;height:${size}px;border-radius:${size > 30 ? 12 : 6}px;display:grid;place-items:center;font:600 ${size > 30 ? 18 : 11}px/1 var(--mono)">${esc(l)}</span>`; };

  // ---------- the bar ----------
  function widgetFace(wid, compact = false) {
    switch (wid) {
      case "frontApp": return compact ? `<span class="appic">Z</span>` : `<span class="appic">Z</span>Zed`;
      case "ai": return `<span class="gl">◔</span>42%`;
      case "cpu": return `<span class="gl">CPU</span>10%`;
      case "memory": return `<span class="gl">MEM</span>62%`;
      case "battery": return `<span class="gl">▮</span>100%`;
      case "volume": return `<span class="gl">♪</span>60%`;
      case "clock": return "08:04";
      default: return wid;
    }
  }
  // A small display gets a compact bar: the front app's icon, the numbers,
  // the clock and a count of the readings it can't fit.
  function barHTML(d, preview = false, dw = 0) {
    const b = S.bar;
    const p = parse();
    const here = S.ws.filter((w) => resolved(w) === d.id);
    const cur = currentWs(d.id);
    // Small displays get a compact bar; very small ones keep only the numbers.
    const compact = !preview && dw > 0 && dw < 300;
    const tiny = compact && dw < 170;
    const left = b.position === "left" || (b.position === "leftIfNoNotch" && !d.notch);
    const nums = here.map((w) => `<i class="${w === cur ? `on ${b.current}` : ""}">${order(w)}</i>`);
    if (!nums.length) nums.push(`<i style="opacity:.5">–</i>`);
    if (!left && d.notch) nums.splice(Math.ceil(nums.length / 2), 0, `<b class="cam" ${compact ? 'style="width:22px"' : ""}></b>`);
    const btn = (cls, sel, label, inner) => preview
      ? `<span class="${cls}">${inner}</span>`
      : `<button type="button" class="${cls} hitp ${S.sel === sel ? "is-sel" : ""}" data-sel="${sel}" data-label="${esc(label)}" aria-label="${esc(label)}">${inner}</button>`;
    const notch = btn(`fnotch ${left ? "left" : b.notch}`, `part:${d.id}:workspaces`, "Workspace numbers", nums.join(""));
    const all = b.widgets[d.id] ?? [];
    let shown = all;
    if (tiny) shown = [];
    else if (compact) shown = all.filter((w) => w === "frontApp" || w === "clock");
    const hidden = all.length - shown.length;
    const caps = (side) => shown.filter((w) => WIDGETS[w].side === side).map((w) => btn("fcapb", `part:${d.id}:${w}`, `${WIDGETS[w].label} on the bar`, widgetFace(w, compact))).join("");
    const more = hidden && !tiny && !d.notch ? btn("fcapb", `bar:${d.id}`, `${hidden} more readings`, `+${hidden}`) : "";
    const hit = preview ? "" : `<button type="button" class="fbar-hit hitp ${p.kind === "bar" && p.a === d.id ? "is-sel" : ""}" data-sel="bar:${d.id}" data-label="Workspace bar on ${esc(d.name)}" aria-label="Workspace bar on ${esc(d.name)}"></button>`;
    return `<div class="fbar ${b.theme}">${hit}<div class="grp">${caps("left")}${left ? notch : ""}</div>${left ? "" : notch}<div class="grp">${more}${caps("right")}</div></div>`;
  }
  // With the bar off, its place stays on the map so you can turn it back on.
  const barOffHTML = (d) => `<button type="button" class="fbar-off hitp ${parse().kind === "bar" && parse().a === d.id ? "is-sel" : ""}" data-sel="bar:${d.id}" data-label="Workspace bar · off" aria-label="Workspace bar is off. Select to turn it on.">Workspace bar is off</button>`;

  // ---------- the map ----------
  // Zone templates, as fractions of the usable area. Zones arrive later;
  // the map, the layout pane and the zone editor leave room for them.
  const ZONES = {
    priority: [[0, 0, 0.25, 1], [0.25, 0, 0.5, 1], [0.75, 0, 0.25, 1]],
    columns: [[0, 0, 1 / 3, 1], [1 / 3, 0, 1 / 3, 1], [2 / 3, 0, 1 / 3, 1]],
    grid: [[0, 0, 0.5, 0.5], [0.5, 0, 0.5, 0.5], [0, 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]],
  };
  function zoneRects(W, H, top, o, g, tpl) {
    const x0 = o, y0 = top + o, w = W - 2 * o, h = H - top - 2 * o;
    return ZONES[tpl].map(([x, y, zw, zh]) => ({ x: x0 + x * w + (x ? g / 2 : 0), y: y0 + y * h + (y ? g / 2 : 0), w: zw * w - (x ? g / 2 : 0) - (x + zw < 0.999 ? g / 2 : 0), h: zh * h - (y ? g / 2 : 0) - (y + zh < 0.999 ? g / 2 : 0) }));
  }
  function rects(n, W, H, top, o, g, layout) {
    if (!n) return [];
    const x0 = o, y0 = top + o, w = W - 2 * o, h = H - top - 2 * o;
    if (layout === "accordion") { const off = 12; return h > w ? Array.from({ length: n }, (_, i) => ({ x: x0, y: y0 + i * off, w, h: h - (n - 1) * off })) : Array.from({ length: n }, (_, i) => ({ x: x0 + i * off, y: y0, w: w - (n - 1) * off, h })); }
    if (n === 1) return [{ x: x0, y: y0, w, h }];
    if (h > w) { const rh = (h - g * (n - 1)) / n; return Array.from({ length: n }, (_, i) => ({ x: x0, y: y0 + i * (rh + g), w, h: rh })); }
    const lw = (w - g) / 2, rest = n - 1, rh = (h - g * (rest - 1)) / rest;
    return [{ x: x0, y: y0, w: lw, h }, ...Array.from({ length: rest }, (_, i) => ({ x: x0 + lw + g, y: y0 + i * (rh + g), w: lw, h: rh }))];
  }
  const lines = `<div class="ln"><i></i><i></i><i></i><i></i><i></i></div>`;
  const dispIcon = (d) => (d.kind === "laptop" ? "ic-laptop" : "ic-display");
  function displayHTML(d) {
    const p = parse();
    const first = S.ws.length === 0;
    const dw = Math.round(d.w * K), dh = Math.round(d.h * K);
    const W = dw - 14, H = dh - 14;
    const top = mac() ? (S.bar.on ? 22 : 18) : 0;
    const sp = spacing(d.id);
    const o = Math.max(2, sp.outer * 0.55), g = Math.max(2, sp.inner * 0.55);
    const cur = currentWs(d.id);
    const zones = !first && sp.layout === "zones" ? zoneRects(W, H, top, o, g, sp.zones ?? "priority") : null;
    let n = first || cur ? SAMPLE[d.kind] : 0;
    let r;
    if (first) r = Array.from({ length: n }, (_, i) => ({ x: 14 + i * 30 * K, y: top + 14 + i * 18 * K, w: W * 0.55, h: (H - top) * 0.5 }));
    else if (zones) { n = Math.min(n, zones.length - 1); const orderZ = sp.zones === "priority" ? [1, 0, 2] : [0, 1, 2, 3]; r = orderZ.slice(0, n).map((i) => zones[i]); }
    else r = rects(n, W, H, top, o, g, sp.layout);
    const focusHere = !first && d.id === S.focusDisplay && n > 0;
    const layoutSel = (p.kind === "layout" && (!p.a || p.a === d.id));
    let wins = zones ? zones.map((z, i) => `<span class="fzone" style="left:${z.x}px;top:${z.y}px;width:${z.w}px;height:${z.h}px">${i + 1}</span>`).join("") : "";
    r.forEach((rc, i) => {
      const isFocus = focusHere && i === 0;
      const sel = first ? "guide" : isFocus ? "focus" : `layout:${d.id}`;
      const label = first ? "A window that isn’t in a Workspace yet" : isFocus ? "Focus highlight" : `Layout on ${d.name}`;
      const z = sp.layout === "accordion" ? `z-index:${2 + n - i};` : "";
      wins += `<button type="button" class="fwin hitp ${first ? "loose" : ""} ${S.sel === sel && isFocus ? "is-sel" : ""}" data-sel="${sel}" data-label="${esc(label)}" aria-label="${esc(label)}" style="left:${rc.x}px;top:${rc.y}px;width:${rc.w}px;height:${rc.h}px;${z}"><span class="tb"><i></i><i></i><i></i></span>${lines}</button>`;
    });
    let fx = "";
    if (focusHere && S.focus.on) {
      const f = r[0];
      const fc = S.focus.colour === "workspace" ? `var(--c${plate(cur)})` : S.focus.colour === "custom" ? S.focus.custom : "var(--accent)";
      const look = S.managing === "paused" ? "look-dashed" : `look-${S.focus.style}`;
      fx = `<div class="fx ${look}" style="left:${f.x - 1}px;top:${f.y - 1}px;width:${f.w + 2}px;height:${f.h + 2}px;--fc:${fc};${sp.layout === "accordion" ? `z-index:${3 + n}` : ""}"></div>`;
    }
    const empty = !n ? `<div class="fempty">No Workspaces on this display</div>` : "";
    const gaps = first ? "" : `<button type="button" class="fgaps hitp ${layoutSel ? "show" : ""}" data-sel="layout:${d.id}" data-label="Layout and spacing on ${esc(d.name)}" aria-label="Layout and spacing on ${esc(d.name)}"></button>`;
    const shelf = S.ws.filter((w) => resolved(w) === d.id).map((w) => wchip(w)).join("");
    const isSel = p.kind === "display" && p.a === d.id;
    const base = d.kind === "laptop" ? `<div class="fd-base"></div>` : `<div class="fd-stand"></div><div class="fd-foot"></div>`;
    const bar = !mac() ? "" : S.bar.on ? barHTML(d, false, dw) : barOffHTML(d);
    return `<div class="fd ${d.kind} ${isSel ? "is-sel" : ""}" style="--w:${dw}px;--h:${dh}px">
      <div class="fd-unit"><div class="fd-screen"><button type="button" class="fd-bezel" data-sel="display:${d.id}" data-label="${esc(d.full)}" aria-label="${esc(d.full)} display"></button>
        <div class="fd-in">${gaps}${wins}${fx}${empty}${bar}</div></div>${base}</div>
      <button type="button" class="fd-cap" data-sel="display:${d.id}">${ic(dispIcon(d), "sm")}<b>${esc(d.name)}</b>${d.main ? '<span class="tag">Main</span>' : ""}${d.notch && dw >= 250 ? '<span class="tag">Notch</span>' : ""}${dw >= 250 ? `<span class="faint small">${d.res}</span>` : ""}</button>
      <div class="shelf" data-shelf="${d.id}" aria-label="Workspaces on ${esc(d.name)}">${shelf}<button type="button" class="wchip add" data-act="new" data-arg="display:${d.id}" aria-label="New Workspace on ${esc(d.name)}">${ic("ic-plus", "sm")}${S.ws.length ? "" : "New Workspace"}</button></div>
    </div>`;
  }
  // Displays that aren't connected keep their settings. They sit in a row
  // under the map, with the Workspaces that wait for them.
  function rememberedHTML() {
    const list = remembered();
    if (!list.length) return "";
    return `<div class="fremem" data-shelfless><span class="faint small">${ic("ic-unplug", "sm")} Not connected · settings kept</span>${list.map((d) => {
      const n = S.ws.filter((w) => w.display === d.id).length;
      return `<button type="button" class="rchip ${S.sel === `display:${d.id}` ? "sel" : ""}" data-sel="display:${d.id}" data-label="${esc(d.full)} · not connected">${ic(dispIcon(d), "sm")}<b>${esc(d.name)}</b><span class="faint small">${n ? `${n} ${n === 1 ? "Workspace waits" : "Workspaces wait"}` : `Last connected ${d.seen}`}</span></button>`;
    }).join("")}</div>`;
  }
  function mapHTML() {
    return `<div class="fmap">${[...connected()].sort((a, b) => a.x - b.x).map(displayHTML).join("")}</div>${rememberedHTML()}`;
  }
  function keysHTML() {
    if (!mac()) return `<div class="fkeys"><div class="fkeys-head"><h3>Keys</h3></div><p class="faint small">Workspace keys work on macOS, where Nimble manages windows.</p></div>`;
    const send = S.keyView === "send";
    const p = parse();
    const caps = DIGITS.map((dg) => {
      const w = S.ws.find((x) => x.key === dg);
      if (!w) return `<button type="button" class="kb empty" data-act="new" data-arg="key:${dg}" data-label="Free · make a Workspace with ${dg}"><span class="cap">${dg}</span><small>Free</small></button>`;
      return `<button type="button" class="kb ${S.sel === `ws:${w.id}` ? "sel" : ""}" data-sel="ws:${w.id}" style="--pc:var(--c${plate(w)})" data-label="${send ? "Send window and follow to" : "Switch to"} ${esc(w.name)}"><span class="cap">${dg}</span><small>${esc(w.name)}</small></button>`;
    }).join("");
    const mods = send ? `<div class="kb mod held"><span class="cap">⌥</span><small>Option</small></div><div class="kb mod held"><span class="cap">⇧</span><small>Shift</small></div>` : `<div class="kb mod held"><span class="cap">⌥</span><small>Option</small></div>`;
    return `<div class="fkeys ${p.kind === "keys" ? "is-sel" : ""}"><div class="fkeys-head"><h3>Keys</h3>${seg("keyview", S.keyView, [["switch", "Switch"], ["send", "Send and follow"]])}</div><div class="kstrip">${mods}<span class="kplus">+</span>${caps}</div></div>`;
  }

  // ---------- the toolbar, strip and list ----------
  function toolbarHTML() {
    return `<div class="titlebar"><span class="lights"><i></i><i></i><i></i></span><span style="margin:0 auto;padding-right:50px">Nimble</span></div>
    <header class="toolbar"><div class="logo"><svg viewBox="0 0 120 120" role="img" aria-label="Nimble"><rect x="14" y="16" width="42" height="88" rx="11" fill="currentColor"></rect><rect x="64" y="64" width="42" height="40" rx="11" fill="currentColor" opacity="0.34"></rect><rect x="64" y="16" width="42" height="40" rx="11" fill="var(--accent)" transform="translate(6 -7) rotate(-13 85 36)"></rect></svg><span aria-hidden="true">nimble</span></div>
      <nav class="seg" aria-label="Sections"><button type="button" aria-current="page">Workspaces</button><button type="button">Benches</button><button type="button">Leader Cuts</button></nav>
      <div class="tb-right"><span class="tb-status"><span>Leaders</span><span class="live"></span><kbd class="kc xs">Right ⌘</kbd></span><button type="button" class="gear" aria-label="Settings">${ic("ic-gear")}</button><span class="tb-ver"><span class="mono">0.39.0</span><span class="chan">Edge</span></span></div></header>`;
  }
  function stripHTML() {
    if (!mac()) return `<div class="mgr"><div class="mgr-state"><span class="live off"></span><b>Window management is available on macOS</b><span class="why">Workspaces, the bar and Workspace keys need macOS. The focus highlight works here.</span></div></div>`;
    const away = remembered().filter((d) => S.ws.some((w) => w.display === d.id));
    const more = `<button type="button" class="btn sm" data-act="menu" data-arg="mgr">More ${ic("ic-down", "sm")}</button>`;
    if (S.managing === "off") return `<div class="mgr"><div class="mgr-state"><span class="live off"></span><b>Window management is off</b><span class="why">Turn it on to tile windows into Workspaces.</span></div><div class="mgr-acts"><button type="button" class="btn sm ink" data-act="manage" data-arg="on">Turn on</button>${more}</div></div>`;
    if (S.managing === "paused") return `<div class="mgr warn"><div class="mgr-state"><span class="live pause"></span><b>Paused</b><span class="why">Windows stay where they are and keys don’t switch. The focus highlight is dashed.</span></div><div class="mgr-acts"><button type="button" class="btn sm" data-act="manage" data-arg="on">${ic("ic-play", "sm")}Resume</button>${more}</div></div>`;
    const count = `${connected().length} ${connected().length === 1 ? "display" : "displays"}`;
    const why = away.length ? `${count} · ${away.map((d) => esc(d.name)).join(" and ")} ${away.length === 1 ? "isn’t" : "aren’t"} connected, so ${away.length === 1 ? "its" : "their"} Workspaces are on ${esc(mainDisplay().name)}` : `${count} · 9 windows tiled`;
    return `<div class="mgr"><div class="mgr-state"><span class="live"></span><b>Managing windows</b><span class="why">${why}</span></div><div class="mgr-acts"><button type="button" class="btn sm" data-act="manage" data-arg="paused">${ic("ic-pause", "sm")}Pause</button>${more}</div></div>`;
  }
  function railHTML() {
    const p = parse();
    const rows = S.ws.map((w) => {
      const f = w === focusedWs();
      const active = !f && currentWs(resolved(w)) === w;
      const state = waiting(w) ? `Waiting · on ${esc(disp(resolved(w)).name)}` : f ? `<span class="state focused"><span class="mark-focused"></span>Focused · ${esc(disp(resolved(w)).name)}</span>` : active ? `<span class="mark-active" style="display:inline-block;margin-right:4px"></span>Active · ${esc(disp(resolved(w)).name)}` : esc(displayName(w.display));
      return `<li><div class="wkr ${S.sel === `ws:${w.id}` ? "sel" : ""}" role="option" aria-selected="${S.sel === `ws:${w.id}`}" tabindex="0" draggable="true" data-drag="${w.id}" data-row="${w.id}" data-sel="ws:${w.id}" title="${esc(w.name)}">${ic("ic-grip", "grip")}<span class="plate c${plate(w)}">${order(w)}</span><span class="wkr-txt"><b>${esc(w.name)}</b><small>${state}</small></span><span class="wkr-end">${w.key && mac() ? `<kbd class="kc xs">⌥${w.key}</kbd>` : ""}</span></div></li>`;
    }).join("");
    const nav = (sel, icon, title, sub) => `<li><div class="navr ${p.kind === sel ? "sel" : ""}" role="button" tabindex="0" data-sel="${sel}" title="${title}"><span class="navic">${ic(icon)}</span><span><b>${title}</b><small>${sub}</small></span>${ic("ic-chev", "sm faint")}</div></li>`;
    const keyCount = S.ws.filter((w) => w.key).length * 2 + 17;
    const guide = guideDone() < 5 && S.guideHidden ? `<button type="button" class="guide-chip" data-sel="guide" style="border:0;cursor:pointer">Setup ${guideDone()} of 5<span class="meter" style="--p:${guideDone() * 20}%"><i></i></span></button>` : "";
    return `<aside class="rail" aria-label="Workspaces and behaviour">
      <div class="lp-head"><h1>Workspaces</h1><div class="row" style="gap:4px;flex-wrap:nowrap"><button type="button" class="btn ink sm new-btn" data-act="new" aria-label="New Workspace">${ic("ic-plus", "sm")}<span class="lbl">New</span></button><button type="button" class="icon-btn" data-act="fold" aria-label="${folded ? "Show the list" : "Fold the list"}">${ic(folded ? "ic-chev" : "ic-chevback")}</button></div></div>
      <div class="lp-sub"><span>${S.ws.length ? `${S.ws.length} Workspaces` : "No Workspaces yet"}</span></div>${guide}
      ${S.ws.length ? `<ul class="wkl" role="listbox" aria-label="Workspaces">${rows}</ul><p class="hint">Drag or ⌥ ↑ ⌥ ↓ to reorder</p>` : `<div class="empty"><span>A Workspace is a named group of windows on one display.</span><button type="button" class="btn sm ink" data-act="new">${ic("ic-plus", "sm")}New Workspace</button></div>`}
      <p class="lp-group">Behaviour</p>
      <ul class="wkl">
        ${nav("keys", "ic-key", "Keys", mac() ? `${keyCount} set` : "macOS only")}
        ${nav("layout", "ic-tiles", "Layout and spacing", `${S.space.layout === "tiles" ? "Tiles" : "Accordion"} · ${S.space.inner} pt`)}
        ${nav("rules", "ic-exclude", "App rules", `${S.rules.length} rules`)}
        ${nav("events", "ic-play", "Events", S.events.window ? "2 set" : "1 set")}
      </ul></aside>`;
  }

  // ---------- the right pane ----------
  const ihead = (icon, title, meta, acts = "", below = "") => `<div class="ih">${icon}<div style="min-width:0"><h2>${title}</h2><div class="meta">${meta}</div>${below ? `<div class="btnrow" style="margin-top:8px">${below}</div>` : ""}</div><div class="acts">${acts}</div></div>`;
  const narrowClose = () => (S.narrow ? `<button type="button" class="icon-btn" data-sel="desktop" aria-label="Close">${ic("ic-x")}</button>` : "");

  const PANES = {
    desktop() {
      const d0 = connected()[0];
      const tries = [
        mac() ? (S.bar.on ? ["ic-bar", "The bar", "Its look, its numbers and its readings", `bar:${d0.id}`] : ["ic-bar", "The dashed bar strip", "The Workspace bar is off. Turn it back on", `bar:${d0.id}`]) : null,
        ["ic-focus", "The highlighted window", "How the focus highlight looks", "focus"],
        ["ic-tiles", "The other windows", "That display’s layout and gaps", `layout:${d0.id}`],
        ["ic-display", "A display’s name", "Its Workspaces, bar and layout", `display:${d0.id}`],
      ].filter(Boolean);
      return `${ihead(bigic("ic-display"), "Your desktop", `${connected().length} ${connected().length === 1 ? "display" : "displays"} · ${S.ws.length} Workspaces`, narrowClose())}
        ${hint("Select part of a display to change it. Selecting a Workspace doesn’t switch to it.")}
        ${card("Try selecting", `<div class="tryl">${tries.map(([i, t, s, sel]) => `<button type="button" data-sel="${sel}" data-flash="${sel}"><span class="tic">${ic(i)}</span><span><b>${t}</b><small>${s}</small></span>${ic("ic-chev", "sm faint")}</button>`).join("")}</div>`)}
        ${card("On every display", `${mac() ? `<div class="prow"><span><b>Workspace bar</b><small>${S.bar.on ? `${esc(S.bar.look)} look · <a class="ln" data-sel="bar:${d0.id}">Change</a>` : "Off"}</small></span>${sw(S.bar.on, "bar-on", "Show the Workspace bar")}</div>` : ""}
          <div class="prow"><span><b>Focus highlight</b><small>${S.focus.on ? `${FOCUS_STYLES.find((f) => f[0] === S.focus.style)[1]} · <a class="ln" data-sel="focus">Change</a>` : "Off"}</small></span>${sw(S.focus.on, "focus-on", "Highlight the focused window")}</div>`)}
        <div class="btnrow"><button type="button" class="btn ink" data-act="new">${ic("ic-plus", "sm")}New Workspace</button>${mac() ? `<button type="button" class="btn" data-act="dialog" data-arg="suggest">Use suggested keys…</button>` : ""}</div>`;
    },
    guide() {
      const done = guideSteps();
      const nowAt = done.findIndex((x) => !x);
      const step = (i, title, body) => `<li class="gstep ${done[i] ? "done" : ""} ${i === nowAt ? "now" : ""}"><span class="n">${done[i] ? "✓" : i + 1}</span><b>${title}</b>${i === nowAt || (!done[i] && i < nowAt + 1) ? `<div class="gb">${body}</div>` : ""}</li>`;
      const w = S.ws[0];
      return `${ihead(bigic("ic-sparkle"), "Set up your desktop", `${guideDone()} of 5 done`, narrowClose())}
        <p class="faint small">Five steps. Each one changes the picture of your displays on the left.</p>
        <ol class="gsteps">
          ${step(0, "Make a Workspace", `<span>A Workspace is a named group of windows on one display, such as Code or Mail.</span><div class="btnrow"><button type="button" class="btn ink sm" data-act="new">${ic("ic-plus", "sm")}New Workspace</button></div>`)}
          ${step(1, "Give it keys", `<span>Hold ${chord("⌥")} and press its number to switch to it.</span><div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="suggest">Use suggested keys…</button></div>`)}
          ${step(2, "Choose its display", w ? `<span>${esc(w.name)} is on ${esc(displayName(w.display))}. Drag its chip under another display to move it.</span>` : `<span>Drag a Workspace’s chip under a display.</span>`)}
          ${mac() ? step(3, "Show the Workspace bar", `<span>It shows each display’s Workspaces across the top.</span><div class="prow"><span><b>Workspace bar</b></span>${sw(S.bar.on, "bar-on", "Show the Workspace bar")}</div>`) : ""}
          ${step(4, "Pick a focus highlight", `<span>It marks the window you’re using.</span>${focusTiles()}`)}
        </ol>
        ${done.every(Boolean) ? hint("You’re set up. Select any part of a display to fine-tune it.") : ""}
        <div class="btnrow"><button type="button" class="btn ghost" data-act="guide-hide">${done.every(Boolean) ? "Close the guide" : "Not now"}</button></div>`;
    },
    ws(id) {
      const w = wsById(id);
      if (!w) return PANES.desktop();
      const focused = w === focusedWs();
      const d = disp(resolved(w));
      const state = waiting(w) ? `Waiting on ${esc(d.name)}` : focused ? `<span class="state focused"><span class="mark-focused"></span>Focused on ${esc(d.name)}</span>` : currentWs(d.id) === w ? `Active on ${esc(d.name)}` : `On ${esc(d.name)}`;
      const why = focused ? "This Workspace is already focused." : S.managing === "paused" ? "Resume to switch." : S.managing === "off" ? "Turn on window management to switch." : "";
      const below = `<button type="button" class="btn sm" data-act="switch" data-arg="${w.id}" ${why ? `disabled title="${why}"` : ""}>Switch to</button><button type="button" class="btn sm" data-act="menu" data-arg="ws:${w.id}" aria-label="More for ${esc(w.name)}">More ${ic("ic-down", "sm")}</button>${why ? `<small class="faint">${why}</small>` : ""}`;
      const opts = [["main", "Main display"], ...connected().map((x) => [x.id, x.full]), ...remembered().map((x) => [x.id, `${x.full} · Not connected`])];
      const actList = (list, trigger) => list.length
        ? `<ol class="acts-list">${list.map((a, i) => `<li class="act2"><span class="tyb">${ic({ bench: "ic-bench", url: "ic-url", app: "ic-app", command: "ic-cmd" }[a.kind])}</span><span style="min-width:0"><b>${esc(a.title)}</b><small>${esc(a.detail)}</small>${a.when ? `<small class="${a.result}">${a.result === "ok" ? ic("ic-check", "sm") : ic("ic-warn", "sm")} ${esc(a.when)}</small>` : ""}</span><button type="button" class="icon-btn" data-act="act-remove" data-arg="${trigger}:${i}" aria-label="Remove ${esc(a.title)}">${ic("ic-x", "sm")}</button></li>`).join("")}</ol>`
        : `<p class="faint small">Nothing yet.</p>`;
      const keys = !mac() ? `<p class="faint small">Workspace keys work on macOS.</p>` : w.key
        ? `<div class="krow"><span>Switch to ${esc(w.name)}</span><button type="button" class="chord-btn ${S.rec === `${w.id}` ? "rec" : ""}" data-act="rec" data-arg="${w.id}" aria-label="Change the key">${S.rec === w.id ? `<span class="faint small">Press a number…</span>` : chord("⌥", w.key)}</button></div><div class="krow"><span>Send window and follow</span>${chord("⌥", "⇧", w.key)}</div>`
        : `<div class="krow"><span class="faint small">No keys.</span>${freeDigit() ? `<button type="button" class="btn sm" data-act="give-key" data-arg="${w.id}">Use ${chord("⌥", freeDigit())}</button>` : ""}</div>`;
      return `${ihead(`<span class="plate lg c${plate(w)}">${order(w)}</span>`, `<button type="button" data-act="dialog" data-arg="rename:${w.id}" title="Rename">${esc(w.name)} ${ic("ic-pencil")}</button>`, `Workspace ${order(w)} of ${S.ws.length} · ${state}`, narrowClose(), below)}
        ${hint(`Drag ${esc(w.name)}’s chip under another display to move it. Selecting it here doesn’t switch to it.`)}
        ${card("Display", `${select("ws-display", w.display, opts, `aria-label="Display for ${esc(w.name)}"`)}${waiting(w) ? `<p class="faint small">${esc(displayName(w.display))} isn’t connected. ${esc(w.name)} waits on ${esc(d.name)} until it’s back.</p>` : ""}`)}
        ${card("Colour", `<div class="swatches"><button type="button" class="swatch auto ${w.colour === "auto" ? "on" : ""}" data-act="ws-colour" data-arg="auto" aria-label="Auto">A</button>${[1, 2, 3, 4, 5, 6].map((c) => `<button type="button" class="swatch c${c} ${w.colour === c ? "on" : ""}" data-act="ws-colour" data-arg="${c}" aria-label="Colour ${c}"></button>`).join("")}</div>`, `<span class="sub">In the bar and the keys</span>`)}
        ${card("Keys", keys, mac() ? `<a class="ln small" data-sel="keys">All keys</a>` : "")}
        ${card(`When you switch to ${esc(w.name)}`, actList(w.enter, "enter"), `<button type="button" class="btn sm" data-act="dialog" data-arg="action:enter:${w.id}">${ic("ic-plus", "sm")}Add</button>`)}
        ${card(`When you leave ${esc(w.name)}`, actList(w.leave, "leave"), `<button type="button" class="btn sm" data-act="dialog" data-arg="action:leave:${w.id}">${ic("ic-plus", "sm")}Add</button>`)}
        <p class="foot-note">${w.benches.length ? `Bench <b>${esc(w.benches[0])}</b> lands here. ` : ""}Actions run while window management is on, starting with the Workspace you leave.</p>`;
    },
    display(id) {
      const d = disp(id);
      const sp = spacing(id);
      const own = S.space.own[id];
      const layoutName = { tiles: "Tiles", accordion: "Accordion", zones: "Zones" }[sp.layout];
      const kept = `<ul class="impact"><li>${ic("ic-tiles")}<span>Layout · ${layoutName}${own ? ` · ${sp.inner} between, ${sp.outer} around` : " · the defaults"}</span><span></span></li>${mac() ? `<li>${ic("ic-bar")}<span>Bar · ${esc(LAYOUTS.find((l) => l[0] === S.bar.layout[id])[1])} layout · ${(S.bar.widgets[id] ?? []).length} readings</span><span></span></li>` : ""}${S.ws.some((w) => w.display === id) ? `<li>${ic("ic-grip")}<span>${S.ws.filter((w) => w.display === id).length} Workspaces</span><span></span></li>` : ""}</ul>`;
      if (!isConnected(id)) {
        const waitingHere = S.ws.filter((w) => w.display === id);
        return `${ihead(bigic("ic-unplug"), esc(d.full), `Not connected · last connected ${d.seen === "now" ? "today" : d.seen}`, narrowClose())}
          ${hint(`Nimble keeps ${esc(d.name)}’s settings and uses them again as soon as it’s connected.`)}
          ${card("Kept for when it’s back", kept)}
          ${waitingHere.length ? card("Waiting on " + esc(mainDisplay().name), `<div class="wschips">${waitingHere.map((w) => wchip(w)).join("")}</div><p class="faint small">Drag one under a connected display to move it for good.</p>`) : ""}
          <div class="btnrow"><button type="button" class="btn sm danger" data-act="dialog" data-arg="forget:${id}">Forget ${esc(d.name)}…</button></div>`;
      }
      const here = S.ws.filter((w) => resolved(w) === id);
      return `${ihead(bigic(dispIcon(d)), esc(d.full), `${d.main ? "Main display · " : ""}${d.res}${d.notch ? " · Notch" : ""}`, narrowClose())}
        ${hint(`Drag a Workspace’s chip onto ${esc(d.name)} to move it here.`)}
        ${card(`Workspaces on ${esc(d.name)}`, `<div class="wschips">${here.map((w) => wchip(w)).join("") || `<span class="faint small">None yet.</span>`}<button type="button" class="wchip add" data-act="new" data-arg="display:${id}">${ic("ic-plus", "sm")}New</button></div>`)}
        ${card("Layout", `<div class="prow"><span><b>${layoutName}</b><small>${own ? `Its own · ${sp.inner} between, ${sp.outer} around` : `The defaults · ${sp.inner} between, ${sp.outer} around`}</small></span><button type="button" class="btn sm" data-sel="layout:${id}">Change</button></div>`)}
        ${mac() ? card("Bar on this display", S.bar.on ? `<div class="field"><label>Layout</label>${select("bar-layout", S.bar.layout[id], LAYOUTS, `data-arg="${id}"`)}</div><div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="widgets:${id}">Readings…</button><a class="ln small" data-sel="bar:${id}">Bar look</a></div>` : `<div class="prow"><span><b>The Workspace bar is off</b><small>It shows on every display when it’s on.</small></span>${sw(false, "bar-on", "Show the Workspace bar")}</div>`) : ""}
        <p class="foot-note">Nimble remembers these settings for ${esc(d.name)}, and uses them again whenever it’s connected.</p>`;
    },
    bar(id) {
      const d = disp(id) ?? connected()[0];
      const ro = S.bar.look === "Default";
      return `${ihead(bigic("ic-bar"), "Workspace bar", `On ${connected().length} ${connected().length === 1 ? "display" : "displays"} · ${esc(S.bar.look)} look`, `${sw(S.bar.on, "bar-on", "Show the Workspace bar")}${narrowClose()}`)}
        ${S.bar.on ? hint("Select a number or a reading on the bar to change just that part.") : hint("The bar is off. Turn it on with the switch above, and it shows on every display. Its dashed strip stays on the map so you can always find it.")}
        ${card("Look", `${select("bar-look", S.bar.look, [...S.bar.looks.map((l) => [l, l === "Default" ? "Default (read-only)" : l]), ["__new", "New look…"]], 'aria-label="Bar look"')}
          <div class="prow"><span><b>Theme</b></span>${seg("bar-theme", S.bar.theme, [["glass", "Glass"], ["black", "Black"]], ro ? "disabled" : "")}</div>
          ${ro ? `<p class="faint small">Default is read-only. Duplicate it to change it.</p>` : ""}
          <div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="look:layout" ${ro ? "disabled" : ""}>Edit look…</button><button type="button" class="btn sm" data-act="dup-look">Duplicate</button><button type="button" class="btn sm" data-act="menu" data-arg="look" aria-label="More for this look">More ${ic("ic-down", "sm")}</button></div>`)}
        ${card(`On ${esc(d.name)}`, `<div class="field"><label>Layout</label>${select("bar-layout", S.bar.layout[d.id], LAYOUTS, `data-arg="${d.id}"`)}</div><div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="widgets:${d.id}">Readings…</button></div>`)}
        <p class="foot-note">The bar takes room at the top, so windows tile below it. Hide the macOS menu bar to use the space: in System Settings, set <b>Automatically hide and show the menu bar</b> to <b>Always</b>.</p>`;
    },
    part(id, wid) {
      const d = disp(id);
      const ro = S.bar.look === "Default";
      if (wid === "workspaces") {
        return `${ihead(bigic("ic-bar"), "Workspace numbers", `On ${esc(d.name)}’s bar · ${esc(S.bar.look)} look`, narrowClose())}
          ${hint("The numbers follow your Workspace order and keys. Changes here apply to the look on every display.")}
          ${card("Marker", `<div class="prow"><span><b>Current</b></span>${seg("bar-current", S.bar.current, [["pill", "Pill"], ["ring", "Ring"], ["bar", "Bar"], ["dot", "Dot"]], ro ? "disabled" : "")}</div>
            <div class="prow"><span><b>Position</b></span><span></span><div class="full">${seg("bar-position", S.bar.position, [["notch", "At the notch"], ["leftIfNoNotch", "Left if no notch"], ["left", "Left"]], ro ? "disabled" : "")}</div></div>
            <div class="prow"><span><b>Notch</b></span>${seg("bar-notch", S.bar.notch, [["black", "Black"], ["glass", "Glass"], ["split", "Split"]], ro ? "disabled" : "")}</div>`)}
          ${ro ? hint("Default is read-only. Duplicate it to change it.", true) : ""}
          <p class="foot-note">Slot size, top flare and camera gap are in <a class="ln" data-act="dialog" data-arg="look:notch">Edit look…</a></p>`;
      }
      const W = WIDGETS[wid];
      const list = S.bar.widgets[id];
      const same = list.filter((x) => WIDGETS[x].side === W.side);
      const pos = same.indexOf(wid);
      const ai = wid === "ai" ? card("Providers", `<div class="wlist">${S.bar.providers.map((p) => `<div class="wl">${ic("ic-sparkle", "sm")}<span>${p}</span><span class="faint small">${p === "Claude" ? "42%" : "18%"}</span><button type="button" class="icon-btn" data-act="provider-remove" data-arg="${p}" aria-label="Remove ${p}">${ic("ic-x", "sm")}</button></div>`).join("")}</div>
          <div class="prow"><span><b>Check every</b></span>${select("ai-interval", S.bar.interval, [["5", "5 minutes"], ["10", "10 minutes"], ["30", "30 minutes"]])}</div>
          <p class="faint small">Nimble checks only the providers you add, and only while a bar shows this reading.</p>`, `<button type="button" class="btn sm" data-act="menu" data-arg="ai">${ic("ic-plus", "sm")}Add</button>`) : "";
      const what = { frontApp: "Shows the app you’re using. Click it on the bar to see its windows.", cpu: "Click it on the bar to see what’s using the processor.", memory: "Click it on the bar to see memory pressure and the largest apps.", battery: "Click it on the bar to see charge and time left.", volume: "Click it on the bar to change the volume.", clock: "Click it on the bar to see the calendar.", ai: "Shows how much of your AI plans you’ve used." }[wid];
      return `${ihead(bigic(W.ic), W.label, `On ${esc(d.name)}’s bar`, narrowClose())}
        ${hint(what)}
        ${card("On this display", `<div class="prow"><span><b>Show on ${esc(d.name)}</b></span>${sw(true, "widget-hide", `Show ${W.label}`, `data-arg="${id}:${wid}"`)}</div>
          <div class="prow"><span><b>Move</b><small>${W.side === "left" ? "Left side" : "Right side"} · ${pos + 1} of ${same.length}</small></span><div class="btnrow"><button type="button" class="btn sm" data-act="widget-move" data-arg="${id}:${wid}:-1" ${pos === 0 ? "disabled" : ""} aria-label="Move left">←</button><button type="button" class="btn sm" data-act="widget-move" data-arg="${id}:${wid}:1" ${pos === same.length - 1 ? "disabled" : ""} aria-label="Move right">→</button></div></div>`, `<a class="ln small" data-act="dialog" data-arg="widgets:${id}">All readings</a>`)}
        ${ai}`;
    },
    focus() {
      const label = FOCUS_STYLES.find((f) => f[0] === S.focus.style)[1];
      const wayland = S.platform === "linux";
      return `${ihead(bigic("ic-focus"), "Focus highlight", `Marks the window you’re using · ${label}`, `${sw(S.focus.on && !wayland, "focus-on", "Highlight the focused window", wayland ? "disabled" : "")}${narrowClose()}`)}
        ${wayland ? `<div class="notice warn">${ic("ic-warn")}<div><b>Wayland doesn’t let apps draw over other windows</b><p>Copy a snippet that makes your compositor draw the highlight instead.</p><div class="btnrow" style="margin-top:6px"><button type="button" class="btn sm">${ic("ic-copy", "sm")}Copy the Hyprland snippet</button></div></div></div>` : ""}
        ${hint("It follows you to every display. While Nimble is paused it turns dashed, and while a leader menu is open it turns amber.")}
        ${card("Style", focusTiles())}
        ${card("Colour", `${seg("focus-colour", S.focus.colour, [["accent", "Accent"], ["workspace", "Workspace"], ["custom", "Custom"]])}${S.focus.colour === "custom" ? `<input type="color" value="${S.focus.custom}" data-act="focus-custom" aria-label="Custom colour" style="width:60px;height:30px;border:0;background:none">` : ""}${S.focus.colour === "workspace" ? `<p class="faint small">Each Workspace’s colour, as in the bar.</p>` : ""}`)}
        <div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="focus:shape">Customise…</button><button type="button" class="btn sm" data-act="dialog" data-arg="focus:when">When it shows…</button></div>`;
    },
    layout(did) {
      const d = did ? disp(did) : null;
      if (!d) {
        const owners = DISPLAYS.filter((x) => S.space.own[x.id] && !S.forgotten.includes(x.id));
        return `${ihead(bigic("ic-tiles"), "Layout and spacing", "The defaults for every display", narrowClose())}
          ${hint("A display can have its own layout and gaps. Select the windows on a display to change just that one.")}
          ${card("Layout", `${seg("layout", S.space.layout, [["tiles", "Tiles"], ["accordion", "Accordion"]])}<p class="faint small">${mac() ? `Switch between them with ${chord("⌥", "/")}.` : ""}</p>`)}
          ${card("Gaps", `${slider("gap-inner", "Between windows", S.space.inner, 0, 32, " pt", 'data-arg=""')}${slider("gap-outer", "Around the edges", S.space.outer, 0, 40, " pt", 'data-arg=""')}`)}
          ${card("Animation", `<div class="prow"><span><b>Animate retiling</b><small>${S.space.duration} ms · ${S.space.easing}</small></span>${sw(S.space.animate, "animate", "Animate retiling")}</div><div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="anim">More…</button></div>`)}
          ${owners.length ? card("Displays with their own", `<div class="wschips">${owners.map((x) => `<button type="button" class="wchip" data-sel="layout:${x.id}">${ic(dispIcon(x), "sm")}${esc(x.name)}<span class="faint small">${{ tiles: "Tiles", accordion: "Accordion", zones: "Zones" }[S.space.own[x.id].layout]}</span></button>`).join("")}</div>`) : ""}`;
      }
      const own = S.space.own[d.id];
      const sp = spacing(d.id);
      const scope = own ? `data-arg="${d.id}"` : 'data-arg=""';
      const zones = sp.layout === "zones";
      return `${ihead(bigic("ic-tiles"), `Layout on ${esc(d.name)}`, own ? "Its own layout and gaps" : "Uses the defaults", narrowClose())}
        ${hint(`Drag a slider and watch the windows on ${esc(d.name)} move.`)}
        ${card("Layout", `${seg("layout", sp.layout, [["tiles", "Tiles"], ["accordion", "Accordion"], ["zones", "Zones"]], `data-key="${d.id}"`)}<p class="faint small">${zones ? "Windows fill the zones you draw for this display." : mac() ? `Switch between Tiles and Accordion with ${chord("⌥", "/")}.` : ""}</p>`)}
        ${zones ? card("Zones", `${seg("zones-tpl", sp.zones ?? "priority", [["priority", "Priority"], ["columns", "Columns"], ["grid", "Grid"]], `data-key="${d.id}"`)}<div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="zones:${d.id}">Edit zones…</button></div>`, `<span class="st new">later</span>`) : ""}
        ${card("Gaps", `<div class="prow"><span><b>Own gaps for ${esc(d.name)}</b><small>${own ? "Only this display" : "Changes here change the defaults"}</small></span>${sw(!!own, "own-gaps", "Own layout and gaps", `data-arg="${d.id}"`)}</div>
          ${slider("gap-inner", "Between windows", sp.inner, 0, 32, " pt", scope)}${slider("gap-outer", "Around the edges", sp.outer, 0, 40, " pt", scope)}`)}
        <p class="foot-note">Animation and the defaults are in <a class="ln" data-sel="layout">Layout and spacing</a>. Nimble remembers ${esc(d.name)}’s layout for when it’s connected again.</p>`;
    },
    keys() {
      const n = S.ws.filter((w) => w.key).length;
      return `${ihead(bigic("ic-key"), "Keys", mac() ? `${n * 2 + 17} set · saved on this Mac` : "macOS only", narrowClose())}
        ${mac() ? hint("The keyboard under the map shows your Workspace keys. Select a key to open its Workspace, or a free key to make one.") : hint("Workspace and window keys work on macOS.", true)}
        ${mac() ? card("Workspace keys", `<div class="prow"><span><b>Match digit keys to the order</b><small>Reordering Workspaces renumbers their keys</small></span>${sw(S.matchDigits, "match-digits", "Match digit keys to the order")}</div>
          <div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="suggest">Use suggested keys…</button><button type="button" class="btn sm danger" data-act="dialog" data-arg="clear-keys" ${n ? "" : "disabled"}>Clear…</button></div>`) : ""}
        ${mac() ? card("Window keys", `<p class="small">Focus with ${chord("⌥", "H")} ${chord("⌥", "J")} ${chord("⌥", "K")} ${chord("⌥", "L")}, and hold ${chord("⇧")} too to move the window instead.</p><div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="allkeys">All keys…</button></div>`) : ""}`;
    },
    rules() {
      return `${ihead(bigic("ic-exclude"), "App rules", `${S.rules.length} rules`, narrowClose())}
        ${hint("Rules apply to an app’s windows on every display and in every Workspace.")}
        <div class="wlist">${S.rules.map((r) => `<div class="wl">${appTile(r.app, 22)}<span><b>${esc(r.app)}</b></span><span class="faint small">${RULES[r.rule]}${r.ws ? ` · ${esc(wsById(r.ws)?.name ?? "")}` : ""}</span><button type="button" class="icon-btn" data-act="rule-remove" data-arg="${esc(r.app)}" aria-label="Remove the rule for ${esc(r.app)}">${ic("ic-x", "sm")}</button></div>`).join("") || `<p class="faint small">No rules yet.</p>`}</div>
        <div class="btnrow"><button type="button" class="btn sm" data-act="dialog" data-arg="rule:">${ic("ic-plus", "sm")}Add rule…</button></div>`;
    },
    events() {
      return `${ihead(bigic("ic-play"), "Events", "Commands that run when something changes", narrowClose())}
        ${hint("Use these to tell other tools, such as SketchyBar, what Nimble is doing.")}
        ${card("When the focused Workspace changes", `<input type="text" value="${esc(S.events.workspace)}" data-act="event" data-arg="workspace" class="mono" aria-label="Command"><p class="small" style="color:var(--ok)">${ic("ic-check", "sm")} Ran 4 min ago</p>`)}
        ${card("When the focused window changes", `<input type="text" value="${esc(S.events.window)}" placeholder="A command, such as sketchybar --trigger …" data-act="event" data-arg="window" class="mono" aria-label="Command">`)}`;
    },
  };
  function focusTiles() {
    return `<div class="ftiles" role="radiogroup" aria-label="Style">${FOCUS_STYLES.map(([v, l]) => `<button type="button" class="ftile" role="radio" aria-checked="${S.focus.on && S.focus.style === v}" data-act="focus-style" data-arg="${v}"><span class="thumb"><span class="w"></span><span class="fx look-${v}"></span></span>${l}</button>`).join("")}</div>`;
  }
  function paneHTML() {
    const p = parse();
    const f = PANES[p.kind] ?? PANES.desktop;
    return f(p.a, p.b);
  }

  // ---------- dialogs ----------
  function nameProblem(name, except) {
    const n = name.trim();
    if (!n) return "";
    if (S.ws.some((w) => w.id !== except && w.name.toLowerCase() === n.toLowerCase())) return `${S.ws.find((w) => w.name.toLowerCase() === n.toLowerCase()).name} already uses that name. Names ignore case.`;
    return "";
  }
  const dlg = (title, eyebrow, body, foot, width = 540, extra = "") => `<div class="scrim" data-act="scrim"><div class="dlg" role="dialog" aria-modal="true" aria-label="${esc(title)}" style="width:${width}px;max-width:100%">${extra}<div class="dlg-head"><div>${eyebrow ? `<p class="eyebrow">${eyebrow}</p>` : ""}<h2>${title}</h2></div><button type="button" class="icon-btn" data-act="close" aria-label="Close (Esc)">${ic("ic-x")}</button></div><div class="dlg-body">${body}</div><div class="dlg-foot">${foot}</div></div></div>`;
  const autoNote = (D) => `Auto takes the next colour, so ${esc(D.name.trim() || "it")} would be ${["blue", "green", "olive", "amber", "red", "violet"][S.ws.length % 6]}.`;

  const DIALOGS = {
    new(D) {
      const nm = D.name.trim() || "Workspace";
      const prob = nameProblem(D.name);
      const create = `<button type="button" class="btn ink" data-act="create" id="dlg-create" ${!D.name.trim() || prob ? "disabled" : ""}>Create ${esc(nm)}</button>`;
      const dispOpts = [["main", "Main display"], ...connected().map((x) => [x.id, x.full])];
      const keyline = D.keys && D.key ? `<span>${chord("⌥", D.key)} switches to <b class="nm">${esc(nm)}</b></span><span>${chord("⌥", "⇧", D.key)} sends the focused window there and follows</span>` : `<span><span class="nm">${esc(nm)}</span> won’t have keys. You can add them later in its pane.</span>`;
      if (D.step === 0) {
        return dlg("New Workspace", "", `
          <div class="field"><label for="dlg-name">Name</label><input id="dlg-name" type="text" value="${esc(D.name)}" data-act="dlg-name" placeholder="Music" autocomplete="off"><p class="msg bad" id="dlg-msg" ${prob ? "" : "hidden"}>${esc(prob)}</p></div>
          <div class="field"><span class="label">Colour</span><div class="swatches"><button type="button" class="swatch auto ${D.colour === "auto" ? "on" : ""}" data-act="dlg-colour" data-arg="auto" aria-label="Auto">A</button>${[1, 2, 3, 4, 5, 6].map((c) => `<button type="button" class="swatch c${c} ${D.colour === c ? "on" : ""}" data-act="dlg-colour" data-arg="${c}" aria-label="Colour ${c}"></button>`).join("")}</div>${D.colour === "auto" ? `<p class="faint small" id="dlg-auto">${autoNote(D)}</p>` : ""}</div>
          <div class="row" style="gap:10px;align-items:flex-start"><div class="field" style="flex:1"><label>Display</label>${select("dlg-display", D.display, dispOpts)}</div><div class="field" style="flex:1"><label>Place it</label>${select("dlg-place", D.place, [["end", "At the end"], ["start", "At the start"], ...S.ws.map((w) => [`after:${w.id}`, `After ${w.name}`])])}</div></div>
          ${mac() ? `<div class="keybox">${sw(D.keys && !!D.key, "dlg-keys", "Give it keys", D.key ? "" : "disabled")}<div><b class="small">Keys</b>${D.key ? `<span class="keyline">${keyline}</span><span class="faint small">${D.key} is the next free number. Step by step lets you pick another.</span>` : `<span class="faint small">Every number already has a Workspace. Add keys later in its pane.</span>`}</div></div>` : ""}`,
          `${mac() ? `<button type="button" class="btn ghost" style="margin-right:auto" data-act="dlg-step" data-arg="1">Step by step…</button>` : ""}<button type="button" class="btn ghost" data-act="close">Cancel</button>${create}`, 540);
      }
      const dots = `<div class="dots"><i class="${D.step === 1 ? "on" : ""}"></i><i class="${D.step === 2 ? "on" : ""}"></i></div>`;
      if (D.step === 1) {
        const cards = [...connected().map((x) => [x.id, x.full, `${x.main ? "Main · " : ""}${S.ws.filter((w) => resolved(w) === x.id).length} Workspaces`]), ["main", "Main display", `Follows whichever display is main, now ${mainDisplay().name}`]];
        return dlg("New Workspace", "Step by step · Display", `<p class="sub">Where should <b class="nm">${esc(nm)}</b> show its windows?</p>
          <div class="dcards" role="radiogroup">${cards.map(([v, l, s]) => `<button type="button" class="dcard" role="radio" aria-checked="${D.display === v}" data-act="dlg-display-card" data-arg="${v}"><span class="pic"></span><span><b>${esc(l)}</b><small>${esc(s)}</small></span></button>`).join("")}</div>
          <p class="faint small">You can drag its chip to another display later.</p>`,
          `<button type="button" class="btn ghost" style="margin-right:auto" data-act="dlg-step" data-arg="0">Back</button><button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn" data-act="create" ${!D.name.trim() || prob ? "disabled" : ""}>Create now</button><button type="button" class="btn ink" data-act="dlg-step" data-arg="2">Next: Keys</button>`, 600, dots);
      }
      const caps = DIGITS.map((dg) => {
        const w = S.ws.find((x) => x.key === dg);
        if (w) return `<span class="kb taken" style="--pc:var(--c${plate(w)})"><span class="cap">${dg}</span><small>${esc(w.name)}</small></span>`;
        const on = D.keys && D.key === dg;
        return `<button type="button" class="kb ${on ? "sel" : "empty"}" data-act="dlg-key" data-arg="${dg}" aria-pressed="${on}"><span class="cap">${dg}</span><small>${on ? esc(nm) : "Free"}</small></button>`;
      }).join("");
      return dlg("New Workspace", "Step by step · Keys", `<p class="sub">Pick a free number. Nimble sets both keys from it.</p>
        <div class="keypick"><div class="kstrip"><div class="kb mod held"><span class="cap">⌥</span><small>Option</small></div><span class="kplus">+</span>${caps}</div></div>
        <p class="keyline">${keyline}</p>
        <div class="btnrow">${D.keys ? `<button type="button" class="btn ghost sm" data-act="dlg-nokeys">No keys for now</button>` : ""}</div>`,
        `<button type="button" class="btn ghost" style="margin-right:auto" data-act="dlg-step" data-arg="1">Back</button><button type="button" class="btn ghost" data-act="close">Cancel</button>${create}`, 600, dots);
    },
    rename(D) {
      const w = wsById(D.id);
      const prob = nameProblem(D.name, D.id);
      return dlg(`Rename ${esc(w.name)}`, "", `<div class="field"><label for="dlg-name">Name</label><input id="dlg-name" type="text" value="${esc(D.name)}" data-act="dlg-name"><p class="msg bad" id="dlg-msg" ${prob ? "" : "hidden"}>${esc(prob)}</p></div>
        <ul class="impact"><li>${ic("ic-key")}<span>Its keys keep working</span><span></span></li>${w.benches.length ? `<li>${ic("ic-bench")}<span>Bench <b>${esc(w.benches[0])}</b> still lands here</span><span></span></li>` : ""}<li>${ic("ic-cmd")}<span>Commands that name ${esc(w.name)} are updated in tiling.toml</span><span></span></li></ul>`,
        `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn ink" data-act="rename-save" id="dlg-create" ${!D.name.trim() || prob ? "disabled" : ""}>Rename</button>`, 460);
    },
    remove(D) {
      const w = wsById(D.id);
      const others = S.ws.filter((x) => x !== w);
      return dlg(`Remove ${esc(w.name)}?`, "", `${others.length ? `<div class="field"><label>Move its windows to</label>${select("dlg-dest", D.dest, others.map((x) => [x.id, x.name]))}</div>` : `<p class="sub">It’s your last Workspace. Its windows stay where they are.</p>`}
        <ul class="impact">${w.key ? `<li>${ic("ic-key")}<span>${chord("⌥", w.key)} and ${chord("⌥", "⇧", w.key)} become free</span><span></span></li>` : ""}<li>${ic("ic-play")}<span>${w.enter.length + w.leave.length} actions are removed</span><span></span></li>${w.benches.length ? `<li>${ic("ic-bench")}<span>Bench <b>${esc(w.benches[0])}</b> stops landing here</span><span></span></li>` : ""}</ul>`,
        `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn danger solid" data-act="remove-do">Remove ${esc(w.name)}</button>`, 460);
    },
    action(D) {
      const w = wsById(D.id);
      const kinds = [["command", "ic-cmd", "Command"], ["bench", "ic-bench", "Bench"], ["app", "ic-app", "App"], ["url", "ic-url", "URL"]];
      const field = { command: `<div class="field"><label>Command</label><input type="text" class="mono" data-act="dlg-value" placeholder="shortcuts run &quot;Focus: Code&quot;" value="${esc(D.value)}"><p class="faint small">Runs in your login shell.</p></div>`, bench: `<div class="field"><label>Bench</label>${select("dlg-value-sel", D.value || "Coding", [["Coding", "Coding"], ["Deep work", "Deep work"], ["Writing", "Writing"]])}<p class="faint small">Opens anything missing and leaves open windows where they are.</p></div>`, app: `<div class="field"><label>App</label>${select("dlg-value-sel", D.value || "Music", Object.keys(APPS).map((a) => [a, a]))}</div>`, url: `<div class="field"><label>URL</label><input type="text" class="mono" data-act="dlg-value" placeholder="https://" value="${esc(D.value)}"></div>` }[D.kind];
      return dlg(`${D.trigger === "enter" ? "When you switch to" : "When you leave"} ${esc(w.name)}`, "Add an action", `<div class="kindgrid" role="radiogroup">${kinds.map(([k, i, l]) => `<button type="button" role="radio" aria-checked="${D.kind === k}" data-act="dlg-kind" data-arg="${k}">${ic(i)}${l}</button>`).join("")}</div>${field}`,
        `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn ink" data-act="action-add">Add action</button>`, 500);
    },
    rule(D) {
      return dlg(D.app ? `A rule for ${esc(D.app)}` : "Add an app rule", "App rules", `<div class="field"><label>App</label>${select("dlg-app", D.app || "Music", Object.keys(APPS).map((a) => [a, a]))}</div>
        <div class="kindgrid" style="grid-template-columns:repeat(3,minmax(0,1fr))" role="radiogroup">${[["float", "ic-float", "Float"], ["out", "ic-exclude", "Keep out"], ["ws", "ic-arrow", "Send to"]].map(([k, i, l]) => `<button type="button" role="radio" aria-checked="${D.rule === k}" data-act="dlg-rule" data-arg="${k}">${ic(i)}${l}</button>`).join("")}</div>
        ${D.rule === "ws" ? `<div class="field"><label>Workspace</label>${select("dlg-rule-ws", D.ws, S.ws.map((w) => [w.id, w.name]))}</div>` : `<p class="faint small">${D.rule === "float" ? "Its windows float above the tiled ones." : "Nimble leaves its windows alone."}</p>`}`,
        `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn ink" data-act="rule-add">Add rule</button>`, 480);
    },
    widgets(D) {
      const d = disp(D.id);
      const on = S.bar.widgets[D.id];
      return dlg(`Readings on ${esc(d.name)}’s bar`, "Workspace bar", `<p class="sub">The Workspace numbers always show. Choose the rest, then select a reading on the map to move it.</p><div class="wlist">${Object.entries(WIDGETS).map(([k, W]) => `<div class="wl">${ic(W.ic, "sm")}<span>${W.label}</span><span class="faint small">${W.side === "left" ? "Left" : "Right"}</span>${sw(on.includes(k), "widget-toggle", W.label, `data-arg="${D.id}:${k}"`)}</div>`).join("")}</div>${on.includes("ai") ? "" : `<p class="faint small">AI usage checks only the providers you add.</p>`}`,
        `<button type="button" class="btn ink" data-act="close">Done</button>`, 460);
    },
    look(D) {
      const L = S.look;
      const ro = S.bar.look === "Default";
      const dis = ro ? "disabled" : "";
      const tabs = [["layout", "Layout"], ["notch", "Notch"], ["glass", "Glass"], ["shape", "Shape"], ["type", "Type"], ["motion", "Motion"]];
      const p = (label, ctl) => `<div class="prow"><span><b>${label}</b></span>${ctl}</div>`;
      const body = {
        layout: p("Capsules", seg("look", L.capsules, [["grouped", "Grouped"], ["single", "Single"], ["tray", "Tray"], ["tabs", "Tabs"]], `data-key="capsules" ${dis}`)) + p("Capsules sit", seg("look", L.sit, [["edges", "At the edges"], ["notch", "Beside the notch"]], `data-key="sit" ${dis}`)) + p("Rail sits", seg("look", L.rail, [["centred", "Centred"], ["under", "Under notch"]], `data-key="rail" ${dis}`)) + p("Dividers", sw(L.dividers, "look-sw", "Dividers", `data-key="dividers" ${dis}`)),
        notch: p("Current", seg("bar-current", S.bar.current, [["pill", "Pill"], ["ring", "Ring"], ["bar", "Bar"], ["dot", "Dot"]], dis)) + p("Notch", seg("bar-notch", S.bar.notch, [["black", "Black"], ["glass", "Glass"], ["split", "Split"]], dis)) + slider("look-range", "Top flare", L.flare, 0, 16, " pt", `data-key="flare" ${dis}`) + slider("look-range", "Slot width", L.slot, 12, 32, " pt", `data-key="slot" ${dis}`) + slider("look-range", "Camera gap", L.camgap, 0, 20, " pt", `data-key="camgap" ${dis}`),
        glass: p("Theme", seg("bar-theme", S.bar.theme, [["glass", "Glass"], ["black", "Black"]], dis)) + slider("look-range", "Blur", L.blur, 0, 40, " pt", `data-key="blur" ${dis}`) + slider("look-range", "Tint", L.tint, 0, 100, "%", `data-key="tint" ${dis}`),
        shape: slider("look-range", "Bottom radius", L.radius, 0, 20, " pt", `data-key="radius" ${dis}`) + slider("look-range", "Side padding", L.padding, 0, 24, " pt", `data-key="padding" ${dis}`),
        type: slider("look-range", "Size", L.size, 11, 16, " pt", `data-key="size" ${dis}`),
        motion: slider("look-range", "Speed", L.speed, 0.5, 3, "×", `step="0.1" data-key="speed" ${dis}`) + slider("look-range", "Bounce", L.bounce, 0, 100, "%", `data-key="bounce" ${dis}`) + slider("look-range", "Stagger", L.stagger, 0, 120, " ms", `data-key="stagger" ${dis}`) + p("Opening", sw(L.opening, "look-sw", "Opening", `data-key="opening" ${dis}`)) + p("Notch sweep", sw(L.sweep, "look-sw", "Notch sweep", `data-key="sweep" ${dis}`)) + p("Panels open", seg("look", L.panels, [["capsule", "From capsule"], ["drop", "Drop"]], `data-key="panels" ${dis}`)),
      }[D.tab];
      return dlg(`Edit the ${esc(S.bar.look)} look`, "Workspace bar", `<div class="barprev">${barHTML(connected()[connected().length - 1], true)}</div>
        ${seg("look-tab", D.tab, tabs)}${ro ? hint("Default is read-only. Duplicate it to change it.", true) : ""}<div class="card">${body}</div>`,
        `<span class="why">Changes show on every bar as you make them.</span><button type="button" class="btn ink" data-act="close">Done</button>`, 600);
    },
    newlook(D) {
      return dlg("New bar look", "Workspace bar", `<div class="field"><label for="dlg-name">Name</label><input id="dlg-name" type="text" value="${esc(D.name)}" data-act="dlg-name" placeholder="Evening"></div><div class="field"><label>Start from</label>${select("dlg-from", D.from, S.bar.looks.map((l) => [l, l]))}</div>`,
        `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn ink" data-act="newlook-save" id="dlg-create" ${D.name.trim() ? "" : "disabled"}>Create look</button>`, 440);
    },
    focus(D) {
      const F = S.focus;
      const p = (label, ctl, sub = "") => `<div class="prow"><span><b>${label}</b>${sub ? `<small>${sub}</small>` : ""}</span>${ctl}</div>`;
      const body = D.tab === "shape"
        ? slider("focus-range", "Width", F.width, 1, 12, " px", 'data-key="width"') + p("Match the window’s corners", sw(F.corners, "focus-sw", "Match the window’s corners", 'data-key="corners"')) + p("Placement", seg("focus-seg", F.placement, [["outside", "Outside"], ["inside", "Inside"]], 'data-key="placement"')) + slider("focus-range", "Opacity", F.opacity, 10, 100, "%", 'data-key="opacity"') + p("Dim others", sw(F.dim, "focus-sw", "Dim others", 'data-key="dim"')) + p("Motion", seg("focus-seg", F.motion, [["glide", "Glide"], ["flash", "Flash"], ["none", "None"]], 'data-key="motion"'))
        : p("Signals", sw(F.signals, "focus-sw", "Signals", 'data-key="signals"'), "Dashed while paused, amber while a leader menu is open") + p("Hide in full screen", sw(F.fullscreen, "focus-sw", "Hide in full screen", 'data-key="fullscreen"')) + p("Hide while moving", sw(F.moving, "focus-sw", "Hide while moving", 'data-key="moving"')) + `<div class="field"><label>Skip these apps</label><input type="text" data-act="focus-skip" value="${esc(F.skip)}" placeholder="Bundle IDs, separated by commas"></div>`;
      return dlg("Focus highlight", "", `${seg("focus-tab", D.tab, [["shape", "Customise"], ["when", "When it shows"]])}<div class="card">${body}</div>`, `<button type="button" class="btn ink" data-act="close">Done</button>`, 500);
    },
    suggest() {
      const rows = S.ws.map((w) => [w, w.key]);
      const missing = S.ws.filter((w) => !w.key);
      return dlg("Use the suggested keys", "Keys", S.ws.length ? `<table class="tbl2"><thead><tr><th>Workspace</th><th>Switch</th><th>Send and follow</th></tr></thead><tbody>${rows.map(([w, k]) => `<tr><td><span class="plate xs c${plate(w)}" style="width:18px;height:18px;font-size:10px;display:inline-grid;vertical-align:-4px;margin-right:6px">${order(w)}</span>${esc(w.name)}</td><td>${k ? chord("⌥", k) : `<span class="faint">${chord("⌥", DIGITS[order(w) - 1] ?? "–")} new</span>`}</td><td>${k ? chord("⌥", "⇧", k) : `<span class="faint">new</span>`}</td></tr>`).join("")}</tbody></table><p class="faint small">Window keys: ${chord("⌥", "H")} ${chord("⌥", "J")} ${chord("⌥", "K")} ${chord("⌥", "L")} and 13 more. Keys you already use are skipped.</p>` : `<p class="sub">Make a Workspace first. Each one gets ${chord("⌥")} and its number.</p>`,
        `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn ink" data-act="suggest-do" ${missing.length ? "" : "disabled"}>${missing.length ? `Add ${missing.length * 2} keys` : "Nothing to add"}</button>`, 520);
    },
    "clear-keys"() {
      return dlg("Clear Workspace keys?", "Keys", `<p class="sub">Every Workspace loses its switch and send-and-follow keys. Window keys stay.</p>`, `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn danger solid" data-act="clear-keys-do">Clear keys</button>`, 420);
    },
    allkeys() {
      const k = [["Focus left, down, up, right", "⌥ H J K L"], ["Move the window", "⌥ ⇧ H J K L"], ["Previous and next window", "⌥ [ ]"], ["Shrink and grow", "⌥ − ="], ["Toggle layout", "⌥ /"], ["Float or tile", "⌥ F"], ["Show or hide the bar", "⌥ B"], ["Keep the display awake", "⌥ C"], ["Previous and next Workspace", "⌥ , ."], ["Back to the last Workspace", "⌥ Tab"]];
      return dlg("All keys", "Keys · saved on this Mac", `<table class="tbl2"><tbody>${k.map(([a, b]) => `<tr><td>${a}</td><td style="text-align:right"><span class="mono small">${b}</span></td></tr>`).join("")}</tbody></table><p class="faint small">Select a key to record another. Esc cancels; Backspace clears.</p>`, `<button type="button" class="btn ink" data-act="close">Done</button>`, 480);
    },
    anim() {
      return dlg("Animation", "Layout and spacing", `${slider("anim-duration", "Duration", S.space.duration, 0, 500, " ms")}<div class="field"><label>Easing</label>${select("anim-easing", S.space.easing, [["ease-out", "Ease out"], ["ease-in-out", "Ease in and out"], ["linear", "Linear"]])}</div><p class="faint small">With Reduce motion on in System Settings, windows move without animating.</p>`, `<button type="button" class="btn ink" data-act="close">Done</button>`, 440);
    },
    forget(D) {
      const d = disp(D.id);
      const n = S.ws.filter((w) => w.display === D.id).length;
      return dlg(`Forget ${esc(d.full)}?`, "Display", `<p class="sub">Nimble stops keeping its settings. If you connect it again, it starts with the defaults.</p>
        <ul class="impact"><li>${ic("ic-tiles")}<span>Its layout and gaps are deleted</span><span></span></li>${mac() ? `<li>${ic("ic-bar")}<span>Its bar layout and readings are deleted</span><span></span></li>` : ""}${n ? `<li>${ic("ic-grip")}<span>${n} ${n === 1 ? "Workspace moves" : "Workspaces move"} to the main display</span><span></span></li>` : ""}</ul>`,
        `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn danger solid" data-act="forget-do">Forget ${esc(d.name)}</button>`, 460);
    },
    zones(D) {
      const d = disp(D.id);
      const sp = spacing(D.id);
      const W = 520, H = Math.round(520 * d.h / d.w);
      const zs = zoneRects(W, H, 0, 10, 8, sp.zones ?? "priority");
      return dlg(`Edit zones on ${esc(d.name)}`, "Layout · arrives with the zones work", `<div class="zedit" style="height:${H}px">${zs.map((z, i) => `<span class="fzone big" style="left:${z.x}px;top:${z.y}px;width:${z.w}px;height:${z.h}px">${i + 1}</span>`).join("")}</div>
        <p class="faint small">Draw, split and merge zones here. The map, the layout pane and this dialog leave room for zones; the editor itself comes with the zones work.</p>`,
        `<button type="button" class="btn ink" data-act="close">Done</button>`, 600);
    },
    restore() {
      return dlg("Restore window positions?", "", `<p class="sub">Windows go back to where they were before Nimble tiled them. Window management turns off.</p>`, `<button type="button" class="btn ghost" data-act="close">Cancel</button><button type="button" class="btn ink" data-act="restore-do">Restore positions</button>`, 420);
    },
  };

  // ---------- menus ----------
  const MENUS = {
    ws(id) {
      const w = wsById(id);
      const i = S.ws.indexOf(w);
      return `<button type="button" data-act="dialog" data-arg="rename:${id}">Rename…</button><button type="button" data-act="move" data-arg="${id}:-1" ${i === 0 ? "disabled" : ""}>Move up<small>⌥ ↑</small></button><button type="button" data-act="move" data-arg="${id}:1" ${i === S.ws.length - 1 ? "disabled" : ""}>Move down<small>⌥ ↓</small></button><hr><button type="button" class="danger" data-act="dialog" data-arg="remove:${id}">Remove…</button>`;
    },
    mgr() {
      return `<button type="button" data-act="manage" data-arg="off">Turn off</button><button type="button" data-act="dialog" data-arg="restore">Restore positions…</button><button type="button" data-act="toast" data-arg="Brought all windows back.">Bring all windows back</button><hr><button type="button" data-act="guide-show">Show setup guide</button><button type="button" data-act="toast" data-arg="Opened tiling.toml.">Open tiling.toml</button>`;
    },
    look() {
      const ro = S.bar.look === "Default";
      return `<button type="button" data-act="dialog" data-arg="newlook">New look…</button><button type="button" data-act="toast" data-arg="Rename opens a small dialog." ${ro ? "disabled" : ""}>Rename…</button><button type="button" class="danger" data-act="delete-look" ${ro ? "disabled" : ""}>Delete ${esc(S.bar.look)}</button>`;
    },
    ai() {
      return ["Claude", "Codex", "Copilot", "Antigravity"].filter((p) => !S.bar.providers.includes(p)).map((p) => `<button type="button" data-act="provider-add" data-arg="${p}">${p}</button>`).join("") || `<button type="button" disabled>Every provider is added</button>`;
    },
  };

  // ---------- notes under the app ----------
  const NOTES = {
    desktop: [["One page, one picture", "Focus and Bar leave the toolbar. Everything on this page changes the picture of your displays, so the picture is how you find each setting.", "changed"], ["The right pane guides first", "With nothing selected it says what you can select, and keeps the two switches people reach for most: the Workspace bar and the focus highlight. The Appearance group in the left list is gone.", "new"], ["Only the displays you have", "The map draws the displays connected now, in their arrangement, scaled to fit. With three or four, small displays get a compact bar. Try Four displays and HISENSE unplugged above.", "changed"], ["The bar when it’s off", "Its place stays on every display as a dashed strip. Select it to turn the bar back on; the switch is also here and in each display’s pane.", "new"]],
    guide: [["A guide in the right pane", "First run puts the five setup steps where the inspector goes, beside your own displays. Each step changes the picture. Not now hides it; More → Show setup guide brings it back, and the list shows Setup n of 5 until it’s done.", "new"]],
    ws: [["One display, this Mac only", "Preferred display and On this Mac become one Display picker. Settings apply to this computer only, so there’s no every-computer choice and no Move dialog: drag a chip to another display and undo from the toast.", "changed"], ["Shorter pane", "Header, display, colour, keys and the two action lists. Links and the run order fold into one line at the end. Rename, Move up, Move down and Remove are in More.", "changed"]],
    display: [["Select a display", "Its bezel or its name opens its Workspaces, its layout and its bar layout and readings.", "new"], ["Nimble remembers each display", "Settings belong to the display, so they come back when you connect it again. Displays that aren’t connected sit in a row under the map, with the Workspaces that wait for them. Forget… deletes what Nimble kept.", "new"]],
    bar: [["The bar is a part of the map", "Select the bar on any display. Its look is shared; its layout and readings belong to that display. The 46 look values move to Edit look…, a dialog with a live preview, because people pick a look often and fine-tune it rarely.", "changed"]],
    part: [["Each part of the bar", "The numbers open the Workspace marker; each reading opens its own settings. AI usage keeps its providers and interval with the reading.", "new"]],
    focus: [["The highlighted window", "Select it to change the focus highlight: on or off, style and colour inline; shape and When it shows in a dialog.", "changed"]],
    layout: [["Layout belongs to a display", "Select the windows on a display to change its layout and gaps. Layout and spacing in the list holds the defaults. Each display can have its own, which zones need.", "changed"], ["Room for zones", "Zones is a third layout, per display, with templates and an Edit zones… dialog. It arrives with the BentoBox and FancyZones work; LG shows it in Four displays.", "new"], ["Sample windows", "The windows are samples that show the layout, the gaps and the focus highlight. App rules stay in the list.", "changed"]],
    keys: [["The keyboard stays", "The keys keyboard under the map is part of the same diagram. Select a key to open its Workspace, or a free key to make one.", "existing"]],
    rules: [["Rules on the map", "Windows with a rule show a badge while App rules is selected.", "new"]],
    events: [["Events", "Unchanged, now in the right pane.", "existing"]],
    "dlg-new": [["New Workspace", "Kept from the Opus study: one screen with the next free key filled in, and Step by step… for people who want to see each choice.", "existing"], ["Display without sharing", "The every-computer and only-this-Mac choice is gone: settings apply to this Mac.", "changed"], ["Simpler keys step", "One keyboard and one choice: pick a free number. Both keys follow from it. No Switch, Send and follow, Step and Windows tabs, and no recorder; record other keys later in the Workspace’s pane.", "changed"]],
  };
  function notesHTML() {
    const key = S.dialog?.type === "new" ? "dlg-new" : parse().kind;
    const list = NOTES[key] ?? NOTES.desktop;
    return `<h2>Notes on what you’re looking at</h2>${list.map(([t, b, s]) => `<div class="note"><b>${t}</b><p>${b}</p><span class="st ${s}">${s}</span></div>`).join("")}`;
  }

  // ---------- render ----------
  function studyHTML() {
    const theme = root.dataset.theme;
    return `<span class="grp"><b>Customise · final</b></span>
      <span class="grp">Theme ${seg("theme", theme, [["light", "Light"], ["dark", "Dark"]])}</span>
      <span class="grp">Scenario ${seg("scenario", S.scenario, [["two", "Two displays"], ["four", "Four displays"], ["unplugged", "HISENSE unplugged"], ["first", "First run"], ["paused", "Paused"]])}</span>
      <span class="grp">Platform ${seg("platform", S.platform, [["mac", "macOS"], ["windows", "Windows"], ["linux", "Linux"]])}</span>
      <span class="grp">Window ${seg("narrow", String(S.narrow), [["false", "Wide"], ["true", "Narrow"]])}</span>
      <span class="spacer"></span><a href="README.md">README and plan</a><a href="../README.md">All studies</a><button type="button" class="btn sm" data-act="reset">Reset</button>`;
  }
  function winHTML() {
    const isFolded = folded || S.narrow;
    const p = parse();
    const paneClosed = S.narrow && p.kind === "desktop";
    let menu = "";
    if (S.menu) menu = `<div class="pop" role="menu" style="left:${S.menu.x}px;top:${S.menu.y}px">${MENUS[S.menu.id](S.menu.arg)}</div>`;
    const dialog = S.dialog ? DIALOGS[S.dialog.type](S.dialog) : "";
    const toast = S.toast ? `<div class="toast" role="status"><span>${esc(S.toast.text)}</span>${S.toast.undo ? `<button type="button" data-act="undo">Undo</button>` : ""}</div>` : "";
    const zone = S.ws.length ? `${connected().length} ${connected().length === 1 ? "display" : "displays"} · ${esc(mainDisplay().name)} is main` : "Your displays, before you make any Workspaces";
    return `<div class="win f">${toolbarHTML()}${stripHTML()}
      <div class="app"><div class="fbody ${isFolded ? "folded" : ""}" style="--rw:${rightWidth}px">
        ${railHTML()}<div class="vline"></div>
        <section class="centre f" aria-label="Your desktop"><div class="zone-head"><h2>Your desktop <span class="faint">${zone}</span></h2>${p.kind !== "desktop" && p.kind !== "guide" ? `<button type="button" class="btn ghost sm" data-sel="${S.ws.length ? "desktop" : "guide"}">Clear selection</button>` : ""}</div>
          <div class="stage f" id="stage"><div id="mapslot">${mapHTML()}</div>${keysHTML()}<p class="maphint">${ic("ic-info", "sm")}<span>Select the bar, a number or reading on it, the highlighted window, the other windows or a display. The windows are samples that show your layout. Drag a Workspace under another display to move it.</span></p><div class="ftip" id="tip" hidden></div></div>
        </section>
        <div class="rz" role="separator" aria-orientation="vertical" aria-label="Resize the right pane" aria-valuemin="300" aria-valuemax="560" aria-valuenow="${rightWidth}" tabindex="0" id="rz"></div>
        <aside class="insp f ${paneClosed ? "closed" : ""}" aria-label="Selection" id="pane">${paneHTML()}</aside>
      </div></div>${menu}${dialog}${toast}</div>`;
  }
  function render() {
    const active = document.activeElement;
    const sig = active && active !== document.body ? ["data-act", "data-sel", "data-arg", "data-row"].map((a) => (active.hasAttribute(a) ? `[${a}="${CSS.escape(active.getAttribute(a))}"]` : "")).join("") : "";
    const paneScroll = document.getElementById("pane")?.scrollTop ?? 0;
    const lastSel = render.lastSel;
    document.getElementById("study").innerHTML = studyHTML();
    const frame = document.getElementById("frame");
    frame.className = `fframe ${S.narrow ? "narrow" : ""}`;
    frame.innerHTML = winHTML();
    document.getElementById("notes").innerHTML = notesHTML();
    if (lastSel === S.sel) document.getElementById("pane").scrollTop = paneScroll;
    render.lastSel = S.sel;
    if (fit()) renderMap();
    if (S.dialog) {
      const input = frame.querySelector(".dlg input[type=text]");
      if (input && render.lastDialog !== S.dialog) { input.focus(); input.setSelectionRange(input.value.length, input.value.length); }
      else if (sig) frame.querySelector(`.dlg ${sig}`)?.focus();
      else if (render.lastDialog !== S.dialog) frame.querySelector(".dlg [data-act=close]")?.focus();
      render.lastDialog = S.dialog;
    } else {
      render.lastDialog = null;
      if (sig) (frame.querySelector(sig) ?? document.querySelector(`#study ${sig}`))?.focus?.({ preventScroll: true });
    }
  }
  const renderMap = () => { document.getElementById("mapslot").innerHTML = mapHTML(); };
  // The map fills the centre: displays grow or shrink with the space the
  // list and the right pane leave.
  function fit() {
    const slot = document.getElementById("mapslot");
    if (!slot) return false;
    const ds = connected();
    const want = ds.reduce((n, d) => n + d.w, 0) + 44 * Math.max(0, ds.length - 1) + 90;
    const k = Math.max(0.42, Math.min(1.3, slot.clientWidth / want));
    if (Math.abs(k - K) < 0.02) return false;
    K = k;
    return true;
  }
  new ResizeObserver(() => { if (fit()) renderMap(); }).observe(document.getElementById("frame"));

  // ---------- actions ----------
  const select_ = (sel) => { S.sel = sel; S.menu = null; S.rec = null; render(); };
  function toast(text, undoFn = null) {
    S.toast = { text, undo: !!undoFn };
    undo = undoFn;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { S.toast = null; undo = null; render(); }, 5000);
  }
  function openNew(arg = "") {
    const [k, v] = arg.split(":");
    const free = freeDigit();
    S.dialog = { type: "new", step: 0, name: "", colour: "auto", display: k === "display" ? v : "main", place: "end", keys: !!free, key: k === "key" ? v : free };
    S.menu = null;
    render();
  }
  function moveWs(id, target) {
    const w = wsById(id);
    if (!w || resolved(w) === target && w.display === target) return;
    const before = w.display;
    w.display = target;
    S.sel = `ws:${id}`;
    toast(`Moved ${w.name} to ${disp(target).name}.`, () => { w.display = before; });
    render();
  }
  function create() {
    const D = S.dialog;
    const name = D.name.trim();
    if (!name || nameProblem(name)) return;
    const w = { id: `${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}-${Date.now() % 10000}`, name, colour: D.colour, display: D.display, key: D.keys ? D.key : null, windows: [], enter: [], leave: [], benches: [] };
    if (D.place === "start") S.ws.unshift(w);
    else if (D.place.startsWith("after:")) S.ws.splice(S.ws.indexOf(wsById(D.place.slice(6))) + 1, 0, w);
    else S.ws.push(w);
    S.dialog = null;
    if (S.sel !== "guide") S.sel = `ws:${w.id}`;
    toast(`Created ${name}.`);
    render();
  }

  function act(name, arg, el, event) {
    const D = S.dialog;
    switch (name) {
      case "theme": root.dataset.theme = arg; document.body.className = arg; break;
      case "scenario": S = fresh(arg, S); break;
      case "platform": S.platform = arg; if (arg !== "mac" && (parse().kind === "bar" || parse().kind === "part")) S.sel = "desktop"; break;
      case "narrow": S.narrow = arg === "true"; break;
      case "reset": S = fresh(S.scenario, S); break;
      case "fold": folded = !folded; store.set("folded", folded); break;
      case "new": openNew(arg); return;
      case "menu": {
        const win = el.closest(".win").getBoundingClientRect();
        const b = el.getBoundingClientRect();
        const [id, a] = arg.split(/:(.*)/s);
        if (S.menu?.id === id && S.menu.arg === a) { S.menu = null; break; }
        S.menu = { id, arg: a, x: Math.min(b.left - win.left, win.width - 240), y: b.bottom - win.top + 4 };
        break;
      }
      case "close": S.dialog = null; break;
      case "scrim": if (event.target === el) S.dialog = null; else return; break;
      case "dialog": {
        S.menu = null;
        const [type, a, b] = arg.split(":");
        if (type === "rename") S.dialog = { type, id: a, name: wsById(a).name };
        else if (type === "remove") S.dialog = { type, id: a, dest: S.ws.find((x) => x.id !== a)?.id };
        else if (type === "action") S.dialog = { type, trigger: a, id: b, kind: "command", value: "" };
        else if (type === "rule") S.dialog = { type, app: a, rule: "float", ws: S.ws[0]?.id };
        else if (type === "widgets") S.dialog = { type, id: a };
        else if (type === "look") S.dialog = { type, tab: a || "layout" };
        else if (type === "focus") S.dialog = { type, tab: a || "shape" };
        else if (type === "newlook") S.dialog = { type, name: "", from: S.bar.look };
        else if (type === "forget" || type === "zones") S.dialog = { type, id: a };
        else S.dialog = { type };
        break;
      }
      case "toast": S.menu = null; toast(arg); break;
      case "undo": undo?.(); undo = null; S.toast = null; break;
      case "manage": S.managing = arg; S.menu = null; if (arg === "off") toast("Window management is off."); break;
      case "restore-do": S.dialog = null; S.managing = "off"; toast("Restored window positions."); break;
      case "guide-show": S.guideHidden = false; S.menu = null; S.sel = "guide"; break;
      case "guide-hide": S.guideHidden = true; S.sel = "desktop"; if (guideDone() < 5) toast("Reopen the guide from More → Show setup guide."); break;
      case "switch": { const w = wsById(arg); const d = resolved(w); S.current[d] = w.id; S.focusDisplay = d; break; }
      case "move": { const i = S.ws.findIndex((w) => w.id === arg.split(":")[0]); const j = i + Number(arg.split(":")[1]); [S.ws[i], S.ws[j]] = [S.ws[j], S.ws[i]]; if (S.matchDigits) S.ws.forEach((w, k) => { if (w.key && k < 10) w.key = DIGITS[k]; }); S.menu = null; break; }
      case "ws-colour": wsById(parse().a).colour = arg === "auto" ? "auto" : Number(arg); break;
      case "ws-display": { const w = wsById(parse().a); const before = w.display; w.display = el.value; toast(`${w.name} now shows on ${displayName(el.value)}.`, () => { w.display = before; }); break; }
      case "rec": S.rec = S.rec === arg ? null : arg; break;
      case "give-key": wsById(arg).key = freeDigit(); break;
      case "act-remove": { const w = wsById(parse().a); const [t, i] = arg.split(":"); const [gone] = w[t].splice(Number(i), 1); toast(`Removed ${gone.title}.`, () => { w[t].splice(Number(i), 0, gone); }); break; }
      case "rename-save": { const w = wsById(D.id); const old = w.name; w.name = D.name.trim(); S.dialog = null; toast(`Renamed ${old} to ${w.name}.`); break; }
      case "remove-do": { const w = wsById(D.id); const i = S.ws.indexOf(w); S.ws.splice(i, 1); S.dialog = null; S.sel = "desktop"; Object.keys(S.current).forEach((k) => { if (S.current[k] === w.id) S.current[k] = D.dest; }); toast(`Removed ${w.name}.`); break; }
      case "action-add": { const w = wsById(D.id); const v = D.value || { bench: "Coding", app: "Music", command: "echo hello", url: "https://example.com" }[D.kind]; w[D.trigger].push({ kind: D.kind, title: { command: "Run a command", bench: `Switch to Bench ${v}`, app: `Open ${v}`, url: "Open a URL" }[D.kind], detail: v }); S.dialog = null; toast("Action added."); break; }
      case "rule-add": { const app = D.app || "Music"; S.rules = S.rules.filter((r) => r.app !== app); S.rules.push({ app, rule: D.rule, ws: D.rule === "ws" ? D.ws : undefined }); S.dialog = null; toast(`Added a rule for ${app}.`); break; }
      case "rule-remove": { const r = ruleFor(arg); S.rules = S.rules.filter((x) => x !== r); toast(`Removed the rule for ${arg}.`, () => { S.rules.push(r); }); break; }
      case "keyview": S.keyView = arg; break;
      case "match-digits": S.matchDigits = !S.matchDigits; break;
      case "suggest-do": S.ws.forEach((w, i) => { if (!w.key && i < 10 && !S.ws.some((x) => x.key === DIGITS[i])) w.key = DIGITS[i]; }); S.dialog = null; toast("Added the suggested keys."); break;
      case "clear-keys-do": { const keys = S.ws.map((w) => w.key); S.ws.forEach((w) => { w.key = null; }); S.dialog = null; toast("Cleared Workspace keys.", () => { S.ws.forEach((w, i) => { w.key = keys[i]; }); }); break; }
      case "bar-on": S.bar.on = !S.bar.on; break;
      case "bar-look": if (el.value === "__new") S.dialog = { type: "newlook", name: "", from: S.bar.look }; else S.bar.look = el.value; break;
      case "dup-look": { let n = `${S.bar.look} copy`; let i = 2; while (S.bar.looks.includes(n)) n = `${S.bar.look} copy ${i++}`; S.bar.looks.push(n); S.bar.look = n; toast(`Duplicated as ${n}.`); break; }
      case "delete-look": { const l = S.bar.look; S.bar.looks = S.bar.looks.filter((x) => x !== l); S.bar.look = "Default"; S.menu = null; toast(`Deleted ${l}. The bar uses Default.`); break; }
      case "newlook-save": S.bar.looks.push(D.name.trim()); S.bar.look = D.name.trim(); S.dialog = null; break;
      case "bar-theme": S.bar.theme = arg; break;
      case "bar-current": S.bar.current = arg; break;
      case "bar-position": S.bar.position = arg; break;
      case "bar-notch": S.bar.notch = arg; break;
      case "bar-layout": S.bar.layout[el.dataset.arg] = el.value; break;
      case "look": S.look[el.dataset.key] = arg; break;
      case "look-sw": S.look[el.dataset.key] = !S.look[el.dataset.key]; break;
      case "look-tab": D.tab = arg; break;
      case "widget-hide": case "widget-toggle": {
        const [d, w] = arg.split(":");
        const list = S.bar.widgets[d];
        if (list.includes(w)) { S.bar.widgets[d] = list.filter((x) => x !== w); if (name === "widget-hide") { S.sel = `bar:${d}`; toast(`Hid ${WIDGETS[w].label} on ${disp(d).name}.`, () => { S.bar.widgets[d] = list; S.sel = `part:${d}:${w}`; }); } }
        else S.bar.widgets[d] = [...list, w];
        break;
      }
      case "widget-move": {
        const [d, w, dir] = arg.split(":");
        const list = S.bar.widgets[d];
        const side = WIDGETS[w].side;
        const same = list.filter((x) => WIDGETS[x].side === side);
        const i = same.indexOf(w), j = i + Number(dir);
        [same[i], same[j]] = [same[j], same[i]];
        S.bar.widgets[d] = side === "left" ? [...same, ...list.filter((x) => WIDGETS[x].side !== side)] : [...list.filter((x) => WIDGETS[x].side !== side), ...same];
        break;
      }
      case "provider-add": S.bar.providers.push(arg); S.menu = null; break;
      case "provider-remove": S.bar.providers = S.bar.providers.filter((p) => p !== arg); break;
      case "ai-interval": S.bar.interval = el.value; break;
      case "focus-on": S.focus.on = !S.focus.on; break;
      case "focus-style": S.focus.style = arg; S.focus.on = true; break;
      case "focus-colour": S.focus.colour = arg; break;
      case "focus-custom": S.focus.custom = el.value; break;
      case "focus-tab": D.tab = arg; break;
      case "focus-sw": S.focus[el.dataset.key] = !S.focus[el.dataset.key]; break;
      case "focus-seg": S.focus[el.dataset.key] = arg; break;
      case "layout": {
        const did = el.dataset.key;
        if (!did) { S.space.layout = arg; break; }
        if (!S.space.own[did]) S.space.own[did] = { inner: S.space.inner, outer: S.space.outer, layout: S.space.layout };
        S.space.own[did].layout = arg;
        if (arg === "zones") S.space.own[did].zones ??= "priority";
        break;
      }
      case "zones-tpl": S.space.own[el.dataset.key].zones = arg; break;
      case "forget-do": {
        const d = disp(D.id);
        S.forgotten.push(D.id);
        delete S.space.own[D.id];
        S.ws.forEach((w) => { if (w.display === D.id) w.display = "main"; });
        S.dialog = null; S.sel = "desktop";
        toast(`Forgot ${d.name}. Its Workspaces use the main display.`);
        break;
      }
      case "animate": S.space.animate = !S.space.animate; break;
      case "anim-easing": S.space.easing = el.value; break;
      case "own-gaps": if (S.space.own[arg]) delete S.space.own[arg]; else S.space.own[arg] = { inner: S.space.inner, outer: S.space.outer, layout: S.space.layout }; break;
      // dialog fields
      case "dlg-colour": D.colour = arg === "auto" ? "auto" : Number(arg); break;
      case "dlg-display": D.display = el.value; break;
      case "dlg-display-card": D.display = arg; break;
      case "dlg-place": D.place = el.value; break;
      case "dlg-keys": D.keys = !D.keys; break;
      case "dlg-key": D.key = arg; D.keys = true; break;
      case "dlg-nokeys": D.keys = false; break;
      case "dlg-step": D.step = Number(arg); break;
      case "dlg-kind": D.kind = arg; D.value = ""; break;
      case "dlg-value-sel": D.value = el.value; return;
      case "dlg-app": D.app = el.value; return;
      case "dlg-rule": D.rule = arg; break;
      case "dlg-rule-ws": D.ws = el.value; return;
      case "dlg-dest": D.dest = el.value; return;
      case "dlg-from": D.from = el.value; return;
      case "create": create(); return;
      default: return;
    }
    render();
  }

  // Text and range inputs change state without rebuilding the page, so the
  // field keeps focus and a slider keeps its drag.
  function input(name, el) {
    const D = S.dialog;
    const out = el.parentElement.querySelector("output");
    const unit = out?.textContent.replace(/^[\d.]+/, "") ?? "";
    switch (name) {
      case "dlg-name": {
        D.name = el.value;
        const except = D.type === "rename" ? D.id : undefined;
        const prob = D.type === "newlook" ? "" : nameProblem(D.name, except);
        const msg = document.getElementById("dlg-msg");
        if (msg) { msg.hidden = !prob; msg.textContent = prob; }
        const nm = D.name.trim() || "Workspace";
        document.querySelectorAll(".dlg #dlg-create, .dlg [data-act=create]").forEach((b) => { b.disabled = !D.name.trim() || !!prob; if (D.type === "new" && b.id === "dlg-create") b.textContent = `Create ${nm}`; });
        document.querySelectorAll(".dlg .nm").forEach((n) => { n.textContent = nm; });
        const auto = document.getElementById("dlg-auto");
        if (auto) auto.textContent = autoNote(D);
        return;
      }
      case "dlg-value": D.value = el.value; return;
      case "event": S.events[el.dataset.arg] = el.value; return;
      case "focus-skip": S.focus.skip = el.value; return;
      case "focus-custom": S.focus.custom = el.value; renderMap(); return;
      case "gap-inner": case "gap-outer": {
        const key = name === "gap-inner" ? "inner" : "outer";
        const d = el.dataset.arg;
        if (d && S.space.own[d]) S.space.own[d][key] = Number(el.value); else S.space[key] = Number(el.value);
        if (out) out.textContent = `${el.value}${unit}`;
        renderMap();
        return;
      }
      case "look-range": S.look[el.dataset.key] = Number(el.value); if (out) out.textContent = `${el.value}${unit}`; return;
      case "focus-range": S.focus[el.dataset.key] = Number(el.value); if (out) out.textContent = `${el.value}${unit}`; return;
      case "anim-duration": S.space.duration = Number(el.value); if (out) out.textContent = `${el.value}${unit}`; return;
      default:
    }
  }

  // ---------- events ----------
  document.addEventListener("click", (event) => {
    const t = event.target;
    if (!(t instanceof Element)) return;
    if (S.menu && !t.closest(".pop") && !t.closest('[data-act="menu"]')) { S.menu = null; if (!t.closest("[data-act],[data-sel]")) { render(); return; } }
    const a = t.closest("[data-act]");
    if (a && !a.disabled && !(a.matches("select, input"))) {
      if (a.dataset.act === "scrim" && t !== a) return;
      event.preventDefault();
      act(a.dataset.act, a.dataset.arg ?? "", a, event);
      return;
    }
    const s = t.closest("[data-sel]");
    if (s) { event.preventDefault(); select_(s.dataset.sel); }
  });
  document.addEventListener("change", (event) => {
    const el = event.target;
    if (el.matches("select[data-act], input[type=color][data-act]")) act(el.dataset.act, el.dataset.arg ?? "", el, event);
    else if (el.matches("input[type=range][data-act]")) render();
  });
  document.addEventListener("input", (event) => {
    const el = event.target;
    if (el.matches("input[data-act]")) input(el.dataset.act, el);
  });
  document.addEventListener("keydown", (event) => {
    const t = event.target;
    if (S.rec && /^[0-9]$/.test(event.key)) {
      const w = wsById(S.rec);
      const other = S.ws.find((x) => x.key === event.key && x !== w);
      if (other) toast(`⌥ ${event.key} already switches to ${other.name}.`);
      else w.key = event.key;
      S.rec = null; render(); event.preventDefault(); return;
    }
    if (event.key === "Escape") {
      if (S.rec) S.rec = null;
      else if (S.menu) S.menu = null;
      else if (S.dialog) S.dialog = null;
      else if (S.sel !== "desktop" && S.sel !== "guide") S.sel = S.ws.length ? "desktop" : "guide";
      else return;
      render(); return;
    }
    if (event.key === "Enter" && S.dialog && t.matches?.(".dlg input[type=text]")) {
      document.querySelector(".dlg #dlg-create:not(:disabled)")?.click(); return;
    }
    if ((event.key === "Enter" || event.key === " ") && t.matches?.("[role=option],[role=button][data-sel]")) { event.preventDefault(); select_(t.dataset.sel); return; }
    if (t.matches?.("[role=option][data-row]") && event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      const i = S.ws.findIndex((w) => w.id === t.dataset.row), j = i + (event.key === "ArrowUp" ? -1 : 1);
      if (j < 0 || j >= S.ws.length) return;
      event.preventDefault(); act("move", `${t.dataset.row}:${event.key === "ArrowUp" ? -1 : 1}`, t, event); return;
    }
    if (t.matches?.("[role=option][data-row]") && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      event.preventDefault();
      const rows = [...document.querySelectorAll("[role=option][data-row]")];
      rows[rows.indexOf(t) + (event.key === "ArrowUp" ? -1 : 1)]?.focus();
      return;
    }
    if (t.id === "rz" && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
      event.preventDefault();
      setWidth(rightWidth + (event.key === "ArrowLeft" ? 16 : -16));
    }
  });

  // The right pane's handle.
  function setWidth(w) {
    rightWidth = Math.round(Math.min(560, Math.max(300, w)));
    const body = document.querySelector(".fbody");
    body?.style.setProperty("--rw", `${rightWidth}px`);
    document.getElementById("rz")?.setAttribute("aria-valuenow", rightWidth);
    store.set("rw", rightWidth);
  }
  document.addEventListener("pointerdown", (event) => {
    const rz = event.target.closest?.("#rz");
    if (!rz) return;
    event.preventDefault();
    rz.setPointerCapture(event.pointerId);
    rz.classList.add("active");
    const startX = event.clientX, start = rightWidth;
    const move = (e) => setWidth(start - (e.clientX - startX));
    const up = () => { rz.classList.remove("active"); rz.removeEventListener("pointermove", move); rz.removeEventListener("pointerup", up); };
    rz.addEventListener("pointermove", move);
    rz.addEventListener("pointerup", up);
  });
  document.addEventListener("dblclick", (event) => { if (event.target.closest?.("#rz")) setWidth(352); });

  // Drag a Workspace to another display, or to another place in the list.
  let dragging = null;
  document.addEventListener("dragstart", (event) => {
    const el = event.target.closest?.("[data-drag]");
    if (!el) return;
    dragging = el.dataset.drag;
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", dragging);
    el.classList.add("drag");
  });
  document.addEventListener("dragover", (event) => {
    if (!dragging) return;
    const shelf = event.target.closest?.("[data-shelf]");
    const row = event.target.closest?.("[data-row]");
    document.querySelectorAll(".shelf.drop, .drop-before").forEach((x) => x.classList.remove("drop", "drop-before"));
    if (shelf) { event.preventDefault(); shelf.classList.add("drop"); }
    else if (row && row.dataset.row !== dragging) { event.preventDefault(); row.classList.add("drop-before"); }
  });
  document.addEventListener("drop", (event) => {
    if (!dragging) return;
    const shelf = event.target.closest?.("[data-shelf]");
    const row = event.target.closest?.("[data-row]");
    event.preventDefault();
    const id = dragging; dragging = null;
    if (shelf) { moveWs(id, shelf.dataset.shelf); return; }
    if (row && row.dataset.row !== id) {
      const w = wsById(id);
      S.ws.splice(S.ws.indexOf(w), 1);
      S.ws.splice(S.ws.indexOf(wsById(row.dataset.row)), 0, w);
      if (S.matchDigits) S.ws.forEach((x, k) => { if (x.key && k < 10) x.key = DIGITS[k]; });
      toast(`Moved ${w.name} to position ${order(w)}.`);
      render();
    }
  });
  document.addEventListener("dragend", () => { dragging = null; document.querySelectorAll(".drag, .shelf.drop, .drop-before").forEach((x) => x.classList.remove("drag", "drop", "drop-before")); });

  // Name each part of the map on hover, as the Leader Cuts keyboard does.
  document.addEventListener("pointerover", (event) => {
    const tip = document.getElementById("tip");
    if (!tip) return;
    const el = event.target.closest?.("#stage [data-label]");
    if (!el) { tip.hidden = true; return; }
    const stage = document.getElementById("stage").getBoundingClientRect();
    const r = el.getBoundingClientRect();
    tip.textContent = el.dataset.label;
    tip.style.left = `${r.left - stage.left + r.width / 2}px`;
    tip.style.top = `${Math.max(r.top - stage.top, 26)}px`;
    tip.hidden = false;
  });

  const q = new URLSearchParams(location.search);
  if (q.get("sel")) S.sel = q.get("sel");
  if (q.get("narrow")) S.narrow = true;
  if (q.get("platform")) S.platform = q.get("platform");
  render();
  if (q.get("dialog") === "new") openNew(q.get("arg") || "");
  else if (q.get("dialog")) act("dialog", q.get("dialog"), document.body, new Event("x"));
  if (q.get("step") && S.dialog) { S.dialog.step = Number(q.get("step")); if (q.get("name")) S.dialog.name = q.get("name"); render(); }
})();
