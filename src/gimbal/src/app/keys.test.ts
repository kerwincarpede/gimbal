import { describe, expect, it } from "vitest";
import { keyLabel, keyName, settingsShortcut } from "./keys";

describe("keyName", () => {
  it("names the right Command key as each platform engraves it", () => {
    expect(keyName("MetaRight", "macos")).toBe("Right ⌘");
    expect(keyName("MetaRight", "windows")).toBe("Right Win");
    expect(keyName("MetaRight", "linux")).toBe("Right Super");
  });

  it("names letters, digits and punctuation by their character", () => {
    expect(keyName("KeyQ", "linux")).toBe("Q");
    expect(keyName("Digit7", "linux")).toBe("7");
    const punctuation: [string, string][] = [
      ["Comma", ","],
      ["Period", "."],
      ["Slash", "/"],
      ["Semicolon", ";"],
      ["Quote", "'"],
      ["Minus", "-"],
      ["Equal", "="],
      ["BracketLeft", "["],
      ["BracketRight", "]"],
    ];
    for (const [code, name] of punctuation) expect(keyName(code, "windows")).toBe(name);
  });

  it("keeps any other key code as it is", () => {
    expect(keyName("Space", "macos")).toBe("Space");
    expect(keyName("F12", "macos")).toBe("F12");
  });
});

describe("keyLabel", () => {
  it("says there is no key when none was recorded", () => {
    expect(keyLabel("", "macos")).toBe("No key");
  });

  it("writes modifiers as symbols with no separator on macOS", () => {
    expect(keyLabel("Control+Alt+Shift+Meta+KeyK", "macos")).toBe("⌃⌥⇧⌘K");
    expect(keyLabel("Cmd+Option+Space", "macos")).toBe("⌘⌥Space");
  });

  it("writes modifiers as words joined with + on Windows and Linux", () => {
    expect(keyLabel("Ctrl+Alt+Space", "windows")).toBe("Ctrl+Alt+Space");
    expect(keyLabel("Super+Shift+Digit1", "linux")).toBe("Super+Shift+1");
    expect(keyLabel("Command+Comma", "windows")).toBe("Win+,");
  });

  it("keeps an unknown modifier and names a lone key", () => {
    expect(keyLabel("Hyper+KeyA", "linux")).toBe("Hyper+A");
    expect(keyLabel("MetaRight", "macos")).toBe("Right ⌘");
    expect(keyLabel("+", "linux")).toBe("");
  });
});

describe("settingsShortcut", () => {
  it("is Command-comma on macOS and Ctrl-comma elsewhere", () => {
    expect(settingsShortcut("macos")).toBe("⌘ ,");
    expect(settingsShortcut("windows")).toBe("Ctrl ,");
    expect(settingsShortcut("linux")).toBe("Ctrl ,");
  });
});
