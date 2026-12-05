import type { DeviceBatterySample } from "./api";

/** How far back the Battery panel's chart reaches. Matches SPAN in history.rs. */
export const BATTERY_SPAN_SECONDS = 12 * 60 * 60;

/** A step-free line and filled area for samples ending at `end`, scaled to the chart. */
export function historyPath(samples: DeviceBatterySample[], end: number, width: number, height: number) {
  const start = end - BATTERY_SPAN_SECONDS;
  const points = samples
    .filter((sample) => sample.at >= start && sample.at <= end)
    .map((sample) => {
      const x = ((sample.at - start) / BATTERY_SPAN_SECONDS) * width;
      const y = height - (Math.max(0, Math.min(100, sample.percent)) / 100) * height;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    });
  if (!points.length) return { line: "", area: "" };
  const line = `M${points.join("L")}`;
  const first = points[0].split(",")[0];
  const last = points[points.length - 1].split(",")[0];
  return { line, area: `${line}L${last},${height}L${first},${height}Z` };
}
