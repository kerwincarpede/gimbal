/**
 * Bar presets. Rust stores numbers as whole hundredths (tracking in
 * ten-thousandths) so the settings stay comparable; these helpers turn them
 * into the studio's units. Keys and ranges mirror
 * docs/design/workspace-bar-studio/.
 */

export type PresetTheme = "glass" | "black";
export type PresetGroup = "grouped" | "separate" | "tray" | "tabs";
export type PresetSleeve = "black" | "glass" | "split";
export type PresetInk = "auto" | "light" | "dark";
export type PresetMarker = "pill" | "ring" | "bar" | "dot";
export type PresetFont = "geist" | "inter" | "sf";
export type PresetFigures = "tabular" | "proportional";
export type PresetOpen = "grow" | "drop";
export type PresetRailAlign = "centre" | "top";
export type PresetWorkspacesPlace = "notch" | "auto" | "left";
export type PresetCapsuleAlign = "edges" | "notch";

/** Every value the bar draws from, in studio units. */
export interface PresetValues {
  theme: PresetTheme;
  group: PresetGroup;
  sleeve: PresetSleeve;
  ink: PresetInk;
  blur: number;
  tint: number;
  sat: number;
  rim: number;
  edgeA: number;
  shadow: number;
  spec: number;
  pblur: number;
  ptint: number;
  capH: number;
  capR: number;
  gap: number;
  capPad: number;
  itemGap: number;
  inset: number;
  edge: number;
  dividers: boolean;
  panelR: number;
  flare: number;
  sleeveR: number;
  sleevePad: number;
  camPad: number;
  slot: number;
  slotH: number;
  slotR: number;
  cur: PresetMarker;
  extH: number;
  extCam: boolean;
  font: PresetFont;
  size: number;
  weight: number;
  tracking: number;
  nums: PresetFigures;
  speed: number;
  bounce: number;
  stagger: number;
  open: PresetOpen;
  sweep: boolean;
  intro: boolean;
  railAlign: PresetRailAlign;
  wsPlace: PresetWorkspacesPlace;
  capAlign: PresetCapsuleAlign;
}

/** Mirrors `Preset` in src-tauri/src/bar/preset.rs: the same keys, with numbers in whole hundredths. */
export type StoredPreset = PresetValues;

export type NumberKey = { [K in keyof PresetValues]: PresetValues[K] extends number ? K : never }[keyof PresetValues];
type ChoiceKey = { [K in keyof PresetValues]: PresetValues[K] extends string ? K : never }[keyof PresetValues];
type SwitchKey = { [K in keyof PresetValues]: PresetValues[K] extends boolean ? K : never }[keyof PresetValues];

/** The studio's Default preset, from settings.json. */
export const DEFAULT_PRESET: PresetValues = {
  theme: "glass", group: "grouped", sleeve: "black", ink: "auto",
  blur: 32, tint: 0.2, sat: 1.45, rim: 0.55, edgeA: 0.22, shadow: 0.7, spec: 0.5, pblur: 40, ptint: 0.2,
  capH: 32, capR: 10, gap: 6, capPad: 3, itemGap: 3, inset: 6, edge: 28, dividers: true, panelR: 16,
  flare: 10, sleeveR: 12, sleevePad: 7, camPad: 8, slot: 26, slotH: 22, slotR: 6, cur: "pill", extH: 32, extCam: false,
  font: "geist", size: 13, weight: 500, tracking: 0, nums: "tabular",
  speed: 1.5, bounce: 1, stagger: 40, open: "grow", sweep: true, intro: true,
  railAlign: "centre", wsPlace: "notch", capAlign: "edges",
};

export const DEFAULT_PRESET_NAME = "Default";

function scale(key: NumberKey): number {
  return key === "tracking" ? 10_000 : 100;
}

export interface SliderField { kind: "slider"; key: NumberKey; label: string; min: number; max: number; step: number; unit: string }
export interface ChoiceField { kind: "choice"; key: ChoiceKey; label: string; options: { value: string; label: string }[] }
export interface SwitchField { kind: "switch"; key: SwitchKey; label: string; description: string }
export type PresetField = SliderField | ChoiceField | SwitchField;

const slider = (key: NumberKey, label: string, min: number, max: number, step: number, unit = ""): SliderField =>
  ({ kind: "slider", key, label, min, max, step, unit });
const choice = (key: ChoiceKey, label: string, options: [string, string][]): ChoiceField =>
  ({ kind: "choice", key, label, options: options.map(([value, text]) => ({ value, label: text })) });
const toggle = (key: SwitchKey, label: string, description: string): SwitchField =>
  ({ kind: "switch", key, label, description });

