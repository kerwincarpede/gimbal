import { describe, expect, it } from "vitest";
import { moveFocus } from "./keyboard";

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
});
