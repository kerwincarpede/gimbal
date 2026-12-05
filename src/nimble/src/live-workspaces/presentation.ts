import type { CSSProperties } from "react";
import type { Platform } from "../runtime/types";
import type { ManagementStatus, NamedWorkspace } from "./api";

export const PLATES = [
  ["Blue", "#3d6882"], ["Teal", "#2c7a68"], ["Green", "#5f7337"],
  ["Amber", "#a9761a"], ["Red", "#a24537"], ["Purple", "#685887"],
] as const;

export function plateStyle(color: string | null, index: number): CSSProperties {
  const known = PLATES.findIndex(([, value]) => value === color?.toLowerCase());
  return { background: known >= 0 ? `var(--c${known + 1})` : color ?? `var(--c${index % PLATES.length + 1})` };
}

export type Displays = ManagementStatus["displays"];

export function matchDisplay(wanted: string, displays: Displays) {
  if (!wanted) return;
  const exact = displays.find((display) =>
    display.id === wanted || display.name.toLowerCase() === wanted.toLowerCase() || (wanted === "built-in" && display.builtIn));
  if (exact) return exact;
  const matches = displays.filter((display) => display.name.toLowerCase().includes(wanted.toLowerCase()));
  return matches.length === 1 ? matches[0] : undefined;
}

function displayName(wanted: string, displays: Displays) {
  return matchDisplay(wanted, displays)?.name ?? (wanted || "Main display");
}

export function displayState(row: NamedWorkspace, status: ManagementStatus) {
  const live = status.ownership === "manager";
  const state = live ? status.workspaces?.find((workspace) => workspace.name === row.name) : undefined;
  const wanted = row.display;
  const preferred = matchDisplay(wanted, status.displays);
  const resolved = status.displays.find((display) => display.id === state?.displayId)
    ?? preferred ?? status.displays.find((display) => display.primary) ?? status.displays[0];
  const fallback = state?.fallback ?? (!!wanted && !preferred && !!resolved);
  const label = resolved?.name ?? displayName(wanted, status.displays);
  return { state, fallback, label, wanted };
}

export function reorderHint(platform: Platform) {
  return platform === "macos" ? "Drag, or press ⌥ ↑ or ⌥ ↓, to reorder." : "Drag, or press Alt + ↑ or Alt + ↓, to reorder.";
}
