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

  it("skips the leader and workspace steps when they already existed", () => {
    const labels = (leader: boolean, workspace: boolean) => setupSteps("macos", false, { leader, workspace }).map((step) => step.label);
    expect(labels(true, false)).toEqual(["Welcome", "Permissions", "First workspace", "Done"]);
    expect(labels(true, true)).toEqual(["Welcome", "Permissions", "Done"]);
  });
});
