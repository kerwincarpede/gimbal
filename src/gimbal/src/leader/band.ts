import { useEffect, useState } from "react";
import { remember, remembered } from "./storage";

/** The keymap band's share of the page's height: its default and limits. */
export const BAND = { initial: 0.65, min: 0.3, max: 0.85 };
const STORAGE_KEY = "gimbal.leaderCuts.mapHeight";

/** `value` kept between the band's limits, to a hundredth. */
export function clampBand(value: number): number {
  if (!Number.isFinite(value)) return BAND.initial;
  return Math.round(Math.max(BAND.min, Math.min(BAND.max, value)) * 100) / 100;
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

/** The height the band holds besides the keys, in pixels, until it is measured. Mirrors --map-chrome in leader.css. */
export const MAP_CHROME = 215;

/**
 * What the map's column holds besides the keys, from its measured height,
 * so the keys can be sized to leave room for all of it.
 */
export function measuredChrome(column: number, key: number, rows: number): number {
  return Math.ceil(column - key * (rows + 0.75));
}

/**
 * The largest band the map can fill, as a share of a page `page` pixels
 * tall: past it, the map's width already holds the keys at `key` pixels,
 * so more height would only add empty room. Null without a page.
 */
export function bandCap(key: number, rows: number, chrome: number, page: number): number | null {
  if (!(key > 0 && rows > 0 && page > 0)) return null;
  return clampBand(Math.ceil(((chrome + key * (rows + 0.75)) / page) * 100) / 100);
}

/** The key size the map's width allows: `width` pixels for `cols` keys, between 38px and 76px. */
export function widthKey(width: number, cols: number): number {
  return Math.min(76, Math.max(38, (width - 38) / cols));
}
