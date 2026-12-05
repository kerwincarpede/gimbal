import type { BarDisplayStatus, BarWidgetSetting } from "./api";

export type WidgetGroup = "left" | "centre" | "right";

export interface WidgetDefinition {
  id: string;
  label: string;
  group: WidgetGroup;
  defaultEnabled: boolean;
}

export const WIDGETS: WidgetDefinition[] = [
  { id: "frontApp", label: "Front app", group: "left", defaultEnabled: true },
  { id: "workspaces", label: "Workspaces", group: "centre", defaultEnabled: true },
  { id: "cpu", label: "CPU", group: "right", defaultEnabled: true },
  { id: "memory", label: "Memory", group: "right", defaultEnabled: true },
  { id: "ai", label: "AI usage", group: "left", defaultEnabled: false },
  { id: "battery", label: "Battery", group: "right", defaultEnabled: true },
  { id: "volume", label: "Volume", group: "right", defaultEnabled: true },
  { id: "clock", label: "Clock", group: "right", defaultEnabled: true },
];

export interface WidgetChoice extends WidgetDefinition {
  enabled: boolean;
}

export function arrangeWidgets(saved: BarWidgetSetting[], available: WidgetDefinition[] = WIDGETS): WidgetChoice[] {
  const known = new Map(available.map((widget) => [widget.id, widget]));
  const rank = new Map(available.map((widget, index) => [widget.id, index]));
  const seen = new Set<string>();
  const choices: WidgetChoice[] = [];
  for (const { id, enabled } of saved) {
    const widget = known.get(id);
    if (!widget || seen.has(id)) continue;
    seen.add(id);
    choices.push({ ...widget, enabled });
  }
  available.forEach((widget, index) => {
    if (seen.has(widget.id)) return;
    const at = choices.findIndex((choice) => seen.has(choice.id) && (rank.get(choice.id) ?? 0) > index);
    const choice = { ...widget, enabled: widget.defaultEnabled };
    if (at < 0) choices.push(choice);
    else choices.splice(at, 0, choice);
  });
  return choices;
}

export function widgetGroups(saved: BarWidgetSetting[], available: WidgetDefinition[] = WIDGETS): Record<WidgetGroup, string[]> {
  const groups: Record<WidgetGroup, string[]> = { left: [], centre: [], right: [] };
  for (const widget of arrangeWidgets(saved, available)) {
    if (widget.enabled) groups[widget.group].push(widget.id);
  }
  return groups;
}

export function moveWidget(choices: WidgetChoice[], id: string, by: -1 | 1): BarWidgetSetting[] {
  const next = choices.map(({ id, enabled }) => ({ id, enabled }));
  const from = next.findIndex((widget) => widget.id === id);
  const to = from + by;
  if (from < 0 || to < 0 || to >= next.length) return next;
  [next[from], next[to]] = [next[to], next[from]];
  return next;
}

export function setWidgetEnabled(choices: WidgetChoice[], id: string, enabled: boolean): BarWidgetSetting[] {
  return choices.map((widget) => ({ id: widget.id, enabled: widget.id === id ? enabled : widget.enabled }));
}

export const BAR_LAYOUTS: { value: BarDisplayStatus["layout"]; label: string }[] = [
  { value: "auto", label: "Default" },
  { value: "capsules", label: "Capsules" },
  { value: "centre-wing", label: "Centre wing" },
  { value: "full", label: "Full bar" },
  { value: "rail-left", label: "Left rail" },
  { value: "rail-right", label: "Right rail" },
];
