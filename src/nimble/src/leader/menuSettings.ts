import { reducedMotion } from "../app/motion";

/** Mirrors `Style` in src-tauri/src/leader/menu.rs. */
export type MenuStyle = "glassList" | "keyGrid" | "dock" | "ring";

/** Mirrors `Place` in src-tauri/src/leader/menu.rs. */
export type MenuPlace =
  | "topLeft"
  | "top"
  | "topRight"
  | "left"
  | "center"
  | "right"
  | "bottomLeft"
  | "bottom"
  | "bottomRight"
  | "pointer";

/** Mirrors `Screen` in src-tauri/src/leader/menu.rs. */
export type MenuScreen = "pointer" | "main";

/** Mirrors `Motion` in src-tauri/src/leader/menu.rs. */
export type MenuMotion = "lively" | "calm" | "off";

/** How the leader menu looks and where it opens on this computer. Mirrors `MenuSettings` in src-tauri/src/leader/menu.rs. */
export interface MenuSettings {
  style: MenuStyle;
  place: MenuPlace;
  screen: MenuScreen;
  /** How much shows through the glass, as a percentage. */
  seeThrough: number;
  /** Corner radius in pixels. */
  roundness: number;
  motion: MenuMotion;
  /** An app's key hides that app when it is already in front. Only macOS acts on it; missing from older backends. */
  toggleApps?: boolean;
}

/** `MAX_SEE_THROUGH` and `MAX_ROUNDNESS` in src-tauri/src/leader/menu.rs. */
export const MAX_SEE_THROUGH = 80;
export const MAX_ROUNDNESS = 28;

/** The menu opens as a glass list in the centre of the pointer's screen until changed. */
export const DEFAULT_MENU_SETTINGS: MenuSettings = { style: "glassList", place: "center", screen: "pointer", seeThrough: 30, roundness: 16, motion: "lively", toggleApps: true };

/** The four styles, as the picker lists them. */
export const STYLES: { style: MenuStyle; label: string; text: string }[] = [
  { style: "glassList", label: "Glass list", text: "A row for each key, with its label and type." },
  { style: "keyGrid", label: "Key grid", text: "Keycaps where they sit on your keyboard, rippling in from the middle." },
  { style: "dock", label: "Dock", text: "A strip of labelled keycaps that rises into place." },
  { style: "ring", label: "Ring", text: "Keys around a hub, spinning open from the centre." },
];

/** The nine spots, row by row, as the picker lays them out. */
export const SPOTS: { place: MenuPlace; label: string }[] = [
  { place: "topLeft", label: "Top left" },
  { place: "top", label: "Top" },
  { place: "topRight", label: "Top right" },
  { place: "left", label: "Left" },
  { place: "center", label: "Centre" },
  { place: "right", label: "Right" },
  { place: "bottomLeft", label: "Bottom left" },
  { place: "bottom", label: "Bottom" },
  { place: "bottomRight", label: "Bottom right" },
];

/** The motion the menu uses: Lively turns Calm when the system asks for less motion. */
export function effectiveMotion(motion: MenuMotion): MenuMotion {
  return motion === "lively" && reducedMotion() ? "calm" : motion;
}
