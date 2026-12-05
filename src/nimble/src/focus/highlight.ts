export type Mark = "frame" | "aura" | "corners" | "tag" | "none";
export type Placement = "outside" | "inside" | "center";
export type Motion = "jump" | "glide" | "flash";

export interface HighlightSettings {
  enabled: boolean;
  mark: Mark;
  color: string;
  blend: number;
  width: number;
  opacity: number;
  roundness: "auto" | number;
  placement: Placement;
  dimOthers: number;
  motion: Motion;
  signals: boolean;
  hideInFullScreen: boolean;
  hideWhileMoving: boolean;
  ignore: string[];
  presets: SavedPreset[];
  custom: Look | null;
}

export const LOOK_KEYS = ["mark", "color", "blend", "width", "opacity", "roundness", "placement", "dimOthers", "motion"] as const;
export type Look = Pick<HighlightSettings, (typeof LOOK_KEYS)[number]>;

export interface SavedPreset extends Look {
  name: string;
}

export interface HighlightRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface HighlightState {
  visible: boolean;
  rect: HighlightRect | null;
  settings: HighlightSettings;
  deskColor: string | null;
  signal: "leader" | "paused" | null;
  solid: boolean;
  dim: boolean;
  moving?: boolean;
  mark?: boolean;
  fill?: number | null;
  label?: string;
  serial: number;
}

export type Backend = "macos" | "windows" | "x11" | "wayland" | "none";
export type Compositor = "hyprland" | "sway" | "niri" | "other";

export interface HighlightSupport {
  backend: Backend;
  compositor: Compositor | null;
  composited: boolean;
}

const FRAME: Look = { mark: "frame", color: "accent", blend: 0, width: 2, opacity: 100, roundness: 16, placement: "outside", dimOthers: 0, motion: "jump" };

export const DEFAULT_HIGHLIGHT: HighlightSettings = {
  enabled: false,
  ...FRAME,
  signals: true,
  hideInFullScreen: true,
  hideWhileMoving: false,
  ignore: [],
  presets: [],
  custom: null,
};

export type PresetId = "frame" | "aura" | "spotlight" | "corners" | "tag" | "flash";

export interface Preset {
  id: PresetId;
  name: string;
  hint: string;
  look: Look;
}

export const PRESETS: Preset[] = [
  { id: "frame", name: "Frame", hint: "A thin line around the window.", look: FRAME },
  { id: "aura", name: "Aura", hint: "A soft glow that spills past the edge.", look: { ...FRAME, mark: "aura", width: 4, opacity: 65 } },
  { id: "spotlight", name: "Spotlight", hint: "A hairline, with every other window dimmed.", look: { ...FRAME, width: 1, opacity: 60, dimOthers: 45 } },
  { id: "corners", name: "Corners", hint: "Brackets at the corners, in the Workspace colour.", look: { ...FRAME, mark: "corners", width: 3, color: "desk" } },
  { id: "tag", name: "Tag", hint: "A thin line with a tab in the Workspace colour.", look: { ...FRAME, mark: "tag", color: "desk" } },
  { id: "flash", name: "Flash", hint: "A bold frame that pulses when focus moves.", look: { ...FRAME, width: 5, motion: "flash" } },
];

export const MAX_PRESET_NAME = 32;

export function lookOf(settings: Look): Look {
  return Object.fromEntries(LOOK_KEYS.map((key) => [key, settings[key]])) as unknown as Look;
}

export function sameLook(a: Look, b: Look): boolean {
  return LOOK_KEYS.every((key) => a[key] === b[key]);
}

export type Choice = { kind: "preset"; id: PresetId } | { kind: "saved"; name: string } | { kind: "custom" };

function presetFor(settings: HighlightSettings, look: Look): Choice | null {
  const builtIn = PRESETS.find((preset) => sameLook(preset.look, look));
  if (builtIn) return { kind: "preset", id: builtIn.id };
  const saved = settings.presets.find((preset) => sameLook(preset, look));
  return saved ? { kind: "saved", name: saved.name } : null;
}

export function currentChoice(settings: HighlightSettings): Choice {
  return presetFor(settings, settings) ?? { kind: "custom" };
}

export function customLook(settings: HighlightSettings): Look | null {
  if (!presetFor(settings, settings)) return lookOf(settings);
  return settings.custom && !presetFor(settings, settings.custom) ? settings.custom : null;
}

export function applyLook(settings: HighlightSettings, look: Look): HighlightSettings {
  return { ...settings, ...lookOf(look) };
}

export function applyPreset(settings: HighlightSettings, id: PresetId): HighlightSettings {
  const preset = PRESETS.find((p) => p.id === id);
  return preset ? applyLook(settings, preset.look) : settings;
}

export function tune(settings: HighlightSettings, change: Partial<Look>): HighlightSettings {
  const next = { ...settings, ...change };
  return { ...next, custom: lookOf(next) };
}

