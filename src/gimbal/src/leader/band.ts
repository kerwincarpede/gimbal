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
 * Whether the keys are smaller than the band's height allows, so the band
 * has room to spare: the map's width, or the largest key size, holds them.
 * `key` is a key's size, `room` the band's height and `chrome` what it holds
 * besides the keys, in pixels.
 */
export function hasSlack(key: number, room: number, rows: number, chrome = MAP_CHROME): boolean {
  if (!(key > 0 && room > 0 && rows > 0)) return false;
  return key < (room - chrome) / (rows + 0.75) - 1;
}

/**
 * What the map's column holds besides the keys, from its measured height,
 * so the keys can be sized to leave room for all of it.
 */
export function measuredChrome(column: number, key: number, rows: number): number {
  return Math.ceil(column - key * (rows + 0.75));
}

/**
 * The band, no taller than its content needs: once the keys are as large as
 * the map's width allows, a taller band would only add empty room, and the
 * splitter would move without anything on the page moving. `natural` and
 * `page` are heights in pixels; without them the band is kept as it is.
 */
export function fitBand(band: number, natural: number, page: number): number {
  if (!(natural > 0 && page > 0)) return band;
  const most = Math.ceil((natural / page) * 100) / 100;
  return band > most ? clampBand(most) : band;
}
