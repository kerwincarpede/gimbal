import type { DeviceBattery } from "./api";

/** At or below this charge, on battery, the reading turns red. */
export const LOW_BATTERY = 20;

/** The battery's state as the bar draws it: `low`, `charging`, `full` on power, or `battery`. */
export function batteryPower(battery: DeviceBattery): "low" | "charging" | "full" | "battery" {
  const { kind } = battery.power;
  if (kind === "charging") return "charging";
  if (kind === "charged" || kind === "pluggedIn") return "full";
  return battery.percent <= LOW_BATTERY ? "low" : "battery";
}
