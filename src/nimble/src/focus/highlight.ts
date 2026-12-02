/** The focus highlight's settings, presets and the text Focus shows. Pure logic, no React. */

export type Mark = "frame" | "aura" | "corners" | "tag" | "none";
export type Placement = "outside" | "inside" | "center";
export type Motion = "jump" | "glide" | "flash";

/** Mirrors `HighlightSettings` in src-tauri/src/highlight/mod.rs: the `highlight` setting in settings.toml. */
export interface HighlightSettings {
  enabled: boolean;
  mark: Mark;
  /** `accent`, `system`, `desk` or `#rrggbb`. */
  color: string;
  /** 0 to 100: how much the colour fades into a soft gradient. */
  blend: number;
  /** 1 to 12 pixels. */
  width: number;
  /** 10 to 100 percent. */
  opacity: number;
  /** `auto` follows the window's own corners; otherwise 0 to 24 pixels. */
  roundness: "auto" | number;
  placement: Placement;
  /** 0 to 60 percent. */
  dimOthers: number;
  motion: Motion;
  signals: boolean;
  hideInFullScreen: boolean;
  /** No mark while the focused window moves or resizes; it comes back once the window is still. */
  hideWhileMoving: boolean;
  /** Apps the highlight skips, by bundle ID, program or window class. */
  ignore: string[];
  /** The user's own presets. */
  presets: SavedPreset[];
  /** The look last tuned by hand, kept while a preset is tried; null when there is none. */
  custom: Look | null;
}

/** What a preset sets: how the mark looks and moves, but not when it shows. */
export const LOOK_KEYS = ["mark", "color", "blend", "width", "opacity", "roundness", "placement", "dimOthers", "motion"] as const;
export type Look = Pick<HighlightSettings, (typeof LOOK_KEYS)[number]>;

/** One of the user's own presets. Mirrors an entry of `presets` in src-tauri/src/highlight/mod.rs. */
export interface SavedPreset extends Look {
  name: string;
}

export interface HighlightRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Mirrors the `highlight://state` payload in src-tauri/src/highlight/mod.rs. */
export interface HighlightState {
  visible: boolean;
  rect: HighlightRect | null;
  settings: HighlightSettings;
  /** `#rrggbb` or `var(--c1)` to `var(--c6)`; null when the window has no desk. */
  deskColor: string | null;
  signal: "leader" | "paused" | null;
  solid: boolean;
  dim: boolean;
  /** The window is being dragged or resized: the mark keeps up instead of gliding. */
  moving?: boolean;
  /** Whether this window draws the mark; a macOS display overlay only dims. */
  mark?: boolean;
  /** The mark's own window (macOS): the mark fills it, this far in from each edge. */
  fill?: number | null;
  /** The window this state is for: every overlay hears every state and keeps its own. */
  label?: string;
  serial: number;
}

export type Backend = "macos" | "windows" | "x11" | "wayland" | "none";
export type Compositor = "hyprland" | "sway" | "niri" | "other";

/** Where the highlight can be drawn. Mirrors the `support` reply in src-tauri/src/highlight/mod.rs. */
export interface HighlightSupport {
  backend: Backend;
  compositor: Compositor | null;
  composited: boolean;
}

/** The default look: a thin frame in the accent, just outside the window. */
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

/** The built-in presets. Each sets the whole look; Frame is the default. */
export const PRESETS: Preset[] = [
  { id: "frame", name: "Frame", hint: "A thin line around the window.", look: FRAME },
  { id: "aura", name: "Aura", hint: "A soft glow that spills past the edge.", look: { ...FRAME, mark: "aura", width: 4, opacity: 65 } },
  { id: "spotlight", name: "Spotlight", hint: "A hairline, with every other window dimmed.", look: { ...FRAME, width: 1, opacity: 60, dimOthers: 45 } },
  { id: "corners", name: "Corners", hint: "Brackets at the corners, in the Workspace colour.", look: { ...FRAME, mark: "corners", width: 3, color: "desk" } },
  { id: "tag", name: "Tag", hint: "A thin line with a tab in the Workspace colour.", look: { ...FRAME, mark: "tag", color: "desk" } },
  { id: "flash", name: "Flash", hint: "A bold frame that pulses when focus moves.", look: { ...FRAME, width: 5, motion: "flash" } },
];

