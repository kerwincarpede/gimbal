/**
 * The tiling namespace of tiling.toml as the setup screens read and change
 * it: gaps, per-display rules, the layout and the hooks. Every change keeps
 * fields it doesn't know about, so a save never drops settings.
 */

/** One gap for both axes, or each axis. Mirrors `InnerGapInput` in src-tauri/src/tiling/rules.rs. */
export type InnerGap = number | { horizontal?: number; vertical?: number };

export type Side = "top" | "bottom" | "left" | "right";
export const SIDES: Side[] = ["top", "bottom", "left", "right"];

/** One gap for every side, or each side. Mirrors `EdgesInput` in src-tauri/src/tiling/rules.rs. */
export type OuterGap = number | Partial<Record<Side, number>>;

/** A direct key's binding: a window or Workspace command, or a shell command. Mirrors `ShortcutValue`. */
export type ShortcutValue = string | { run: string };

/** Mirrors `DisplayRule` in src-tauri/src/tiling/rules.rs. */
export interface DisplayRule {
  id?: string;
  name?: string;
  inner?: InnerGap;
  outer?: Partial<Record<Side, number>>;
  [field: string]: unknown;
}

/** Mirrors `Easing` in src-tauri/src/tiling/animation.rs. */
export type Easing = "ease-out" | "ease-in-out" | "linear";

/**
 * Mirrors `TilingConfig` in src-tauri/src/tiling/rules.rs as tiling.toml
 * spells it. The Workspace-changed hook reads as `deskChanged` whichever
 * spelling the file uses; saving keeps the file's own.
 */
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

/** The defaults in `TilingConfig::default`. */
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

/** A display as the manager reports it. */
export interface DisplayInfo {
  id: string;
  name: string;
  primary?: boolean;
  builtIn?: boolean;
  workArea?: { x: number; y: number; width: number; height: number };
  availableArea?: DisplayInfo["workArea"];
}

/** The gaps between windows, with each unset axis taken from `fallback`. */
export function innerAxes(inner: InnerGap | undefined, fallback: Axes = { horizontal: DEFAULT_INNER, vertical: DEFAULT_INNER }): Axes {
  if (typeof inner === "number") return { horizontal: Math.max(0, inner), vertical: Math.max(0, inner) };
  return {
    horizontal: Math.max(0, inner?.horizontal ?? fallback.horizontal),
    vertical: Math.max(0, inner?.vertical ?? fallback.vertical),
  };
}

/** The gaps around the edge. A table's missing side is 0, as in `EdgesInput`. */
export function outerSides(outer: OuterGap | undefined): Record<Side, number> {
  if (outer === undefined) return { top: DEFAULT_OUTER, bottom: DEFAULT_OUTER, left: DEFAULT_OUTER, right: DEFAULT_OUTER };
  if (typeof outer === "number") return { top: outer, bottom: outer, left: outer, right: outer };
  return { top: outer.top ?? 0, bottom: outer.bottom ?? 0, left: outer.left ?? 0, right: outer.right ?? 0 };
}

/** Whether a gap is one number for every axis or side (or unset). */
export function linked(gap: InnerGap | OuterGap | undefined): boolean {
  return gap === undefined || typeof gap === "number";
}

/** The global inner gap linked into one number or split by axis. */
export function linkInner(settings: TilingSettings, link: boolean): TilingSettings {
  const axes = innerAxes(settings.inner);
  return { ...settings, inner: link ? axes.horizontal : { horizontal: axes.horizontal, vertical: axes.vertical } };
}

/** The global outer gap linked into one number or split by side, writing every side. */
export function linkOuter(settings: TilingSettings, link: boolean): TilingSettings {
  const sides = outerSides(settings.outer);
  return { ...settings, outer: link ? sides.top : { ...sides } };
}

