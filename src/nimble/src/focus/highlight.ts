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
  /** Apps the highlight skips, by bundle ID, program or window class. */
  ignore: string[];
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

export const DEFAULT_HIGHLIGHT: HighlightSettings = {
  enabled: false,
  mark: "frame",
  color: "accent",
  blend: 0,
  width: 4,
  opacity: 100,
  roundness: "auto",
  placement: "outside",
  dimOthers: 0,
  motion: "glide",
  signals: true,
  hideInFullScreen: true,
  ignore: [],
};

export type PresetId = "frame" | "aura" | "spotlight" | "corners" | "tag" | "flash";

export interface Preset {
  id: PresetId;
  name: string;
  hint: string;
  values: Pick<HighlightSettings, "mark" | "width" | "opacity" | "motion" | "dimOthers" | "color">;
}

export const PRESETS: Preset[] = [
  { id: "frame", name: "Frame", hint: "A solid line around the window.", values: { mark: "frame", width: 4, opacity: 100, motion: "glide", dimOthers: 0, color: "accent" } },
  { id: "aura", name: "Aura", hint: "A soft glow that spills past the edge.", values: { mark: "aura", width: 4, opacity: 65, motion: "glide", dimOthers: 0, color: "accent" } },
  { id: "spotlight", name: "Spotlight", hint: "A hairline, with every other window dimmed.", values: { mark: "frame", width: 1, opacity: 60, motion: "glide", dimOthers: 45, color: "accent" } },
  { id: "corners", name: "Corners", hint: "Brackets at the four corners, in the desk's colour.", values: { mark: "corners", width: 3, opacity: 100, motion: "glide", dimOthers: 0, color: "desk" } },
  { id: "tag", name: "Tag", hint: "A thin line with the desk's name tab.", values: { mark: "tag", width: 2, opacity: 100, motion: "glide", dimOthers: 0, color: "desk" } },
  { id: "flash", name: "Flash", hint: "A bright frame that pulses when focus moves.", values: { mark: "frame", width: 5, opacity: 100, motion: "flash", dimOthers: 0, color: "accent" } },
];

/** Applies a preset, keeping the switch, signals, full-screen rule and ignore list. */
export function applyPreset(settings: HighlightSettings, id: PresetId): HighlightSettings {
  const preset = PRESETS.find((p) => p.id === id);
  if (!preset) return settings;
  return { ...settings, blend: 0, roundness: "auto", placement: "outside", ...preset.values };
}

/** The preset the settings match exactly, or null once they have been tuned. */
export function matchingPreset(settings: HighlightSettings): PresetId | null {
  const found = PRESETS.find((preset) => {
    const applied = applyPreset(settings, preset.id);
    return (Object.keys(applied) as (keyof HighlightSettings)[]).every((key) => applied[key] === settings[key]);
  });
  return found?.id ?? null;
}

/** Back to the defaults, keeping only whether it is on. */
export function resetHighlight(settings: HighlightSettings): HighlightSettings {
  return { ...DEFAULT_HIGHLIGHT, enabled: settings.enabled };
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

/** Settings as read from the file, with anything missing or out of range set to its default. */
export function normalise(value: unknown): HighlightSettings {
  const raw = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const d = DEFAULT_HIGHLIGHT;
  const color = typeof raw.color === "string" && validColor(raw.color) ? raw.color.toLowerCase() : d.color;
  return {
    enabled: typeof raw.enabled === "boolean" ? raw.enabled : d.enabled,
    mark: oneOf(raw.mark, MARKS, d.mark),
    color,
    blend: clamp(raw.blend, 0, 100, d.blend),
    width: clamp(raw.width, 1, 12, d.width),
    opacity: clamp(raw.opacity, 10, 100, d.opacity),
    roundness: typeof raw.roundness === "number" ? clamp(raw.roundness, 0, 24, 0) : d.roundness,
    placement: oneOf(raw.placement, PLACEMENTS, d.placement),
    dimOthers: clamp(raw.dimOthers, 0, 60, d.dimOthers),
    motion: oneOf(raw.motion, MOTIONS, d.motion),
    signals: typeof raw.signals === "boolean" ? raw.signals : d.signals,
    hideInFullScreen: typeof raw.hideInFullScreen === "boolean" ? raw.hideInFullScreen : d.hideInFullScreen,
    ignore: Array.isArray(raw.ignore) ? raw.ignore.filter((item): item is string => typeof item === "string" && item.trim() !== "").map((item) => item.trim()) : d.ignore,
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

/** How far `value` sits along `min`–`max`, as a percentage for the track's fill. */
export function rangeFill(value: number, min: number, max: number): number {
  if (max <= min) return 0;
  return Math.min(100, Math.max(0, ((value - min) / (max - min)) * 100));
}
