import type { Displays } from "../presentation";
import { innerAxes, ruleFor, type DisplayInfo, type TilingSettings } from "../tiling";

export const MIN_SCALE = 0.2;
export const COMPACT_BAR = 230;
export const NUMBERS_BAR = 110;

export type MapLayout = "tiles" | "accordion";

export interface Rect { x: number; y: number; width: number; height: number }

export interface PlacedDisplay {
  display: Displays[number];
  rect: Rect;
  portrait: boolean;
  bar: "full" | "compact" | "numbers";
}

/** Points to drawn pixels at 100%: a 1512-point laptop is drawn about 450 pixels wide. */
const BASE = 0.3;

export function placeDisplays(displays: Displays, room: number, gap = 24) {
  const ordered = [...displays].sort((a, b) => a.workArea.x - b.workArea.x || a.workArea.y - b.workArea.y);
  const total = ordered.reduce((sum, display) => sum + display.workArea.width, 0);
  const free = Math.max(0, room - gap * Math.max(0, ordered.length - 1));
    const fit = total > 0 ? Math.min(BASE, free / total) : BASE;
  const scale = Math.max(fit, MIN_SCALE * BASE);
  const tallest = Math.max(0, ...ordered.map((display) => display.workArea.height * scale));
  let x = 0;
  const placed: PlacedDisplay[] = ordered.map((display) => {
    const width = display.workArea.width * scale;
    const height = display.workArea.height * scale;
    const rect = { x, y: tallest - height, width, height };
    x += width + gap;
    return {
      display, rect, portrait: display.workArea.height > display.workArea.width,
      bar: width < NUMBERS_BAR ? "numbers" : width < COMPACT_BAR ? "compact" : "full",
    };
  });
  return { placed, scale: scale / BASE, width: Math.max(0, x - gap), height: tallest, scrolls: fit < MIN_SCALE * BASE };
}

/** Sample windows for a drawn display: three on a monitor, two on a laptop or a portrait display. Percentages of the area. */
export const MAX_DRAWN = 6;

export function sampleWindows(area: Rect, layout: MapLayout, gap: number, small: boolean, windows?: number): Rect[] {
  const count = windows === undefined ? (small ? 2 : 3) : Math.max(0, Math.min(windows, MAX_DRAWN));
  if (count === 0) return [];
  const g = Math.max(0, gap);
  const inner = { x: g, y: g, width: Math.max(0, area.width - g * 2), height: Math.max(0, area.height - g * 2) };
  const portrait = area.height > area.width;
  if (layout === "accordion") {
    const step = Math.min(g + 4, inner.width / 8);
    return Array.from({ length: count }, (_, index) => ({
      x: inner.x + step * index, y: inner.y, width: inner.width - step * (count - 1), height: inner.height,
    }));
  }
  if (portrait) {
    const height = (inner.height - g * (count - 1)) / count;
    return Array.from({ length: count }, (_, index) => ({ x: inner.x, y: inner.y + (height + g) * index, width: inner.width, height }));
  }
  if (count === 1) return [inner];
  const main = count === 2 ? (inner.width - g) / 2 : (inner.width - g) * 0.55;
  const side = inner.width - g - main;
  const rest = count - 1;
  const height = (inner.height - g * (rest - 1)) / rest;
  return [
    { ...inner, width: main },
    ...Array.from({ length: rest }, (_, index) => ({ x: inner.x + main + g, y: inner.y + (height + g) * index, width: side, height })),
  ];
}

/** A display's layout and gap: its own rule when it has one, else the defaults. */
export function displayLayout(tiling: TilingSettings | null, display: DisplayInfo | undefined, displays: DisplayInfo[]): { layout: MapLayout; gap: number; own: boolean } {
  const rules = tiling?.displays ?? [];
  const index = display ? ruleFor(rules, display, displays) : -1;
  const rule = index >= 0 ? rules[index] : undefined;
  const layout = rule?.layout === "accordion" || rule?.layout === "tiles" ? rule.layout : tiling?.layout === "accordion" ? "accordion" : "tiles";
  const gap = innerAxes(rule?.inner ?? tiling?.inner).horizontal;
  return { layout, gap, own: rule?.layout !== undefined };
}
