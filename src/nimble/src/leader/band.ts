import { useEffect, useState } from "react";
import { remember, remembered } from "./storage";

/** The keymap band's share of the page's height: its default and limits. */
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

/** The keymap band's share of the page, remembered on this computer. */
export function useBand(): [number, (next: number) => void] {
  const [band, setBand] = useState(() => {
    const stored = remembered(STORAGE_KEY);
    return stored === null ? BAND.initial : clampBand(Number(stored));
  });
  useEffect(() => remember(STORAGE_KEY, String(band)), [band]);
  return [band, (next: number) => setBand(clampBand(next))];
}

/**
 * What the map's column holds besides the keys, from its measured height
 * `column` with keys `key` pixels across `rows` rows, so the keys can be
 * sized to leave room for all of it.
 */
export function measuredChrome(column: number, key: number, rows: number): number {
  return Math.ceil(column - key * (rows + 0.75));
}

/** The key size the map's width allows: `width` pixels for `cols` keys, between 38px and 76px. */
export function widthKey(width: number, cols: number): number {
  return Math.min(76, Math.max(38, (width - 38) / cols));
}
