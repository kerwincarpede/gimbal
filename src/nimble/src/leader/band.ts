import { useEffect, useState } from "react";
import { forget, remember, remembered } from "./storage";

export const BAND = { initial: 0.65, min: 0.3, max: 0.85 };
const STORAGE_KEY = "nimble.leaderCuts.mapHeight";

export function clampBand(value: number): number {
  if (!Number.isFinite(value)) return BAND.initial;
  return Math.round(Math.max(BAND.min, Math.min(BAND.max, value)) * 1000) / 1000;
}

function storedBand(): number | null {
  const stored = remembered(STORAGE_KEY);
  if (stored === null) return null;
  const value = Number(stored);
  if (!Number.isFinite(value) || value === BAND.initial) return null;
  return clampBand(value);
}

export interface Band {
  value: number;
  manual: boolean;
  set: (next: number) => void;
  reset: () => void;
  fit: (next: number) => void;
}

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

export function measuredChrome(column: number, key: number, rows: number): number {
  return Math.ceil(column - key * (rows + 0.75));
}

export function widthKey(width: number, cols: number): number {
  const rail = width >= 880 ? 14 + Math.min(180, Math.max(118, width * 0.14)) : 0;
  return Math.min(76, Math.max(38, (width - 38 - rail) / cols));
}

export interface Geometry {
  height: number;
  width: number;
  rows: number;
  cols: number;
  chrome: number;
  border?: number;
}

export function fittedBand({ height, width, rows, cols, chrome, border = 0 }: Geometry): number {
  if (height <= 0) return BAND.initial;
  const span = rows + 0.75;
  const key = Math.max(24, Math.min(widthKey(width, cols), (BAND.initial * height - chrome) / span));
  const share = Math.ceil(((key * span + chrome + border) / height) * 1000 - 1e-6) / 1000;
  return Math.min(BAND.initial, Math.max(BAND.min, share));
}
