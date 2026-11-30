import { reducedMotion } from "../app/motion";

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
  place: MenuPlace;
  screen: MenuScreen;
  /** How much shows through the glass, as a percentage. */
  seeThrough: number;
  /** Corner radius in pixels. */
  roundness: number;
  motion: MenuMotion;
}

/** `MAX_SEE_THROUGH` and `MAX_ROUNDNESS` in src-tauri/src/leader/menu.rs. */
export const MAX_SEE_THROUGH = 80;
export const MAX_ROUNDNESS = 28;

/** The menu opens in the centre of the pointer's screen until changed. */
export const DEFAULT_MENU_SETTINGS: MenuSettings = { place: "center", screen: "pointer", seeThrough: 30, roundness: 16, motion: "lively" };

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
