/** The longest gap between two presses of a double press, in milliseconds. */
export const DOUBLE_PRESS_MS = 450;
/** How far apart, in pixels, the two presses of a double press may be. */
const DOUBLE_PRESS_SLOP = 6;

/**
 * Notices a second press soon after the first in the same spot. Splitters
 * use it instead of `dblclick`, which a webview can drop once the first
 * press captures the pointer for a drag.
 */
export function doublePress(): (time: number, x: number, y: number) => boolean {
  let last: { time: number; x: number; y: number } | null = null;
  return (time, x, y) => {
    const double = !!last && time - last.time <= DOUBLE_PRESS_MS && Math.hypot(x - last.x, y - last.y) <= DOUBLE_PRESS_SLOP;
    last = double ? null : { time, x, y };
    return double;
  };
}
