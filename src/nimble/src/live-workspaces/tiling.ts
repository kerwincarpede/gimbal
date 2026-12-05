import { displayLabel } from "./presentation";

export type InnerGap = number | { horizontal?: number; vertical?: number };

export type Side = "top" | "bottom" | "left" | "right";
export const SIDES: Side[] = ["top", "bottom", "left", "right"];

export type OuterGap = number | Partial<Record<Side, number>>;

export type ShortcutValue = string | { run: string };

export interface DisplayRule {
  id?: string;
  name?: string;
  inner?: InnerGap;
  outer?: Partial<Record<Side, number>>;
  layout?: "tiles" | "accordion";
  [field: string]: unknown;
}

export type Easing = "ease-out" | "ease-in-out" | "linear";

export interface TilingSettings {
  inner?: InnerGap;
  outer?: OuterGap;
  layout?: "tiles" | "accordion";
  accordionPadding?: number;
  animation?: { retile?: boolean; duration?: number; easing?: Easing; [field: string]: unknown };
  displays?: DisplayRule[];
  float?: unknown[];
  shortcuts?: { direct?: Record<string, ShortcutValue>; service?: Record<string, string>; [field: string]: unknown };
  hooks?: { deskChanged?: string; focusChanged?: string; [field: string]: unknown };
  [field: string]: unknown;
}

export const DEFAULT_INNER = 8;
export const DEFAULT_OUTER = 10;
export const DEFAULT_ACCORDION = 30;
export const DEFAULT_ANIMATION_MS = 180;
export const MAX_ANIMATION_MS = 500;

export interface Axes {
  horizontal: number;
  vertical: number;
}

export type Gaps = Axes & Record<Side, number>;

export interface DisplayInfo {
  id: string;
  name: string;
  primary?: boolean;
  builtIn?: boolean;
  workArea?: { x: number; y: number; width: number; height: number };
  availableArea?: DisplayInfo["workArea"];
  systemBottomInset?: number;
}

export function innerAxes(inner: InnerGap | undefined, fallback: Axes = { horizontal: DEFAULT_INNER, vertical: DEFAULT_INNER }): Axes {
  if (typeof inner === "number") return { horizontal: Math.max(0, inner), vertical: Math.max(0, inner) };
  return {
    horizontal: Math.max(0, inner?.horizontal ?? fallback.horizontal),
    vertical: Math.max(0, inner?.vertical ?? fallback.vertical),
  };
}

export function outerSides(outer: OuterGap | undefined): Record<Side, number> {
  if (outer === undefined) return { top: DEFAULT_OUTER, bottom: DEFAULT_OUTER, left: DEFAULT_OUTER, right: DEFAULT_OUTER };
  if (typeof outer === "number") return { top: outer, bottom: outer, left: outer, right: outer };
  return { top: outer.top ?? 0, bottom: outer.bottom ?? 0, left: outer.left ?? 0, right: outer.right ?? 0 };
}

export function linked(gap: InnerGap | OuterGap | undefined): boolean {
  return gap === undefined || typeof gap === "number";
}

export function linkInner(settings: TilingSettings, link: boolean): TilingSettings {
  const axes = innerAxes(settings.inner);
  return { ...settings, inner: link ? axes.horizontal : { horizontal: axes.horizontal, vertical: axes.vertical } };
}

export function linkOuter(settings: TilingSettings, link: boolean): TilingSettings {
  const sides = outerSides(settings.outer);
  return { ...settings, outer: link ? sides.top : { ...sides } };
}

export function setGap(settings: TilingSettings, field: keyof Gaps, value: number): TilingSettings {
  if (field === "horizontal" || field === "vertical") {
    if (linked(settings.inner)) return { ...settings, inner: value };
    return { ...settings, inner: { ...(settings.inner as object), [field]: value } };
  }
  if (linked(settings.outer)) return { ...settings, outer: value };
  return { ...settings, outer: { ...outerSides(settings.outer), [field]: value } };
}

export function ruleFor(rules: DisplayRule[], display: DisplayInfo, displays: DisplayInfo[]): number {
  const byId = rules.findIndex((rule) => rule.id === display.id);
  if (byId >= 0) return byId;
  const label = displayLabel(display.name);
  if (!label) return -1;
  const exact = rules.findIndex((rule) => rule.id === undefined && rule.name !== undefined && displayLabel(rule.name) === label);
  if (exact >= 0) return displays.filter((other) => displayLabel(other.name) === label).length === 1 ? exact : -1;
  return rules.findIndex((rule) => {
    if (rule.id !== undefined || !rule.name) return false;
    const wanted = displayLabel(rule.name);
    if (!wanted || displays.some((other) => displayLabel(other.name) === wanted)) return false;
    const matches = displays.filter((other) => displayLabel(other.name).includes(wanted));
    return matches.length === 1 && matches[0].id === display.id;
  });
}

export function findRule(rules: DisplayRule[], rule: DisplayRule, index: number): number {
  if (rule.id !== undefined) return rules.findIndex((other) => other.id === rule.id);
  if (rule.name !== undefined) return rules.findIndex((other) => other.id === undefined && other.name === rule.name);
  return rules[index] && rules[index].id === undefined && rules[index].name === undefined ? index : -1;
}

export function displayOf(rules: DisplayRule[], index: number, displays: DisplayInfo[]): DisplayInfo | undefined {
  return displays.find((display) => ruleFor(rules, display, displays) === index);
}

