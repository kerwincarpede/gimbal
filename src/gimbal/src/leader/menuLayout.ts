/** Where each key sits in the Key grid, Dock and Ring menu styles, and when it arrives. */

/** The distance between neighbouring keycaps in the Key grid, in pixels. */
export const GRID_PITCH = 56;
/** Keys a row of the Key grid holds before it wraps. */
const GRID_COLUMNS = 10;
/** The first row below the keyboard, where keys with no place on it go. */
const EXTRA_ROW = 4;

/** The keyboard's letter and number rows, each with its stagger in keys. */
const ROWS: [string, number][] = [
  ["1234567890", 0],
  ["qwertyuiop", 0.5],
  ["asdfghjkl", 0.75],
  ["zxcvbnm", 1.25],
];

const KEYBOARD = new Map<string, [number, number]>(ROWS.flatMap(([keys, offset], row) => [...keys].map((key, column) => [key, [offset + column, row]] as [string, [number, number]])));

/** A keycap's place in the Key grid, in keys from the top-left, and its turn in the ripple. */
export interface GridSpot {
  /** Whether the key has no place on the keyboard and goes in the scrolling area below it. */
  extra: boolean;
  column: number;
  row: number;
  /** How far the key is from the middle of the keyboard: the ripple reaches it in this order. */
  wave: number;
}

/**
 * Places each key where it sits on the keyboard. A key with no place there,
 * such as `F5` or `Num 1`, or a second key on a taken place, such as `A`
 * beside `a`, goes in the rows below, left to right; those rows scroll
 * inside the menu, so the keyboard keeps its size however many there are.
 */
export function gridSpots(keys: string[]): GridSpot[] {
  const taken = new Set<string>();
  let extra = 0;
  return keys.map((key) => {
    const home = [...key].length === 1 ? KEYBOARD.get(key.toLowerCase()) : undefined;
    let column: number;
    let row: number;
    const spare = !home || taken.has(home.join());
    if (!spare) {
      [column, row] = home;
    } else {
      column = extra % GRID_COLUMNS;
      row = EXTRA_ROW + Math.floor(extra / GRID_COLUMNS);
      extra += 1;
    }
    taken.add(`${column},${row}`);
    return { extra: spare, column, row, wave: Math.round(Math.hypot(column - 4.5, (row - 1.5) * 1.6) * 1.4) };
  });
}

/**
 * How big the Ring's keys are: a labelled keycap while a menu is short, a
 * smaller one up to a dozen keys, then a bare keycap (its label kept for
 * screen readers and on hover) in two rings.
 */
export type RingTier = "full" | "mid" | "small";

/** Each tier's key box, in pixels: no two boxes in a ring overlap. */
export const RING_BOXES: Record<RingTier, { width: number; height: number }> = {
  full: { width: 72, height: 60 },
  mid: { width: 58, height: 46 },
  small: { width: 30, height: 30 },
};

/** The radius keys sit at in one ring, by tier, and the two radii of the small tier's rings. */
const RING_RADIUS = { full: 124, mid: 126 };
const OUTER_RADIUS = 150;
const INNER_RADIUS = 108;

/** Where the key `index` of `count` sits around the hub, clockwise from the top, from the centre in pixels. */
export function ringSpot(index: number, count: number, radius: number = RING_RADIUS.full, turn = 0): { x: number; y: number } {
  const angle = -Math.PI / 2 + (index / Math.max(count, 1)) * Math.PI * 2 + turn;
  // `+ 0` turns -0 into 0.
  return { x: Math.round(Math.cos(angle) * radius) + 0, y: Math.round(Math.sin(angle) * radius) + 0 };
}

/**
 * Lays `count` keys around the 340 px Ring so none overlap, up to 37 keys:
 * one ring of labelled keys up to 12, then an outer and an inner ring of bare
 * keycaps shared by their length, the inner one turned half a step.
 */
export function ringLayout(count: number): { tier: RingTier; spots: { x: number; y: number }[] } {
  if (count <= 12) {
    const tier = count <= 8 ? "full" : "mid";
    return { tier, spots: Array.from({ length: count }, (_, i) => ringSpot(i, count, RING_RADIUS[tier])) };
  }
  const outer = Math.ceil((count * OUTER_RADIUS) / (OUTER_RADIUS + INNER_RADIUS));
  const inner = count - outer;
  return {
    tier: "small",
    spots: [
      ...Array.from({ length: outer }, (_, i) => ringSpot(i, outer, OUTER_RADIUS)),
      ...Array.from({ length: inner }, (_, i) => ringSpot(i, inner, INNER_RADIUS, Math.PI / inner)),
    ],
  };
}

/** The keyboard's keys as faint outlines behind the Key grid's keycaps. */
export const GRID_GHOSTS: { key: string; column: number; row: number }[] = [...KEYBOARD].map(([key, [column, row]]) => ({ key, column, row }));