/** The longest name a preset of your own can have. */
export const MAX_PRESET_NAME = 32;

/** The look part of the settings. */
export function lookOf(settings: Look): Look {
  return Object.fromEntries(LOOK_KEYS.map((key) => [key, settings[key]])) as unknown as Look;
}

/** Whether two looks draw the same mark. */
export function sameLook(a: Look, b: Look): boolean {
  return LOOK_KEYS.every((key) => a[key] === b[key]);
}

/** Which preset the settings show now. */
export type Choice = { kind: "preset"; id: PresetId } | { kind: "saved"; name: string } | { kind: "custom" };

function presetFor(settings: HighlightSettings, look: Look): Choice | null {
  const builtIn = PRESETS.find((preset) => sameLook(preset.look, look));
  if (builtIn) return { kind: "preset", id: builtIn.id };
  const saved = settings.presets.find((preset) => sameLook(preset, look));
  return saved ? { kind: "saved", name: saved.name } : null;
}

/** The preset the look matches, or Custom once it has been tuned away from every one. */
export function currentChoice(settings: HighlightSettings): Choice {
  return presetFor(settings, settings) ?? { kind: "custom" };
}

/**
 * The look the Custom card holds, or null when there is none to show: the
 * current look when it matches no preset, or the look last tuned by hand
 * while a preset is being tried.
 */
export function customLook(settings: HighlightSettings): Look | null {
  if (!presetFor(settings, settings)) return lookOf(settings);
  return settings.custom && !presetFor(settings, settings.custom) ? settings.custom : null;
}

/** Shows `look`, keeping when the mark shows, your presets and your custom look. */
export function applyLook(settings: HighlightSettings, look: Look): HighlightSettings {
  return { ...settings, ...lookOf(look) };
}

/** Applies a built-in preset. */
export function applyPreset(settings: HighlightSettings, id: PresetId): HighlightSettings {
  const preset = PRESETS.find((p) => p.id === id);
  return preset ? applyLook(settings, preset.look) : settings;
}

/**
 * Changes part of the look by hand. The result is remembered as the custom
 * look, so trying a preset afterwards never loses it.
 */
export function tune(settings: HighlightSettings, change: Partial<Look>): HighlightSettings {
  const next = { ...settings, ...change };
  return { ...next, custom: lookOf(next) };
}

/** Why `name` can't name a preset of your own, or null when it can. */
export function presetNameProblem(name: string): string | null {
  const trimmed = name.trim();
  if (!trimmed) return "Give the preset a name.";
  if (trimmed.length > MAX_PRESET_NAME) return `Keep the name to ${MAX_PRESET_NAME} characters.`;
  if (PRESETS.some((preset) => preset.name.toLowerCase() === trimmed.toLowerCase())) return `${trimmed} is a built-in preset. Choose another name.`;
  return null;
}

/** Saves the current look as a preset of your own, replacing one of the same name. */
export function savePreset(settings: HighlightSettings, name: string): HighlightSettings {
  const trimmed = name.trim();
  if (presetNameProblem(trimmed)) return settings;
  const others = settings.presets.filter((preset) => preset.name.toLowerCase() !== trimmed.toLowerCase());
  return { ...settings, presets: [...others, { name: trimmed, ...lookOf(settings) }], custom: null };
}

/** Deletes a preset of your own. A look still in use stays, as Custom. */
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

/** Whether `color` is a setting the highlight understands. */
export function validColor(color: string): boolean {
  return color === "accent" || color === "system" || color === "desk" || HEX.test(color);
}

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
}

/** A look as read from the file, with anything missing or out of range set to the default's. */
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

