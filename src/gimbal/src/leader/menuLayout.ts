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
  column: number;
  row: number;
  /** How far the key is from the middle of the keyboard: the ripple reaches it in this order. */
  wave: number;
}

/**
 * Places each key where it sits on the keyboard. A key with no place there,
 * such as `F5` or `Num 1`, or a second key on a taken place, such as `A`
 * beside `a`, goes in the rows below, left to right.
 */
export function gridSpots(keys: string[]): GridSpot[] {
  const taken = new Set<string>();
  let extra = 0;
  return keys.map((key) => {
    const home = [...key].length === 1 ? KEYBOARD.get(key.toLowerCase()) : undefined;
    let column: number;
    let row: number;
    if (home && !taken.has(home.join())) {
      [column, row] = home;
    } else {
      column = extra % GRID_COLUMNS;
      row = EXTRA_ROW + Math.floor(extra / GRID_COLUMNS);
      extra += 1;
    }
    taken.add(`${column},${row}`);
    return { column, row, wave: Math.round(Math.hypot(column - 4.5, (row - 1.5) * 1.6) * 1.4) };
  });
}

/** How many rows the Key grid needs for `spots`: the four keyboard rows, and any below. */
export function gridRows(spots: GridSpot[]): number {
  return Math.max(EXTRA_ROW, ...spots.map((spot) => spot.row + 1));
}

/** The radius keys sit at around the Ring's hub, in pixels. */
export const RING_RADIUS = 124;

/** Where the key `index` of `count` sits around the hub, clockwise from the top, from the centre in pixels. */
export function ringSpot(index: number, count: number, radius = RING_RADIUS): { x: number; y: number } {
  const angle = -Math.PI / 2 + (index / Math.max(count, 1)) * Math.PI * 2;
  // `+ 0` turns -0 into 0.
  return { x: Math.round(Math.cos(angle) * radius) + 0, y: Math.round(Math.sin(angle) * radius) + 0 };
}

/** The keyboard's keys as faint outlines behind the Key grid's keycaps. */
export const GRID_GHOSTS: { key: string; column: number; row: number }[] = [...KEYBOARD].map(([key, [column, row]]) => ({ key, column, row }));
