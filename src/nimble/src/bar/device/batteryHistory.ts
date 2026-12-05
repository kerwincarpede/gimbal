import type { DeviceBatterySample } from "./api";
import { LOW_BATTERY } from "./batteryPower";

/** How far back the Battery panel's chart reaches. Matches SPAN in history.rs. */
export const BATTERY_SPAN_SECONDS = 12 * 60 * 60;
/** One bar per half hour, matching INTERVAL in history.rs. */
export const BATTERY_BAR_SECONDS = 30 * 60;

export interface BatteryBar {
  /** The charge at the end of this half hour, or null before the first sample. */
  percent: number | null;
  state: "charging" | "low" | "battery" | "none";
}

/**
 * The last 12 hours as 24 half-hour bars ending at `end`, as in the studio.
 * Each bar shows the latest sample at or before its end.
 */
export function historyBars(samples: DeviceBatterySample[], end: number): BatteryBar[] {
  const count = BATTERY_SPAN_SECONDS / BATTERY_BAR_SECONDS;
  const sorted = [...samples].sort((a, b) => a.at - b.at);
  return Array.from({ length: count }, (_, index) => {
    const until = end - (count - 1 - index) * BATTERY_BAR_SECONDS;
    let latest: DeviceBatterySample | undefined;
    for (const sample of sorted) {
      if (sample.at > until) break;
      latest = sample;
    }
    if (!latest || until - latest.at > BATTERY_SPAN_SECONDS) return { percent: null, state: "none" as const };
    const state = latest.charging ? "charging" as const : latest.percent <= LOW_BATTERY ? "low" as const : "battery" as const;
    return { percent: latest.percent, state };
  });
}
