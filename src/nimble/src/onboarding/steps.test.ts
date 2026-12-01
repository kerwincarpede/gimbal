import { describe, expect, it } from "vitest";
import { setupSteps } from "./steps";

const ids = (platform: Parameters<typeof setupSteps>[0], wayland: boolean) => setupSteps(platform, wayland).map((step) => step.label);

describe("setupSteps", () => {
  it("asks for permissions on macOS", () => {
    expect(ids("macos", false)).toEqual(["Welcome", "Permissions", "Main leader", "First workspace", "Done"]);
  });

  it("approves shortcuts on Wayland", () => {
    expect(ids("linux", true)).toEqual(["Welcome", "Shortcuts", "Main leader", "First workspace", "Done"]);
  });

  it("has nothing to allow on Windows and X11", () => {
    expect(ids("windows", false)).toEqual(["Welcome", "Main leader", "First workspace", "Done"]);
    expect(ids("linux", false)).toEqual(["Welcome", "Main leader", "First workspace", "Done"]);
  });
});
