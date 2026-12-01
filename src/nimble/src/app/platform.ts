import { createContext, useContext } from "react";
import type { Platform } from "../runtime/types";

/** What the page knows about the computer it runs on. */
export interface Host {
  platform: Platform;
  /** Linux running a Wayland session, where windows cannot be moved. */
  wayland: boolean;
}

export const HostContext = createContext<Host>({ platform: "macos", wayland: false });

/** The platform Nimble runs on, and whether it is a Wayland session. */
export function useHost(): Host {
  return useContext(HostContext);
}

/** "this Mac", "this PC" or "this computer", for health and help lines. */
export function hereName(platform: Platform): string {
  return { macos: "this Mac", windows: "this PC", linux: "this computer" }[platform];
}

/** The file manager each platform ships. */
export function fileManager(platform: Platform): string {
  return { macos: "Finder", windows: "File Explorer", linux: "Files" }[platform];
}

/** Where Nimble keeps running when its window closes. */
export function trayName(platform: Platform): string {
  return { macos: "menu bar", windows: "notification area", linux: "tray" }[platform];
}
