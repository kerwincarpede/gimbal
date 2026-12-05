export const DOUBLE_PRESS_MS = 450;
const DOUBLE_PRESS_SLOP = 6;

export function doublePress(): (time: number, x: number, y: number) => boolean {
  let last: { time: number; x: number; y: number } | null = null;
  return (time, x, y) => {
    const double = !!last && time - last.time <= DOUBLE_PRESS_MS && Math.hypot(x - last.x, y - last.y) <= DOUBLE_PRESS_SLOP;
    last = double ? null : { time, x, y };
    return double;
  };
}
