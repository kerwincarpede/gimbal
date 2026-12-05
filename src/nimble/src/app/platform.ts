import { createContext, useContext } from "react";
import type { Platform } from "../runtime/types";

export interface Host {
  platform: Platform;
  wayland: boolean;
}

export const HostContext = createContext<Host>({ platform: "macos", wayland: false });

export function useHost(): Host {
  return useContext(HostContext);
}

export function hereName(platform: Platform): string {
  return { macos: "this Mac", windows: "this PC", linux: "this computer" }[platform];
}

export function fileManager(platform: Platform): string {
  return { macos: "Finder", windows: "File Explorer", linux: "Files" }[platform];
}

export function trayName(platform: Platform): string {
  return { macos: "menu bar", windows: "notification area", linux: "tray" }[platform];
}
