import type { BarPanelId } from "./api";

export const HOVER_OPEN_MS = 140;
export const HOVER_SWITCH_MS = 60;
export const HOVER_CLOSE_MS = 280;

const READINGS: [string, BarPanelId][] = [
  [".bar-ai-reading", "aiUsage"],
  [".bar-system-cpu", "cpu"],
  [".bar-system-memory", "memory"],
  [".bar-device-battery", "battery"],
  [".bar-device-volume", "volume"],
  [".bar-device-clock", "clock"],
];

export function hoverPanel(target: EventTarget | null): { id: BarPanelId; trigger: HTMLButtonElement } | null {
  if (!(target instanceof Element)) return null;
  const trigger = target.closest<HTMLButtonElement>("button[data-panel-trigger]");
  if (!trigger) return null;
  const match = READINGS.find(([selector]) => trigger.matches(selector));
  return match ? { id: match[1], trigger } : null;
}
