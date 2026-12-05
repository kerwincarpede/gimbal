import { reducedMotion } from "../app/motion";

export type MenuStyle = "glassList" | "keyGrid" | "dock" | "ring";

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

export type MenuScreen = "pointer" | "main";

export type MenuMotion = "lively" | "calm" | "off";

export interface MenuSettings {
  style: MenuStyle;
  place: MenuPlace;
  screen: MenuScreen;
  seeThrough: number;
  roundness: number;
  motion: MenuMotion;
  toggleApps?: boolean;
}

export const MAX_SEE_THROUGH = 80;
export const MAX_ROUNDNESS = 28;

export const DEFAULT_MENU_SETTINGS: MenuSettings = { style: "glassList", place: "center", screen: "pointer", seeThrough: 30, roundness: 16, motion: "lively", toggleApps: true };

export const STYLES: { style: MenuStyle; label: string; text: string }[] = [
  { style: "glassList", label: "Glass list", text: "A row for each key, with its label and type." },
  { style: "keyGrid", label: "Key grid", text: "Keycaps where they sit on your keyboard, rippling in from the middle." },
  { style: "dock", label: "Dock", text: "A strip of labelled keycaps that rises into place." },
  { style: "ring", label: "Ring", text: "Keys around a hub, spinning open from the centre." },
];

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

export function effectiveMotion(motion: MenuMotion): MenuMotion {
  return motion === "lively" && reducedMotion() ? "calm" : motion;
}