export function presetNameProblem(name: string): string | null {
  const trimmed = name.trim();
  if (!trimmed) return "Give the preset a name.";
  if (trimmed.length > MAX_PRESET_NAME) return `Keep the name to ${MAX_PRESET_NAME} characters.`;
  if (PRESETS.some((preset) => preset.name.toLowerCase() === trimmed.toLowerCase())) return `${trimmed} is a built-in preset. Choose another name.`;
  return null;
}

export function savePreset(settings: HighlightSettings, name: string): HighlightSettings {
  const trimmed = name.trim();
  if (presetNameProblem(trimmed)) return settings;
  const others = settings.presets.filter((preset) => preset.name.toLowerCase() !== trimmed.toLowerCase());
  return { ...settings, presets: [...others, { name: trimmed, ...lookOf(settings) }], custom: null };
}

export function deletePreset(settings: HighlightSettings, name: string): HighlightSettings {
  const presets = settings.presets.filter((preset) => preset.name !== name);
  const next = { ...settings, presets };
  return presetFor(next, next) ? next : { ...next, custom: lookOf(next) };
}

const MARKS: Mark[] = ["frame", "aura", "corners", "tag", "none"];
const PLACEMENTS: Placement[] = ["outside", "inside", "center"];
const MOTIONS: Motion[] = ["jump", "glide", "flash"];
const HEX = /^#[0-9a-f]{6}$/i;

function clamp(value: unknown, min: number, max: number, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? Math.min(max, Math.max(min, Math.round(value))) : fallback;
}

function oneOf<T extends string>(value: unknown, options: T[], fallback: T): T {
  return options.includes(value as T) ? (value as T) : fallback;
}

export function validColor(color: string): boolean {
  return color === "accent" || color === "system" || color === "desk" || HEX.test(color);
}

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

function normaliseLook(raw: Record<string, unknown>): Look {
  const d = DEFAULT_HIGHLIGHT;
  return {
    mark: oneOf(raw.mark, MARKS, d.mark),
    color: typeof raw.color === "string" && validColor(raw.color) ? raw.color.toLowerCase() : d.color,
    blend: clamp(raw.blend, 0, 100, d.blend),
    width: clamp(raw.width, 1, 12, d.width),
    opacity: clamp(raw.opacity, 10, 100, d.opacity),
    roundness: typeof raw.roundness === "number" ? clamp(raw.roundness, 0, 24, 0) : raw.roundness === "auto" ? "auto" : d.roundness,
    placement: oneOf(raw.placement, PLACEMENTS, d.placement),
    dimOthers: clamp(raw.dimOthers, 0, 60, d.dimOthers),
    motion: oneOf(raw.motion, MOTIONS, d.motion),
  };
}

function normalisePresets(value: unknown): SavedPreset[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const presets: SavedPreset[] = [];
  for (const item of value) {
    const raw = record(item);
    const name = typeof raw.name === "string" ? raw.name.trim() : "";
    if (presetNameProblem(name) || seen.has(name.toLowerCase())) continue;
    seen.add(name.toLowerCase());
    presets.push({ name, ...normaliseLook(raw) });
  }
  return presets;
}

export function normalise(value: unknown): HighlightSettings {
  const raw = record(value);
  const d = DEFAULT_HIGHLIGHT;
  return {
    enabled: typeof raw.enabled === "boolean" ? raw.enabled : d.enabled,
    ...normaliseLook(raw),
    signals: typeof raw.signals === "boolean" ? raw.signals : d.signals,
    hideInFullScreen: typeof raw.hideInFullScreen === "boolean" ? raw.hideInFullScreen : d.hideInFullScreen,
    hideWhileMoving: typeof raw.hideWhileMoving === "boolean" ? raw.hideWhileMoving : d.hideWhileMoving,
    ignore: Array.isArray(raw.ignore) ? raw.ignore.filter((item): item is string => typeof item === "string" && item.trim() !== "").map((item) => item.trim()) : d.ignore,
    presets: normalisePresets(raw.presets),
    custom: raw.custom && typeof raw.custom === "object" && !Array.isArray(raw.custom) ? normaliseLook(record(raw.custom)) : null,
  };
}

export function markColor(settings: HighlightSettings, deskColor: string | null, signal: HighlightState["signal"] = null): string {
  if (settings.signals && signal === "leader") return "var(--signal)";
  if (settings.color === "accent") return "var(--accent)";
  if (settings.color === "system") return "AccentColor";
  if (settings.color === "desk") return deskColor ?? "var(--accent)";
  return settings.color;
}

export function radius(settings: HighlightSettings, platform: string): number {
  if (settings.roundness !== "auto") return settings.roundness;
  if (platform === "macos") return 10;
  if (platform === "windows") return 8;
  return 6;
}

export function parseIgnore(text: string): string[] {
  return [...new Set(text.split(/[\n,]/).map((item) => item.trim()).filter(Boolean))];
}

export function hexOf(color: string): string {
  return HEX.test(color) ? color.toLowerCase() : "#4b62e3";
}

