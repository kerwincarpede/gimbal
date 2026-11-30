import { describe, expect, it } from "vitest";
import {
  HYPER_KEYS,
  HYPER_QUICK_PRESS_OPTIONS,
  hyperConfigEqual,
  hyperConfigFromStatus,
  hyperKeyLabel,
  hyperKeySlotCode,
  hyperModifiersGlyph,
} from "./hyperOptions";

describe("hyperOptions", () => {
  it("lists every supported key and quick press action with labels and slot codes", () => {
    expect(HYPER_KEYS.length).toBeGreaterThanOrEqual(9);
    expect(HYPER_QUICK_PRESS_OPTIONS.map((o) => o.value)).toEqual(["none", "escape", "capsLock"]);
    expect(hyperKeyLabel("capsLock")).toBe("Caps Lock (⇪)");
    expect(hyperKeyLabel("rightOption")).toBe("Right Option (⌥)");
    expect(hyperKeySlotCode("capsLock")).toBe("CapsLock");
    expect(hyperKeySlotCode("rightCommand")).toBe("MetaRight");
    expect(hyperKeySlotCode("leftControl")).toBe("ControlLeft");
  });

  it("formats modifiers with or without Shift and defaults missing fields", () => {
    expect(hyperModifiersGlyph(true)).toBe("⌃⌥⇧⌘");
    expect(hyperModifiersGlyph(false)).toBe("⌃⌥⌘");

    const fromLegacy = hyperConfigFromStatus({
      supported: true,
      enabled: true,
      active: true,
      error: null,
    });
    expect(fromLegacy).toEqual({
      enabled: true,
      key: "capsLock",
      quickPress: "none",
      includeShift: true,
      secureInput: false,
    });
    expect(hyperConfigEqual(fromLegacy, { ...fromLegacy })).toBe(true);
    expect(hyperConfigEqual(fromLegacy, { ...fromLegacy, includeShift: false })).toBe(false);
  });
});