/** Sets one global gap value; a linked gap sets every axis or side. */
export function setGap(settings: TilingSettings, field: keyof Gaps, value: number): TilingSettings {
  if (field === "horizontal" || field === "vertical") {
    if (linked(settings.inner)) return { ...settings, inner: value };
    return { ...settings, inner: { ...(settings.inner as object), [field]: value } };
  }
  if (linked(settings.outer)) return { ...settings, outer: value };
  return { ...settings, outer: { ...outerSides(settings.outer), [field]: value } };
}

/**
 * The rule that applies to `display`, as `TilingConfig::rule` finds it: its
 * ID first, then an exact name, then a name that is part of only this
 * display's name and no other rule names it exactly.
 */
export function ruleFor(rules: DisplayRule[], display: DisplayInfo, displays: DisplayInfo[]): number {
  const byId = rules.findIndex((rule) => rule.id === display.id);
  if (byId >= 0) return byId;
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  const exact = rules.findIndex((rule) => !rule.id && rule.name !== undefined && same(rule.name, display.name));
  if (exact >= 0) return exact;
  return rules.findIndex((rule) => {
    if (rule.id || !rule.name) return false;
    const wanted = rule.name.toLowerCase();
    if (displays.some((other) => same(other.name, wanted))) return false;
    const matches = displays.filter((other) => other.name.toLowerCase().includes(wanted));
    return matches.length === 1 && matches[0].id === display.id;
  });
}

/**
 * Where `rule`, shown at `index`, is in `rules` now: by its ID, then its
 * name, so a queued save never edits or removes the wrong row. A rule with
 * neither keeps its place. -1 when it is gone.
 */
export function findRule(rules: DisplayRule[], rule: DisplayRule, index: number): number {
  if (rule.id !== undefined) return rules.findIndex((other) => other.id === rule.id);
  if (rule.name !== undefined) return rules.findIndex((other) => other.id === undefined && other.name === rule.name);
  return rules[index] && rules[index].id === undefined && rules[index].name === undefined ? index : -1;
}

/** The connected display a rule applies to, if any. */
export function displayOf(rules: DisplayRule[], index: number, displays: DisplayInfo[]): DisplayInfo | undefined {
  return displays.find((display) => ruleFor(rules, display, displays) === index);
}

/** Gaps in effect on `display`, after its rule, as `inner_for` and `tiling_area` read them. */
export function effectiveGaps(settings: TilingSettings, display: DisplayInfo | undefined, displays: DisplayInfo[]): Gaps {
  const rules = settings.displays ?? [];
  const rule = display ? rules[ruleFor(rules, display, displays)] : undefined;
  const global = innerAxes(settings.inner);
  const inner = rule?.inner === undefined ? global : innerAxes(rule.inner, global);
  const outer = outerSides(settings.outer);
  const sides = Object.fromEntries(SIDES.map((side) => [side, Math.max(0, rule?.outer?.[side] ?? outer[side])])) as Record<Side, number>;
  return { ...inner, ...sides };
}

/**
 * Scales two opposite edge gaps so together they leave at least half of
 * `length`, as `bounded` in rules.rs does.
 */
export function bounded(first: number, second: number, length: number): [number, number] {
  const limit = Math.max(0, Math.floor(length / 2));
  const total = first + second;
  if (total <= limit) return [first, second];
  const scaled = Math.floor(first * limit / total);
  return [scaled, limit - scaled];
}

/** The values a rule sets itself, by field; unset fields inherit. */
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

/**
 * Sets or clears (`null`) one of a rule's values, saving only what is set.
 * A rule's single inner number stays one number while both axes agree.
 */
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

/**
 * A new rule for a connected display: by name when no other connected
 * display shares it, otherwise by its ID.
 */
export function newRule(display: DisplayInfo, displays: DisplayInfo[]): DisplayRule {
  const shared = displays.filter((other) => other.name.toLowerCase() === display.name.toLowerCase()).length > 1;
  return shared ? { id: display.id } : { name: display.name };
}
