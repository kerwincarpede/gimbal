import { describe, expect, it } from "vitest";
import { setupSteps } from "./steps";

const ids = (platform: Parameters<typeof setupSteps>[0], wayland: boolean) => setupSteps(platform, wayland).map((step) => step.label);

describe("setupSteps", () => {
  it("asks for permissions on macOS", () => {
    expect(ids("macos", false)).toEqual(["Welcome", "Permissions", "Main leader", "First bench", "Done"]);
  });

  it("approves shortcuts on Wayland", () => {
    expect(ids("linux", true)).toEqual(["Welcome", "Shortcuts", "Main leader", "First bench", "Done"]);
  });

  it("has nothing to allow on Windows and X11", () => {
    expect(ids("windows", false)).toEqual(["Welcome", "Main leader", "First bench", "Done"]);
    expect(ids("linux", false)).toEqual(["Welcome", "Main leader", "First bench", "Done"]);
  });

  it("skips the leader and bench steps when they already existed", () => {
    const labels = (leader: boolean, workspace: boolean) => setupSteps("macos", false, { leader, workspace }).map((step) => step.label);
    expect(labels(true, false)).toEqual(["Welcome", "Permissions", "First bench", "Done"]);
    expect(labels(true, true)).toEqual(["Welcome", "Permissions", "Done"]);
  });
});
