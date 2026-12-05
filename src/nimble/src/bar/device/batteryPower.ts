import type { DeviceBattery } from "./api";

export const LOW_BATTERY = 20;

export function batteryPower(battery: DeviceBattery): "low" | "charging" | "full" | "battery" {
  const { kind } = battery.power;
  if (kind === "charging") return "charging";
  if (kind === "charged" || kind === "pluggedIn") return "full";
  return battery.percent <= LOW_BATTERY ? "low" : "battery";
}