/** The editor's sections, in the studio's order and with its ranges. */
export const PRESET_SECTIONS: { title: string; fields: PresetField[] }[] = [
  { title: "Layout", fields: [
    choice("theme", "Theme", [["glass", "Glass"], ["black", "Black"]]),
    choice("group", "Capsules", [["grouped", "Grouped"], ["separate", "Single"], ["tray", "Tray"], ["tabs", "Tabs"]]),
    choice("capAlign", "Capsules sit", [["edges", "At the edges"], ["notch", "Beside the notch"]]),
    choice("railAlign", "Rail sits", [["centre", "Centred"], ["top", "Under notch"]]),
    toggle("dividers", "Dividers", "Hairlines between readings"),
  ] },
  { title: "Notch and Workspaces", fields: [
    choice("wsPlace", "Workspaces", [["notch", "At notch"], ["auto", "Left if no notch"], ["left", "Left"]]),
    choice("sleeve", "Notch", [["black", "Black"], ["glass", "Glass"], ["split", "Split"]]),
    choice("cur", "Current", [["pill", "Pill"], ["ring", "Ring"], ["bar", "Bar"], ["dot", "Dot"]]),
    slider("flare", "Top flare", 0, 18, 1, "pt"),
    slider("sleeveR", "Bottom radius", 2, 22, 1, "pt"),
    slider("sleevePad", "Side padding", 0, 24, 1, "pt"),
    slider("camPad", "Camera gap", 0, 30, 1, "pt"),
    slider("slot", "Slot width", 18, 36, 1, "pt"),
    slider("slotH", "Slot height", 16, 30, 1, "pt"),
    slider("slotR", "Slot radius", 2, 15, 0.5, "pt"),
    slider("extH", "External notch", 24, 40, 1, "pt"),
    toggle("extCam", "External gap", "Leave a camera gap in the notch tab"),
  ] },
  { title: "Glass", fields: [
    choice("ink", "Text", [["auto", "Auto"], ["light", "Light"], ["dark", "Dark"]]),
    slider("blur", "Blur", 0, 60, 1, "px"),
    slider("tint", "Tint", 0, 0.95, 0.01),
    slider("sat", "Saturation", 1, 2.6, 0.05, "×"),
    slider("rim", "Rim light", 0, 1, 0.05),
    slider("spec", "Highlight", 0, 1, 0.05),
    slider("edgeA", "Edge", 0, 1, 0.02),
    slider("shadow", "Shadow", 0, 1, 0.05),
    slider("pblur", "Panel blur", 0, 80, 1, "px"),
    slider("ptint", "Panel tint", 0.2, 1, 0.01),
  ] },
  { title: "Shape", fields: [
    slider("capH", "Height", 20, 36, 1, "pt"),
    slider("capR", "Radius", 0, 18, 0.5, "pt"),
    slider("gap", "Gap", 0, 18, 1, "pt"),
    slider("capPad", "Inner padding", 0, 10, 0.5, "pt"),
    slider("itemGap", "Item spacing", 0, 8, 0.5, "pt"),
    slider("inset", "From top", 0, 12, 0.5, "pt"),
    slider("edge", "From side", 0, 40, 1, "pt"),
    slider("panelR", "Panel radius", 4, 26, 1, "pt"),
  ] },
  { title: "Type", fields: [
    choice("font", "Face", [["geist", "Geist"], ["inter", "Inter"], ["sf", "SF"]]),
    slider("size", "Size", 11, 15, 0.5, "pt"),
    slider("weight", "Weight", 400, 650, 10),
    slider("tracking", "Tracking", -0.03, 0.03, 0.005, "em"),
    choice("nums", "Figures", [["proportional", "Proportional"], ["tabular", "Tabular"]]),
  ] },
  { title: "Motion", fields: [
    slider("speed", "Speed", 0.2, 2, 0.05, "×"),
    slider("bounce", "Bounce", 0, 1, 0.05),
    slider("stagger", "Stagger", 0, 90, 5, "ms"),
    choice("open", "Panels open", [["grow", "From capsule"], ["drop", "Drop"]]),
    toggle("sweep", "Notch sweep", "Light runs along the notch on switch"),
    toggle("intro", "Opening", "Play when the bar appears"),
  ] },
];

const FIELDS = PRESET_SECTIONS.flatMap((section) => section.fields);

/** Reads a stored preset in studio units; missing or unknown values use Default. */
export function presetValues(stored: Partial<StoredPreset> | null | undefined): PresetValues {
  if (!stored) return DEFAULT_PRESET;
  const values = { ...DEFAULT_PRESET } as Record<string, unknown>;
  for (const field of FIELDS) {
    const raw = (stored as Record<string, unknown>)[field.key];
    if (field.kind === "slider") {
      if (typeof raw === "number" && Number.isFinite(raw)) {
        values[field.key] = Math.min(field.max, Math.max(field.min, raw / scale(field.key)));
      }
    } else if (field.kind === "choice") {
      if (typeof raw === "string" && field.options.some((option) => option.value === raw)) values[field.key] = raw;
    } else if (typeof raw === "boolean") {
      values[field.key] = raw;
    }
  }
  return values as unknown as PresetValues;
}

/** Turns studio units back into the whole numbers Rust stores. */
export function storedPreset(values: PresetValues): StoredPreset {
  const stored = { ...values } as Record<string, unknown>;
  for (const field of FIELDS) {
    if (field.kind === "slider") stored[field.key] = Math.round(values[field.key] * scale(field.key));
  }
  return stored as unknown as StoredPreset;
}

/** Room below the capsules for their shadow and ring. Matches SHADOW_ROOM in preset.rs. */
export const SHADOW_ROOM = 8;

/** The top row a capsule bar needs, as Rust sizes its window: capsules, shadow, and the notch tab without a camera. */
export function capsuleRow(values: PresetValues, notched: boolean): number {
  const capsules = values.inset + values.capH + SHADOW_ROOM;
  return Math.ceil(notched ? capsules : Math.max(capsules, values.extH));
}

/** A free name for a copy: "Night copy", then "Night copy 2" and so on. */
export function copyName(name: string, taken: string[]): string {
  const base = `${name} copy`;
  if (!taken.includes(base)) return base;
  let index = 2;
  while (taken.includes(`${base} ${index}`)) index += 1;
  return `${base} ${index}`;
}
