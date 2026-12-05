import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { DEFAULT_PRESET, copyName, presetValues, storedPreset } from "./preset";

// Tests run from src/nimble.
const studio = JSON.parse(readFileSync("../../docs/design/workspace-bar-studio/settings.json", "utf8")) as { default: unknown };

it("ships the studio's Default preset", () => {
  expect(DEFAULT_PRESET).toEqual(studio.default);
});

it("round-trips stored hundredths and fills gaps from Default", () => {
  const stored = storedPreset({ ...DEFAULT_PRESET, tint: 0.37, tracking: -0.015, theme: "black" });
  expect(stored.tint).toBe(37);
  expect(stored.tracking).toBe(-150);
  expect(presetValues(stored)).toEqual({ ...DEFAULT_PRESET, tint: 0.37, tracking: -0.015, theme: "black" });
  expect(presetValues({ capH: 9900, theme: "neon" as never })).toEqual({ ...DEFAULT_PRESET, capH: 36 });
  expect(presetValues(null)).toEqual(DEFAULT_PRESET);
});

it("names copies without clashing", () => {
  expect(copyName("Default", ["Default"])).toBe("Default copy");
  expect(copyName("Default", ["Default copy", "Default copy 2"])).toBe("Default copy 3");
});
