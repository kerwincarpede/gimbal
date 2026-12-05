import type { Displays } from "../presentation";
import { innerAxes, ruleFor, type DisplayInfo, type TilingSettings } from "../tiling";

export const MIN_SCALE = 0.42;
export const COMPACT_BAR = 300;
export const NUMBERS_BAR = 170;

export type MapLayout = "tiles" | "accordion";

export interface Rect { x: number; y: number; width: number; height: number }

export interface PlacedDisplay {
  display: Displays[number];
  rect: Rect;
  portrait: boolean;
  bar: "full" | "compact" | "numbers";
}

/** Places displays side by side in the order of their frames, aligned along the bottom, scaled to fit `room` points (never below 42%). */
export function placeDisplays(displays: Displays, room: number, gap = 24) {
  const ordered = [...displays].sort((a, b) => a.workArea.x - b.workArea.x || a.workArea.y - b.workArea.y);
  const total = ordered.reduce((sum, display) => sum + display.workArea.width, 0);
  const free = Math.max(0, room - gap * Math.max(0, ordered.length - 1));
  // A desktop is drawn at a fraction of its points; 0.2 is the largest drawn scale so one display never fills the page.
  const fit = total > 0 ? Math.min(0.2, free / total) : 0.2;
  const scale = Math.max(fit, MIN_SCALE * 0.2);
  const tallest = Math.max(0, ...ordered.map((display) => display.workArea.height * scale));
  let x = 0;
  const placed: PlacedDisplay[] = ordered.map((display) => {
    const width = display.workArea.width * scale;
    const height = display.workArea.height * scale;
    const rect = { x, y: tallest - height, width, height };
    x += width + gap;
    const points = display.workArea.width;
    return {
      display, rect, portrait: display.workArea.height > display.workArea.width,
      bar: points < NUMBERS_BAR ? "numbers" : points < COMPACT_BAR ? "compact" : "full",
    };
  });
  return { placed, scale: scale / 0.2, width: Math.max(0, x - gap), height: tallest, scrolls: fit < MIN_SCALE * 0.2 };
}

/** Sample windows for a drawn display: three on a monitor, two on a laptop or a portrait display. Percentages of the area. */
export function sampleWindows(area: Rect, layout: MapLayout, gap: number, small: boolean): Rect[] {
  const count = small ? 2 : 3;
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
  const main = count === 2 ? (inner.width - g) / 2 : (inner.width - g) * 0.55;
  const side = inner.width - g - main;
  if (count === 2) return [{ ...inner, width: main }, { x: inner.x + main + g, y: inner.y, width: side, height: inner.height }];
  const half = (inner.height - g) / 2;
  return [
    { ...inner, width: main },
    { x: inner.x + main + g, y: inner.y, width: side, height: half },
    { x: inner.x + main + g, y: inner.y + half + g, width: side, height: half },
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
