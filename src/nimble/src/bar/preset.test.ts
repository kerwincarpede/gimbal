import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { DEFAULT_PRESET, copyName, presetValues, storedPreset } from "./preset";

// Tests run from src/nimble.
const studio = JSON.parse(readFileSync("../../docs/design/workspace-bar-studio/settings.json", "utf8")) as { default: unknown };

it("ships the studio's Default preset, inset from the side and with the capsules at the edges", () => {
  // Nimble keeps the capsules clear of the display's top edge and of the dot
  // macOS draws while recording.
  expect(DEFAULT_PRESET).toEqual({ ...(studio.default as object), inset: 6, edge: 28, capAlign: "edges" });
});

it("round-trips stored hundredths and fills gaps from Default", () => {
  const stored = storedPreset({ ...DEFAULT_PRESET, tint: 0.37, tracking: -0.015, theme: "black" });
  expect(stored.tint).toBe(37);
  expect(stored.tracking).toBe(-150);
  expect(presetValues(stored)).toEqual({ ...DEFAULT_PRESET, tint: 0.37, tracking: -0.015, theme: "black" });
  expect(presetValues({ capH: 9900, theme: "neon" as never })).toEqual({ ...DEFAULT_PRESET, capH: 36 });
  expect(presetValues(null)).toEqual(DEFAULT_PRESET);
});

it("sizes the capsule row as Rust does, with shadow room and the notch tab", async () => {
  const { capsuleRow } = await import("./preset");
  expect(capsuleRow(DEFAULT_PRESET, true)).toBe(46);
  expect(capsuleRow({ ...DEFAULT_PRESET, extH: 40, capH: 20, inset: 0 }, false)).toBe(40);
  expect(capsuleRow({ ...DEFAULT_PRESET, extH: 40, capH: 20, inset: 0 }, true)).toBe(28);
});

it("names copies without clashing", () => {
  expect(copyName("Default", ["Default"])).toBe("Default copy");
  expect(copyName("Default", ["Default copy", "Default copy 2"])).toBe("Default copy 3");
});
