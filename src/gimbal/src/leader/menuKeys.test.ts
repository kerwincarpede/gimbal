import { describe, expect, it } from "vitest";
import { MENU_KEY_NAMES, RESERVED_ITEM_KEYS, isNamedKey, isReservedKey, keyCap, keySpoken, keyText, menuKeyOf, menuKeyProblem } from "./menuKeys";

describe("menuKeyOf", () => {
  it("keeps printable characters, shifted punctuation included", () => {
    expect(menuKeyOf({ key: "a", code: "KeyA" })).toBe("a");
    expect(menuKeyOf({ key: "A", code: "KeyA" })).toBe("A");
    expect(menuKeyOf({ key: "/", code: "Slash" })).toBe("/");
    expect(menuKeyOf({ key: "?", code: "Slash" })).toBe("?");
    expect(menuKeyOf({ key: "!", code: "Digit1" })).toBe("!");
  });

  it("tells a numpad digit from the digit above the letters", () => {
    expect(menuKeyOf({ key: "5", code: "Digit5" })).toBe("5");
    expect(menuKeyOf({ key: "5", code: "Numpad5" })).toBe("Numpad5");
    // With Num Lock off the key reports a navigation key, but it is still the numpad key.
    expect(menuKeyOf({ key: "ArrowLeft", code: "Numpad4" })).toBe("Numpad4");
    expect(menuKeyOf({ key: "Enter", code: "NumpadEnter" })).toBe("NumpadEnter");
    expect(menuKeyOf({ key: "+", code: "NumpadAdd" })).toBe("NumpadAdd");
    expect(menuKeyOf({ key: "Enter", code: "Enter" })).toBe("Enter");
    // The Mac numpad's = is not the = beside the top-row 0.
    expect(menuKeyOf({ key: "=", code: "NumpadEqual" })).toBe("NumpadEqual");
    expect(menuKeyOf({ key: "=", code: "Equal" })).toBe("=");
  });

  it("names function, editing, navigation and whitespace keys", () => {
    expect(menuKeyOf({ key: "F5", code: "F5" })).toBe("F5");
    expect(menuKeyOf({ key: "Tab", code: "Tab" })).toBe("Tab");
    expect(menuKeyOf({ key: " ", code: "Space" })).toBe("Space");
    expect(menuKeyOf({ key: "PageDown", code: "PageDown" })).toBe("PageDown");
    expect(menuKeyOf({ key: "ArrowUp", code: "ArrowUp" })).toBe("ArrowUp");
    expect(menuKeyOf({ key: "Delete" })).toBe("Delete");
  });

  it("passes Escape and Backspace through for the menu, and ignores modifiers and dead keys", () => {
    expect(menuKeyOf({ key: "Escape", code: "Escape" })).toBe("Escape");
    expect(menuKeyOf({ key: "Backspace", code: "Backspace" })).toBe("Backspace");
    for (const key of ["Shift", "Control", "CapsLock", "Dead", "Unidentified", "ContextMenu"]) expect(menuKeyOf({ key })).toBeNull();
  });
});

describe("menuKeyProblem", () => {
  it("accepts single characters and named keys", () => {
    for (const key of ["a", "Z", "5", "!", "/", ...MENU_KEY_NAMES]) expect(menuKeyProblem(key)).toBeNull();
  });

  it("refuses reserved, blank and unknown keys", () => {
    for (const key of RESERVED_ITEM_KEYS) expect(menuKeyProblem(key)).toBe(`${key} is kept for help, cancel and going up.`);
    expect(menuKeyProblem("")).toBe('"" is not a single key.');
    expect(menuKeyProblem(" ")).toBe('" " is not a single key.');
    expect(menuKeyProblem("CapsLock")).toBe('"CapsLock" is not a single key.');
    expect(menuKeyProblem("F25")).not.toBeNull();
  });

  it("classifies keys", () => {
    expect(isNamedKey("F12")).toBe(true);
    expect(isNamedKey("Numpad0")).toBe(true);
    expect(isNamedKey("a")).toBe(false);
    expect(isReservedKey("?")).toBe(true);
    expect(isReservedKey("/")).toBe(false);
  });
});

describe("key legends", () => {
  it("engraves keys as the map shows them", () => {
    expect(keyCap("a")).toBe("A");
    expect(keyCap("1")).toBe("1");
    expect(keyCap("C")).toBe("⇧C");
    expect(keyCap(";")).toBe(";");
    expect(keyCap("F5")).toBe("F5");
    expect(keyCap("Numpad5", "windows")).toBe("Num 5");
  });

  it("prints named keys as each platform does", () => {
    expect(keyText("a", "macos")).toBe("a");
    expect(keyText("Tab", "macos")).toBe("⇥");
    expect(keyText("Tab", "windows")).toBe("Tab");
    expect(keyText("Delete", "macos")).toBe("⌦");
    expect(keyText("Delete", "linux")).toBe("Del");
    expect(keyText("PageUp", "windows")).toBe("PgUp");
    expect(keyText("ArrowUp", "linux")).toBe("↑");
    expect(keyText("NumpadAdd", "windows")).toBe("Num +");
    expect(keyText("NumpadEnter", "macos")).toBe("Num ↩");
    expect(keyText("NumpadEnter", "linux")).toBe("Num Enter");
    expect(keyText("Escape", "macos")).toBe("esc");
    expect(keyText("Space", "linux")).toBe("Space");
  });

  it("names keys for screen readers", () => {
    expect(keySpoken("a")).toBe("A");
    expect(keySpoken("PageUp")).toBe("Page Up");
    expect(keySpoken("Numpad7")).toBe("Numpad 7");
    expect(keySpoken("NumpadDecimal")).toBe("Numpad .");
    expect(keySpoken("NumpadEqual")).toBe("Numpad =");
    expect(keyText("NumpadEqual", "macos")).toBe("Num =");
    expect(keySpoken("Delete", "macos")).toBe("Forward Delete");
    expect(keySpoken("Delete", "windows")).toBe("Delete");
    expect(keySpoken("F5")).toBe("F5");
  });
});
