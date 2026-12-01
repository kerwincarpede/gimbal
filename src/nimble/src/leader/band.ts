import { useEffect, useState } from "react";
import { forget, remember, remembered } from "./storage";

/**
 * The keymap band's share of the page: its limits, and `initial`, the old
 * fixed default. A band nobody has moved starts there, then fits the map: it
 * never takes more of the page than `initial` did.
 */
export const BAND = { initial: 0.65, min: 0.3, max: 0.85 };
const STORAGE_KEY = "nimble.leaderCuts.mapHeight";

/**
 * `value` kept between the band's limits, to a thousandth: fine enough that
 * a dragged splitter stays under the pointer.
 */
export function clampBand(value: number): number {
  if (!Number.isFinite(value)) return BAND.initial;
  return Math.round(Math.max(BAND.min, Math.min(BAND.max, value)) * 1000) / 1000;
}

/**
 * A band saved on this computer, or null for one fitted to the map. A band
 * saved at exactly the old default was never chosen over it, so it fits too.
 */
function storedBand(): number | null {
  const stored = remembered(STORAGE_KEY);
  if (stored === null) return null;
  const value = Number(stored);
  if (!Number.isFinite(value) || value === BAND.initial) return null;
  return clampBand(value);
}

/** The keymap band: the share the user set, or one fitted to the map. */
export interface Band {
  /** The band's share of the page. */
  value: number;
  /** Whether the user set it, rather than it fitting the map. */
  manual: boolean;
  /** Sets the band, and remembers it on this computer. */
  set: (next: number) => void;
  /** Goes back to fitting the map, and forgets the band set. */
  reset: () => void;
  /** Fits the band to the map, while the user has not set one. */
  fit: (next: number) => void;
}

/** The keymap band's share of the page, remembered on this computer when the user sets it. */
export function useBand(): Band {
  const [manual, setManual] = useState(storedBand);
  const [fitted, setFitted] = useState(BAND.initial);
  useEffect(() => {
    if (manual === null) forget(STORAGE_KEY);
    else remember(STORAGE_KEY, String(manual));
  }, [manual]);
  return {
    value: manual ?? fitted,
    manual: manual !== null,
    set: (next) => setManual(clampBand(next)),
    reset: () => setManual(null),
    fit: (next) => setFitted(clampBand(next)),
  };
}

/**
 * What the map's column holds besides the keys, from its measured height
 * `column` with keys `key` pixels across `rows` rows, so the keys can be
 * sized to leave room for all of it.
 */
export function measuredChrome(column: number, key: number, rows: number): number {
  return Math.ceil(column - key * (rows + 0.75));
}

/**
 * The key size the map's width allows: `width` pixels for `cols` keys,
 * between 38px and 76px. A map 880px wide or more keeps a column beside the
 * board for the leaders, as the stylesheet lays it out.
 */
export function widthKey(width: number, cols: number): number {
  const rail = width >= 880 ? 14 + Math.min(180, Math.max(118, width * 0.14)) : 0;
  return Math.min(76, Math.max(38, (width - 38 - rail) / cols));
}

/** The map's room in a band nobody has moved. */
export interface Geometry {
  /** The page's height, which the band is a share of. */
  height: number;
  /** The map's width. */
  width: number;
  /** The keyboard's size, in keys. */
  rows: number;
  cols: number;
  /** What the map's column holds besides the keys. */
  chrome: number;
  /** The band's own border, which the map's column does not get. */
  border?: number;
}

/**
 * The smallest band, so the highest splitter, whose keys are as big as the
 * old default band made them, with room for everything around them: the
 * same as the old default when its height was what limited the keys.
 */
export function fittedBand({ height, width, rows, cols, chrome, border = 0 }: Geometry): number {
  if (height <= 0) return BAND.initial;
  const span = rows + 0.75;
  const key = Math.max(24, Math.min(widthKey(width, cols), (BAND.initial * height - chrome) / span));
  // Rounded up, so the band never leaves the keys a fraction of a pixel short.
  const share = Math.ceil(((key * span + chrome + border) / height) * 1000 - 1e-6) / 1000;
  return Math.min(BAND.initial, Math.max(BAND.min, share));
}