export function effectiveGaps(settings: TilingSettings, display: DisplayInfo | undefined, displays: DisplayInfo[]): Gaps {
  const rules = settings.displays ?? [];
  const rule = display ? rules[ruleFor(rules, display, displays)] : undefined;
  const global = innerAxes(settings.inner);
  const inner = rule?.inner === undefined ? global : innerAxes(rule.inner, global);
  const outer = outerSides(settings.outer);
  const sides = Object.fromEntries(SIDES.map((side) => [side, Math.max(0, rule?.outer?.[side] ?? outer[side])])) as Record<Side, number>;
  return { ...inner, ...sides };
}

export function bounded(first: number, second: number, length: number): [number, number] {
  const limit = Math.max(0, Math.floor(length / 2));
  const total = first + second;
  if (total <= limit) return [first, second];
  const scaled = Math.floor(first * limit / total);
  return [scaled, limit - scaled];
}

export function ownValues(rule: DisplayRule): Partial<Gaps> {
  const own: Partial<Gaps> = {};
  if (typeof rule.inner === "number") {
    own.horizontal = rule.inner;
    own.vertical = rule.inner;
  } else if (rule.inner) {
    if (rule.inner.horizontal !== undefined) own.horizontal = rule.inner.horizontal;
    if (rule.inner.vertical !== undefined) own.vertical = rule.inner.vertical;
  }
  for (const side of SIDES) if (rule.outer?.[side] !== undefined) own[side] = rule.outer[side];
  return own;
}

export function setRuleValue(rule: DisplayRule, field: keyof Gaps, value: number | null): DisplayRule {
  const next: DisplayRule = { ...rule };
  if (field === "horizontal" || field === "vertical") {
    const wasNumber = typeof rule.inner === "number";
    const axes: { horizontal?: number; vertical?: number } = typeof rule.inner === "number"
      ? { horizontal: rule.inner, vertical: rule.inner }
      : { ...rule.inner };
    if (value === null) delete axes[field];
    else axes[field] = value;
    if (wasNumber && axes.horizontal !== undefined && axes.horizontal === axes.vertical) next.inner = axes.horizontal;
    else if (axes.horizontal === undefined && axes.vertical === undefined) delete next.inner;
    else next.inner = axes;
    return next;
  }
  const outer = { ...rule.outer };
  if (value === null) delete outer[field];
  else outer[field] = value;
  if (Object.keys(outer).length) next.outer = outer;
  else delete next.outer;
  return next;
}

export function newRule(display: DisplayInfo, displays: DisplayInfo[]): DisplayRule {
  const label = displayLabel(display.name);
  const shared = displays.some((other) => other.id !== display.id && displayLabel(other.name) === label);
  return shared || !label ? { id: display.id } : { name: display.name.trim() };
}

/** Gives one display its own layout, or returns it to the default with `null`. A rule left with only its match is removed. */
export function setDisplayLayout(settings: TilingSettings, display: DisplayInfo, displays: DisplayInfo[], layout: "tiles" | "accordion" | null): TilingSettings {
  const rules = [...(settings.displays ?? [])];
  const index = ruleFor(rules, display, displays);
  if (index < 0) {
    if (!layout) return settings;
    return { ...settings, displays: [...rules, { ...newRule(display, displays), layout }] };
  }
  const next: DisplayRule = { ...rules[index] };
  if (layout) next.layout = layout;
  else delete next.layout;
  if (Object.keys(next).every((field) => field === "id" || field === "name")) rules.splice(index, 1);
  else rules[index] = next;
  if (rules.length) return { ...settings, displays: rules };
  const others = { ...settings };
  delete others.displays;
  return others;
}

export function setDisplayGap(settings: TilingSettings, display: DisplayInfo, displays: DisplayInfo[], field: keyof Gaps, value: number | null): TilingSettings {
  const rules = [...(settings.displays ?? [])];
  const index = ruleFor(rules, display, displays);
  if (index < 0) {
    if (value === null) return settings;
    return { ...settings, displays: [...rules, setRuleValue(newRule(display, displays), field, value)] };
  }
  rules[index] = setRuleValue(rules[index], field, value);
  return { ...settings, displays: rules };
}

export function clearDisplayGaps(settings: TilingSettings, display: DisplayInfo, displays: DisplayInfo[]): TilingSettings {
  const rules = [...(settings.displays ?? [])];
  const index = ruleFor(rules, display, displays);
  if (index < 0) return settings;
  const next: DisplayRule = { ...rules[index] };
  delete next.inner;
  delete next.outer;
  if (Object.keys(next).every((field) => field === "id" || field === "name")) rules.splice(index, 1);
  else rules[index] = next;
  if (rules.length) return { ...settings, displays: rules };
  const others = { ...settings };
  delete others.displays;
  return others;
}

export function hasOwnGaps(settings: TilingSettings | null, display: DisplayInfo, displays: DisplayInfo[]): boolean {
  const rules = settings?.displays ?? [];
  const index = ruleFor(rules, display, displays);
  return index >= 0 && Object.keys(ownValues(rules[index])).length > 0;
}

export const LAYOUT_CHOICES: { value: "tiles" | "accordion"; title: string; text: string }[] = [
  { value: "tiles", title: "Tiles", text: "Windows share the display side by side, splitting again as more open." },
  { value: "accordion", title: "Accordion", text: "Windows overlap, each offset so its edge stays in reach." },
];
