import { describe, expect, it } from "vitest";
import {
  HYPER_KEYS,
  HYPER_QUICK_PRESS_OPTIONS,
  hyperAttentionReason,
  hyperConfigEqual,
  hyperConfigFromStatus,
  hyperKeyCap,
  hyperKeyLabel,
  hyperKeySlotCode,
  hyperModifiersLabel,
  hyperQuickPressSummary,
  hyperSummary,
} from "./hyperOptions";

describe("hyperOptions", () => {
  it("lists every supported key and quick press action with labels, caps and slot codes", () => {
    expect(HYPER_KEYS.length).toBeGreaterThanOrEqual(9);
    expect(HYPER_QUICK_PRESS_OPTIONS.map((o) => o.value)).toEqual(["none", "escape", "capsLock"]);
    expect(hyperKeyLabel("capsLock")).toBe("Caps Lock (⇪)");
    expect(hyperKeyLabel("rightOption")).toBe("Right Option (⌥)");
    expect(hyperKeyCap("capsLock")).toBe("⇪ Caps Lock");
    expect(hyperKeyCap("rightCommand")).toBe("Right ⌘");
    expect(hyperKeyCap("rightOption")).toBe("Right ⌥");
    expect(hyperKeySlotCode("capsLock")).toBe("CapsLock");
    expect(hyperKeySlotCode("rightCommand")).toBe("MetaRight");
    expect(hyperKeySlotCode("leftControl")).toBe("ControlLeft");
  });

  it("formats modifiers with or without Shift and defaults missing fields", () => {
    expect(hyperModifiersLabel(true)).toBe("⌃⌥⇧⌘");
    expect(hyperModifiersLabel(false)).toBe("⌃⌥⌘");
    expect(hyperModifiersLabel(true, "windows")).toBe("Ctrl+Alt+Shift+Win");
    expect(hyperModifiersLabel(false, "linux")).toBe("Ctrl+Alt+Super");
    expect(hyperKeyLabel("rightCommand", "windows")).toBe("Right Win");
    expect(hyperKeyLabel("rightOption", "linux")).toBe("Right Alt");
    expect(hyperQuickPressSummary("none")).toBe("No quick press");
    expect(hyperQuickPressSummary("escape")).toBe("Quick press: Escape");
    expect(hyperQuickPressSummary("capsLock")).toBe("Quick press: Caps Lock");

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

  it("summarises the Hyper chord, quick press and attention state", () => {
    const active = { supported: true, enabled: true, key: "capsLock" as const, quickPress: "escape" as const, includeShift: false, active: true, error: null };
    expect(hyperSummary(active)).toBe("⌃⌥⌘ · Quick press: Escape");
    expect(hyperAttentionReason(active, true)).toBeNull();
    expect(hyperAttentionReason({ ...active, active: false }, false)).toBe("Needs Accessibility and Input Monitoring.");
    expect(hyperAttentionReason({ ...active, active: false }, true)).toBe("Hyper key is not active yet.");
    expect(hyperAttentionReason({ ...active, error: "Remap failed." }, true)).toBe("Remap failed.");
  });
});
