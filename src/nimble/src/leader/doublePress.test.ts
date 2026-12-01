import { describe, expect, it } from "vitest";
import { DOUBLE_PRESS_MS, doublePress } from "./doublePress";

describe("doublePress", () => {
  it("notices a second press soon after the first in the same spot", () => {
    const pressed = doublePress();
    expect(pressed(0, 10, 10)).toBe(false);
    expect(pressed(200, 12, 11)).toBe(true);
    // A third press starts over rather than counting as another double.
    expect(pressed(300, 12, 11)).toBe(false);
  });

  it("ignores presses too far apart in time or space", () => {
    const pressed = doublePress();
    expect(pressed(0, 10, 10)).toBe(false);
    expect(pressed(DOUBLE_PRESS_MS + 1, 10, 10)).toBe(false);
    expect(pressed(DOUBLE_PRESS_MS + 100, 40, 10)).toBe(false);
  });
});
