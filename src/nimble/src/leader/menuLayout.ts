export const GRID_PITCH = 56;
const GRID_COLUMNS = 10;
const EXTRA_ROW = 4;

const ROWS: [string, number][] = [
  ["1234567890", 0],
  ["qwertyuiop", 0.5],
  ["asdfghjkl", 0.75],
  ["zxcvbnm", 1.25],
];

const KEYBOARD = new Map<string, [number, number]>(ROWS.flatMap(([keys, offset], row) => [...keys].map((key, column) => [key, [offset + column, row]] as [string, [number, number]])));

export interface GridSpot {
  extra: boolean;
  column: number;
  row: number;
  wave: number;
}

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

export type RingTier = "full" | "mid" | "small";

export const RING_BOXES: Record<RingTier, { width: number; height: number }> = {
  full: { width: 72, height: 60 },
  mid: { width: 58, height: 46 },
  small: { width: 30, height: 30 },
};

const RING_RADIUS = { full: 124, mid: 126 };
const OUTER_RADIUS = 150;
const INNER_RADIUS = 108;

export function ringSpot(index: number, count: number, radius: number = RING_RADIUS.full, turn = 0): { x: number; y: number } {
  const angle = -Math.PI / 2 + (index / Math.max(count, 1)) * Math.PI * 2 + turn;
  return { x: Math.round(Math.cos(angle) * radius) + 0, y: Math.round(Math.sin(angle) * radius) + 0 };
}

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

export const GRID_GHOSTS: { key: string; column: number; row: number }[] = [...KEYBOARD].map(([key, [column, row]]) => ({ key, column, row }));
