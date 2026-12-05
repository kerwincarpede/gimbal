import type { BarPanelId } from "./api";

/** How long the pointer rests on a reading before its panel opens, in milliseconds. */
export const HOVER_OPEN_MS = 140;
/** How long the pointer rests on another reading before the open panel moves to it. */
export const HOVER_SWITCH_MS = 60;
/** How long a panel opened on hover waits after the pointer leaves before it closes. */
export const HOVER_CLOSE_MS = 280;

const READINGS: [string, BarPanelId][] = [
  [".bar-ai-reading", "aiUsage"],
  [".bar-system-cpu", "cpu"],
  [".bar-system-memory", "memory"],
  [".bar-device-battery", "battery"],
  [".bar-device-volume", "volume"],
  [".bar-device-clock", "clock"],
];

/** The panel a reading opens on hover, or null for anything else, such as a Workspace. */
export function hoverPanel(target: EventTarget | null): { id: BarPanelId; trigger: HTMLButtonElement } | null {
  if (!(target instanceof Element)) return null;
  const trigger = target.closest<HTMLButtonElement>("button[data-panel-trigger]");
  if (!trigger) return null;
  const match = READINGS.find(([selector]) => trigger.matches(selector));
  return match ? { id: match[1], trigger } : null;
}
