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
