import { expect, it } from "vitest";
import { BATTERY_SPAN_SECONDS, historyPath } from "./batteryHistory";

it("draws the last 12 hours of charge across the chart", () => {
  const end = 100_000;
  const samples = [
    { at: end - BATTERY_SPAN_SECONDS - 60, percent: 100, charging: false },
    { at: end - BATTERY_SPAN_SECONDS, percent: 100, charging: false },
    { at: end - BATTERY_SPAN_SECONDS / 2, percent: 50, charging: false },
    { at: end, percent: 20, charging: true },
  ];
  const { line, area } = historyPath(samples, end, 240, 50);
  expect(line).toBe("M0.0,0.0L120.0,25.0L240.0,40.0");
  expect(area).toBe(`${line}L240.0,50L0.0,50Z`);
  expect(historyPath([], end, 240, 50)).toEqual({ line: "", area: "" });
});
