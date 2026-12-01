import { describe, expect, it } from "vitest";
import { seconds } from "./format";

describe("seconds", () => {
  it("shows tenths for whole tenths and hundredths otherwise", () => {
    expect(seconds(300)).toBe("0.3 s");
    expect(seconds(2000)).toBe("2.0 s");
    expect(seconds(250)).toBe("0.25 s");
    expect(seconds(0)).toBe("0.0 s");
  });
});
