import { expect, it } from "vitest";
import { batteryPower } from "./DeviceWidget";

it("marks low battery at 20% or less on battery, and power states otherwise", () => {
  expect(batteryPower({ percent: 20, power: { kind: "discharging", minutes: 40 } })).toBe("low");
  expect(batteryPower({ percent: 21, power: { kind: "discharging", minutes: null } })).toBe("battery");
  expect(batteryPower({ percent: 10, power: { kind: "charging", minutes: 30 } })).toBe("charging");
  expect(batteryPower({ percent: 100, power: { kind: "charged" } })).toBe("full");
  expect(batteryPower({ percent: 80, power: { kind: "pluggedIn" } })).toBe("full");
});
