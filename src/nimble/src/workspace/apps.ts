import { useEffect, useState } from "react";
import type { AppId, Platform } from "../runtime/types";
import { workspace, type InstalledApp } from "./api";

let cached: Promise<InstalledApp[]> | null = null;

export function installedApps(): Promise<InstalledApp[]> {
  cached ??= workspace({ kind: "apps" }).catch(() => {
    cached = null;
    return [];
  });
  return cached;
}

export function forgetInstalledApps(): void {
  cached = null;
}

export function useInstalledApps(): InstalledApp[] | null {
  const [apps, setApps] = useState<InstalledApp[] | null>(null);
  useEffect(() => {
    let current = true;
    void installedApps().then((next) => current && setApps(next));
    return () => {
      current = false;
    };
  }, []);
  return apps;
}

export function initials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (words.length > 1 && /^[A-Z]/.test(words[1])) return (words[0][0] + words[1][0]).toUpperCase();
  const word = words[0] ?? "?";
  return word.slice(0, 2).replace(/^./, (first) => first.toUpperCase());
}

export function tileTone(name: string): number {
  let hash = 0;
  for (const char of name.toLowerCase()) hash = (hash * 33 + char.charCodeAt(0)) >>> 0;
  return (hash % 6) + 1;
}

export const APP_ID_HELP: Record<Platform, string> = {
  macos: "Bundle ID, such as com.figma.Desktop",
  windows: "App ID or the path to its .exe",
  linux: "Desktop entry ID, such as org.gnome.Nautilus",
};

export function manualAppId(text: string, platform: Platform): AppId {
  const value = text.trim();
  if (platform === "macos") return { kind: "bundleId", id: value };
  if (platform === "linux") return { kind: "desktopId", id: value.replace(/\.desktop$/, "") };
  return /\.exe$/i.test(value) || /[\\/]/.test(value) ? { kind: "exe", path: value } : { kind: "aumid", id: value };
}
