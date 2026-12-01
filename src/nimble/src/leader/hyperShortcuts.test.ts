import { describe, expect, it } from "vitest";
import { hyperShortcutKey } from "./hyperShortcuts";

describe("hyperShortcutKey", () => {
  it("maps letters, digits, punctuation and named keys to shortcut codes", () => {
    expect(hyperShortcutKey("a")).toBe("KeyA");
    expect(hyperShortcutKey("A")).toBe("KeyA");
    expect(hyperShortcutKey("3")).toBe("Digit3");
    expect(hyperShortcutKey(";")).toBe("Semicolon");
    expect(hyperShortcutKey("\\")).toBe("Backslash");
    expect(hyperShortcutKey("F12")).toBe("F12");
    expect(hyperShortcutKey("Numpad5")).toBe("Numpad5");
    expect(hyperShortcutKey("Space")).toBe("Space");
    expect(hyperShortcutKey("!")).toBeNull();
    expect(hyperShortcutKey("é")).toBeNull();
  });
});
