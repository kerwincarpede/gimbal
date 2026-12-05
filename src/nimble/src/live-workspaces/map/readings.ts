import type { BarDisplayStatus } from "../../bar/api";
import { arrangeWidgets } from "../../bar/widgets";
import type { BarPart } from "../selection";

export type Reading = Exclude<BarPart, "numbers">;

const READING_IDS: Record<Reading, string> = {
  frontApp: "frontApp", aiUsage: "ai", cpu: "cpu", memory: "memory", battery: "battery", volume: "volume", clock: "clock",
};

export function widgetId(reading: Reading): string {
  return READING_IDS[reading];
}

export function hiddenReadings(displays: BarDisplayStatus[]): Record<string, Reading[]> {
  const readings = Object.keys(READING_IDS) as Reading[];
  return Object.fromEntries(displays.map((display) => {
    const off = new Set(arrangeWidgets(display.widgets).filter((choice) => !choice.enabled).map((choice) => choice.id));
    return [display.id, readings.filter((reading) => off.has(widgetId(reading)))];
  }));
}
