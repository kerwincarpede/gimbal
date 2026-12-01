import { describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import { setTextScale, stepTextScale, textScale, textSizeStep } from "./textSize";

const press = (key: string, mods: { metaKey?: boolean; ctrlKey?: boolean; altKey?: boolean } = {}) => ({
  key,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  ...mods,
});

describe("textSizeStep", () => {
  it("reads ⌘ +, - and 0 on macOS", () => {
    expect(textSizeStep(press("=", { metaKey: true }), true)).toBe("bigger");
    expect(textSizeStep(press("+", { metaKey: true }), true)).toBe("bigger");
    expect(textSizeStep(press("-", { metaKey: true }), true)).toBe("smaller");
    expect(textSizeStep(press("_", { metaKey: true }), true)).toBe("smaller");
    expect(textSizeStep(press("0", { metaKey: true }), true)).toBe("reset");
    expect(textSizeStep(press("=", { ctrlKey: true }), true)).toBeNull();
  });

  it("reads Ctrl elsewhere, and ignores Alt and other keys", () => {
    expect(textSizeStep(press("=", { ctrlKey: true }), false)).toBe("bigger");
    expect(textSizeStep(press("=", { metaKey: true }), false)).toBeNull();
    expect(textSizeStep(press("=", { ctrlKey: true, altKey: true }), false)).toBeNull();
    expect(textSizeStep(press("k", { ctrlKey: true }), false)).toBeNull();
    expect(textSizeStep(press("="), false)).toBeNull();
  });
});

describe("the text size commands", () => {
  it("reads, sets and steps the size", async () => {
    const calls = mockCommands({ text_scale: () => 110, set_text_scale: ({ scale }) => scale, step_text_scale: () => 115 });
    await expect(textScale()).resolves.toBe(110);
    await expect(setTextScale(95)).resolves.toBe(95);
    await expect(stepTextScale("bigger")).resolves.toBe(115);
    expect(calls).toEqual([
      { cmd: "text_scale", payload: {} },
      { cmd: "set_text_scale", payload: { scale: 95 } },
      { cmd: "step_text_scale", payload: { step: "bigger" } },
    ]);
  });
});