export function waylandSnippet(compositor: Compositor | null, settings: HighlightSettings): string | null {
  const hex = HEX.test(settings.color) ? settings.color.slice(1).toLowerCase() : "4b62e3";
  const alpha = Math.round((settings.opacity / 100) * 255).toString(16).padStart(2, "0");
  const width = settings.width;
  const round = settings.roundness === "auto" ? 8 : settings.roundness;
  switch (compositor) {
    case "hyprland":
      return [
        "# ~/.config/hypr/hyprland.conf",
        "general {",
        `    border_size = ${width}`,
        `    col.active_border = rgba(${hex}${alpha})`,
        "    col.inactive_border = rgba(00000000)",
        "}",
        "decoration {",
        `    rounding = ${round}`,
        settings.dimOthers > 0 ? `    dim_inactive = true\n    dim_strength = ${(settings.dimOthers / 100).toFixed(2)}` : "    dim_inactive = false",
        "}",
      ].join("\n");
    case "sway":
      return [
        "# ~/.config/sway/config",
        `default_border pixel ${width}`,
        `client.focused #${hex} #${hex} #ffffff #${hex} #${hex}`,
        "client.unfocused #00000000 #00000000 #ffffff #00000000 #00000000",
      ].join("\n");
    case "niri":
      return [
        "// ~/.config/niri/config.kdl",
        "layout {",
        "    focus-ring {",
        `        width ${width}`,
        `        active-color "#${hex}${alpha}"`,
        "    }",
        "}",
      ].join("\n");
    default:
      return null;
  }
}

export const COMPOSITOR_NAMES: Record<Compositor, string> = { hyprland: "Hyprland", sway: "sway", niri: "niri", other: "This compositor" };

export const PREVIEW_SIZE = { width: 446, height: 260 };

export function previewRects(width: number, height: number): { focused: HighlightRect; other: HighlightRect } {
  const sx = width / PREVIEW_SIZE.width;
  const sy = height / PREVIEW_SIZE.height;
  const scale = (rect: HighlightRect): HighlightRect => ({
    x: Math.round(rect.x * sx),
    y: Math.round(rect.y * sy),
    width: Math.round(rect.width * sx),
    height: Math.round(rect.height * sy),
  });
  return { focused: scale({ x: 70, y: 58, width: 270, height: 160 }), other: scale({ x: 236, y: 26, width: 210, height: 130 }) };
}

export function controlsFor(look: Look): { mark: boolean; blend: boolean; dimming: boolean } {
  return {
    mark: look.mark !== "none",
    blend: look.mark === "frame" || look.mark === "tag",
    dimming: look.dimOthers > 0,
  };
}

export const MARK_NAMES: Record<Mark, string> = { frame: "Frame", aura: "Aura", corners: "Corners", tag: "Tag", none: "None" };
export const PLACEMENT_NAMES: Record<Placement, string> = { outside: "Outside", center: "On the edge", inside: "Inside" };
export const MOTION_NAMES: Record<Motion, string> = { jump: "Jump", glide: "Glide", flash: "Flash" };

export function colorName(color: string): string {
  if (color === "accent") return "Accent";
  if (color === "system") return "System";
  if (color === "desk") return "Workspace";
  return color.toLowerCase();
}

export function lookSummary(look: Look): { shape: string; colour: string; effects: string } {
  const shown = controlsFor(look);
  const shape = shown.mark ? [MARK_NAMES[look.mark], `${look.width} px`, PLACEMENT_NAMES[look.placement]] : [MARK_NAMES.none];
  const colour = [colorName(look.color), `${look.opacity}%`, ...(shown.blend && look.blend > 0 ? [`${look.blend}% blend`] : [])];
  const dim = look.dimOthers > 0 ? `Dims others ${look.dimOthers}%` : "No dimming";
  const effects = shown.mark ? [dim, MOTION_NAMES[look.motion]] : [dim];
  return { shape: shape.join(" · "), colour: colour.join(" · "), effects: effects.join(" · ") };
}

export function rangeFill(value: number, min: number, max: number): number {
  if (max <= min) return 0;
  return Math.min(100, Math.max(0, ((value - min) / (max - min)) * 100));
}

export function whenSummary(settings: Pick<HighlightSettings, "signals" | "hideInFullScreen" | "hideWhileMoving" | "ignore">): string {
  const parts = [settings.signals ? "Signals" : "No signals"];
  if (settings.hideInFullScreen) parts.push("Not in full screen");
  if (settings.hideWhileMoving) parts.push("Hides while moving");
  if (settings.ignore.length) parts.push(settings.ignore.length === 1 ? "Skips 1 app" : `Skips ${settings.ignore.length} apps`);
  return parts.join(" · ");
}

export const THUMB_RECTS = { focused: { x: 16, y: 26, width: 66, height: 38 }, other: { x: 54, y: 9, width: 56, height: 32 } };

export function thumbWidth(width: number): number {
  return Math.min(width, 4);
}

export function swapFocus(rects: { focused: HighlightRect; other: HighlightRect }, moved: boolean): { focused: HighlightRect; other: HighlightRect } {
  return moved ? { focused: rects.other, other: rects.focused } : rects;
}