/** Your presets as read from the file: each with a usable name, the first of each name kept. */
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

/** Settings as read from the file, with anything missing or out of range set to its default. */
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

/**
 * The CSS colour the mark is drawn in. A leader menu turns it amber and the
 * desk colour falls back to the accent for a window on no desk.
 */
export function markColor(settings: HighlightSettings, deskColor: string | null, signal: HighlightState["signal"] = null): string {
  if (settings.signals && signal === "leader") return "var(--signal)";
  if (settings.color === "accent") return "var(--accent)";
  if (settings.color === "system") return "AccentColor";
  if (settings.color === "desk") return deskColor ?? "var(--accent)";
  return settings.color;
}

/** The corner radius in pixels: `auto` matches the platform's window corners. */
export function radius(settings: HighlightSettings, platform: string): number {
  if (settings.roundness !== "auto") return settings.roundness;
  if (platform === "macos") return 10;
  if (platform === "windows") return 8;
  return 6;
}

/** Splits the ignore field's text into app names, one per line or comma. */
export function parseIgnore(text: string): string[] {
  return [...new Set(text.split(/[\n,]/).map((item) => item.trim()).filter(Boolean))];
}

/** `#rrggbb` without the alpha, for the colour picker. */
export function hexOf(color: string): string {
  return HEX.test(color) ? color.toLowerCase() : "#4b62e3";
}

/** The compositor config that draws the focused window's border, or null where Nimble has none. */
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

/** The size Focus's preview is laid out for; a preview of another size scales its windows to fit. */
export const PREVIEW_SIZE = { width: 446, height: 260 };

/** The focused window and the one behind it in a preview `width` by `height` pixels. */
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

/** Which of Focus's controls apply to a look: the rest change nothing you can see, so Focus hides them. */
export function controlsFor(look: Look): { mark: boolean; blend: boolean; dimming: boolean } {
  return {
    mark: look.mark !== "none",
    // Only Frame and Tag fade their edge out; Aura is a glow already.
    blend: look.mark === "frame" || look.mark === "tag",
    dimming: look.dimOthers > 0,
  };
}

/** What Focus calls each style, placement and motion. */
export const MARK_NAMES: Record<Mark, string> = { frame: "Frame", aura: "Aura", corners: "Corners", tag: "Tag", none: "None" };
export const PLACEMENT_NAMES: Record<Placement, string> = { outside: "Outside", center: "On the edge", inside: "Inside" };
export const MOTION_NAMES: Record<Motion, string> = { jump: "Jump", glide: "Glide", flash: "Flash" };

/** The colour setting as Focus names it: Accent, System, Workspace or the hex code. */
export function colorName(color: string): string {
  if (color === "accent") return "Accent";
  if (color === "system") return "System";
  if (color === "desk") return "Workspace";
  return color.toLowerCase();
}

/** One line each for Customise's closed sections, so you see what they hold without opening them. */
export function lookSummary(look: Look): { shape: string; colour: string; effects: string } {
  const shown = controlsFor(look);
  const shape = shown.mark ? [MARK_NAMES[look.mark], `${look.width} px`, PLACEMENT_NAMES[look.placement]] : [MARK_NAMES.none];
  const colour = [colorName(look.color), `${look.opacity}%`, ...(shown.blend && look.blend > 0 ? [`${look.blend}% blend`] : [])];
  const dim = look.dimOthers > 0 ? `Dims others ${look.dimOthers}%` : "No dimming";
  const effects = shown.mark ? [dim, MOTION_NAMES[look.motion]] : [dim];
  return { shape: shape.join(" · "), colour: colour.join(" · "), effects: effects.join(" · ") };
}

/** How far `value` sits along `min`–`max`, as a percentage for the track's fill. */
export function rangeFill(value: number, min: number, max: number): number {
  if (max <= min) return 0;
  return Math.min(100, Math.max(0, ((value - min) / (max - min)) * 100));
}
