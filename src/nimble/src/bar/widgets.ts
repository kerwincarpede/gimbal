import type { BarWidgetSetting } from "./api";

/** Where a widget sits on a top bar. A rail stacks the left group, the Workspaces, then the right group. */
export type WidgetGroup = "left" | "centre" | "right";

export interface WidgetDefinition {
  id: string;
  label: string;
  group: WidgetGroup;
  defaultEnabled: boolean;
}

/** The bar's widgets in default order. */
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

/**
 * Applies a display's saved order and choices. Saved widgets keep their saved
 * order; a widget it has never seen takes its default place, before the first
 * saved widget that follows it by default. Saved ids that no widget uses are
 * dropped.
 */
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

/** The enabled widget ids in each group, in display order. */
export function widgetGroups(saved: BarWidgetSetting[], available: WidgetDefinition[] = WIDGETS): Record<WidgetGroup, string[]> {
  const groups: Record<WidgetGroup, string[]> = { left: [], centre: [], right: [] };
  for (const widget of arrangeWidgets(saved, available)) {
    if (widget.enabled) groups[widget.group].push(widget.id);
  }
  return groups;
}

/** Moves a widget one place and returns the whole order to save. */
export function moveWidget(choices: WidgetChoice[], id: string, by: -1 | 1): BarWidgetSetting[] {
  const next = choices.map(({ id, enabled }) => ({ id, enabled }));
  const from = next.findIndex((widget) => widget.id === id);
  const to = from + by;
  if (from < 0 || to < 0 || to >= next.length) return next;
  [next[from], next[to]] = [next[to], next[from]];
  return next;
}

/** Turns a widget on or off and returns the whole order to save. */
export function setWidgetEnabled(choices: WidgetChoice[], id: string, enabled: boolean): BarWidgetSetting[] {
  return choices.map((widget) => ({ id: widget.id, enabled: widget.id === id ? enabled : widget.enabled }));
}
