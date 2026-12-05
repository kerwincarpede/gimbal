import { describe, expect, it } from "vitest";
import { moveFocus, stepsOut } from "./keyboard";

describe("bar keyboard focus", () => {
  it("steps with arrows and Tab and wraps at the ends", () => {
    expect(moveFocus(0, 4, "ArrowRight")).toBe(1);
    expect(moveFocus(3, 4, "ArrowDown")).toBe(0);
    expect(moveFocus(0, 4, "ArrowLeft")).toBe(3);
    expect(moveFocus(2, 4, "ArrowUp")).toBe(1);
    expect(moveFocus(1, 4, "Tab")).toBe(2);
    expect(moveFocus(0, 4, "Tab", true)).toBe(3);
  });

  it("starts at an end when nothing has focus and jumps with Home and End", () => {
    expect(moveFocus(-1, 4, "ArrowRight")).toBe(0);
    expect(moveFocus(-1, 4, "ArrowLeft")).toBe(3);
    expect(moveFocus(2, 4, "Home")).toBe(0);
    expect(moveFocus(1, 4, "End")).toBe(3);
  });

  it("ignores other keys and an empty bar", () => {
    expect(moveFocus(0, 4, "a")).toBeNull();
    expect(moveFocus(0, 0, "ArrowRight")).toBeNull();
  });

  it("steps out forwards from the last stop and backwards from the first", () => {
    expect(stepsOut(3, 4, "Tab")).toBe("first");
    expect(stepsOut(3, 4, "ArrowRight")).toBe("first");
    expect(stepsOut(0, 4, "Tab", true)).toBe("last");
    expect(stepsOut(0, 4, "ArrowUp")).toBe("last");
    expect(stepsOut(0, 0, "Tab")).toBe("first");
    expect(stepsOut(-1, 0, "Tab", true)).toBe("last");
  });

  it("stays inside for middle stops, nothing focused, Home, End and other keys", () => {
    expect(stepsOut(1, 4, "Tab")).toBeNull();
    expect(stepsOut(3, 4, "Tab", true)).toBeNull();
    expect(stepsOut(-1, 4, "Tab")).toBeNull();
    expect(stepsOut(3, 4, "End")).toBeNull();
    expect(stepsOut(0, 4, "Home")).toBeNull();
    expect(stepsOut(0, 0, "a")).toBeNull();
  });
});
