import { describe, expect, it } from "vitest";
import { unavailableTargets } from "../runtime/types";
import type { Profile, SavedLayout, WorkspaceDisplay } from "./api";
import {
  appItemsForPlatform,
  buildDisplayPreview,
  clampRect,
  displayLabel,
  layoutProblem,
  layoutTopologyLabel,
  profileHasLayoutForPlatform,
  pruneLayoutsForRemovedItem,
  sameAppIdentity,
  sameTopology,
  updateRectField,
} from "./layouts";

const liveDisplays: WorkspaceDisplay[] = [
  { id: "eDP-1", name: "Laptop", workArea: { x: 0, y: 0, width: 1440, height: 900 }, primary: true },
  { id: "DP-1", name: "Desk Monitor", workArea: { x: 1440, y: 0, width: 2560, height: 1440 }, primary: false },
];

function profileWithApp(): Profile {
  return {
    id: "work",
    name: "Work",
    items: [
      {
        id: "editor",
        label: "Editor",
        targets: {
          ...unavailableTargets(),
          linux: { type: "app", app: { kind: "desktopId", id: "org.example.Editor.desktop" } },
          windows: { type: "app", app: { kind: "exe", path: "C:\\Apps\\Editor.exe" } },
          macos: { type: "app", app: { kind: "bundleId", id: "com.example.Editor" } },
        },
      },
      {
        id: "browser",
        label: "Browser",
        targets: {
          ...unavailableTargets(),
          linux: { type: "url", url: "https://example.com" },
        },
      },
    ],
    layouts: [],
    waylandCommand: null,
  };
}

describe("layout helpers", () => {
  it("clamps relative rectangles inside 0–100%", () => {
    expect(clampRect({ x: -10, y: 85, width: 50, height: 40 })).toEqual({ x: 0, y: 60, width: 50, height: 40 });
    expect(clampRect({ x: 90, y: 0, width: 0, height: 150 })).toEqual({ x: 90, y: 0, width: 1, height: 100 });
    expect(clampRect({ x: Number.NaN, y: 10, width: 30, height: 30 })).toEqual({ x: 0, y: 10, width: 30, height: 30 });
    expect(updateRectField({ x: 0, y: 0, width: 100, height: 100 }, "x", 20)).toEqual({ x: 20, y: 0, width: 80, height: 100 });
    expect(updateRectField({ x: 50, y: 0, width: 50, height: 100 }, "y", 10)).toEqual({ x: 50, y: 10, width: 50, height: 90 });
    expect(updateRectField({ x: 50, y: 10, width: 50, height: 90 }, "width", 40)).toEqual({ x: 50, y: 10, width: 40, height: 90 });
  });

  it("compares display topologies independent of order and resolves labels", () => {
    expect(sameTopology(["DP-1", "eDP-1"], ["eDP-1", "DP-1"])).toBe(true);
    expect(sameTopology(["DP-1"], ["DP-1", "eDP-1"])).toBe(false);
    expect(sameTopology(["DP-1", "HDMI-1"], ["DP-1", "eDP-1"])).toBe(false);

    const layout: SavedLayout = {
      platform: "linux",
      displays: ["eDP-1", "HDMI-1", "DP-9"],
      displayNames: { "HDMI-1": "Office Screen" },
      placements: [],
    };
    expect(displayLabel("eDP-1", layout, liveDisplays)).toBe("Laptop");
    expect(displayLabel("HDMI-1", layout, liveDisplays)).toBe("Office Screen");
    expect(displayLabel("DP-9", layout, liveDisplays)).toBe("DP-9");
    expect(layoutTopologyLabel(layout, liveDisplays)).toBe("Laptop + Office Screen + DP-9");
    expect(layoutTopologyLabel({ ...layout, displays: [] }, liveDisplays)).toBe("Empty setup");
  });

  it("matches app identities across desktop, exe, bundle, and aumid formats", () => {
    expect(sameAppIdentity({ kind: "desktopId", id: "org.app" }, { kind: "desktopId", id: "org.app.desktop" })).toBe(true);
    expect(sameAppIdentity({ kind: "exe", path: "C:/App/Run.exe" }, { kind: "exe", path: "c:\\app\\run.exe" })).toBe(true);
    expect(sameAppIdentity({ kind: "bundleId", id: "com.a" }, { kind: "bundleId", id: "com.a" })).toBe(true);
    expect(sameAppIdentity({ kind: "aumid", id: "Pkg!App" }, { kind: "aumid", id: "Pkg!Other" })).toBe(false);
    expect(sameAppIdentity({ kind: "bundleId", id: "a" }, { kind: "desktopId", id: "a" })).toBe(false);
  });

  it("validates topologies, placement selectors, rectangles, and Wayland commands", () => {
    const base = profileWithApp();
    expect(appItemsForPlatform(base, "linux")).toHaveLength(1);
    expect(layoutProblem(base)).toBeNull();

    expect(
      layoutProblem({
        ...base,
        waylandCommand: { mode: "shell", script: "  ", cwd: null, env: [], timeoutMs: 1000, maxOutputBytes: 1024 },
      }),
    ).toContain("Wayland command");

    expect(
      layoutProblem({
        ...base,
        layouts: [{ platform: "linux", displays: [" DP-1 "], placements: [] }],
      }),
    ).toContain("distinct set");

    expect(
      layoutProblem({
        ...base,
        layouts: [{ platform: "linux", displays: [], placements: [] }],
      }),
    ).toContain("distinct set");

    expect(
      layoutProblem({
        ...base,
        layouts: [
          { platform: "linux", displays: ["DP-1", "eDP-1"], placements: [] },
          { platform: "linux", displays: ["eDP-1", "DP-1"], placements: [] },
        ],
      }),
    ).toContain("distinct set");

    expect(
      layoutProblem({
        ...base,
        layouts: [
          {
            platform: "linux",
            displays: ["DP-1"],
            placements: [{ id: " ", itemId: "editor", title: "", displayId: "DP-1", rect: { x: 0, y: 0, width: 50, height: 100 } }],
          },
        ],
      }),
    ).toContain("unique ID");

    expect(
      layoutProblem({
        ...base,
        layouts: [
          {
            platform: "linux",
            displays: ["DP-1"],
            placements: [{ id: "p1", itemId: "browser", title: "", displayId: "DP-1", rect: { x: 0, y: 0, width: 50, height: 100 } }],
          },
        ],
      }),
    ).toContain("profile application");

    expect(
      layoutProblem({
        ...base,
        layouts: [
          {
            platform: "linux",
            displays: ["DP-1"],
            placements: [
              { id: "p1", itemId: "editor", title: "", displayId: "DP-1", rect: { x: 0, y: 0, width: 50, height: 100 } },
              { id: "p2", itemId: "editor", title: "Docs", displayId: "DP-1", rect: { x: 50, y: 0, width: 50, height: 100 } },
            ],
          },
        ],
      }),
    ).toContain("distinct window titles");

    expect(
      layoutProblem({
        ...base,
        layouts: [
          {
            platform: "linux",
            displays: ["DP-1"],
            placements: [{ id: "p1", itemId: "editor", title: "", displayId: "HDMI-1", rect: { x: 0, y: 0, width: 50, height: 100 } }],
          },
        ],
      }),
    ).toContain("from this setup");

    expect(
      layoutProblem({
        ...base,
        layouts: [
          {
            platform: "linux",
            displays: ["DP-1"],
            placements: [{ id: "p1", itemId: "editor", title: "", displayId: "DP-1", rect: { x: 0, y: 0, width: 0, height: 100 } }],
          },
        ],
      }),
    ).toContain("1–100%");
  });

  it("prunes removed items, checks restorability, and builds proportional display previews", () => {
    const layout: SavedLayout = {
      platform: "linux",
      displays: ["eDP-1", "DP-1"],
      placements: [
        { id: "p1", itemId: "editor", title: "", displayId: "eDP-1", rect: { x: 0, y: 0, width: 50, height: 100 } },
        { id: "p2", itemId: "other", title: "", displayId: "DP-1", rect: { x: 50, y: 0, width: 50, height: 100 } },
      ],
    };
    expect(pruneLayoutsForRemovedItem([layout], "editor")[0].placements).toHaveLength(1);

    const profile: Profile = { ...profileWithApp(), layouts: [layout] };
    expect(profileHasLayoutForPlatform(profile, "linux", false)).toBe(true);
    expect(profileHasLayoutForPlatform(profile, "macos", false)).toBe(false);
    expect(
      profileHasLayoutForPlatform(
        {
          ...profileWithApp(),
          waylandCommand: { mode: "shell", script: "swaymsg ...", cwd: null, env: [], timeoutMs: 1000, maxOutputBytes: 1024 },
        },
        "linux",
        true,
      ),
    ).toBe(true);

    const livePreview = buildDisplayPreview(layout, liveDisplays, true);
    expect(livePreview).toHaveLength(2);
    expect(livePreview[0]).toMatchObject({ id: "eDP-1", connected: true, primary: true, workAreaText: "1440×900" });
    expect(livePreview[1].left).toBeGreaterThan(0);

    const disconnectedPreview = buildDisplayPreview(
      { platform: "linux", displays: ["eDP-1", "MISSING"], displayNames: { MISSING: "Office" }, placements: [] },
      liveDisplays,
      true,
    );
    expect(disconnectedPreview[1]).toMatchObject({ name: "Office", connected: false, workAreaText: null });

    const otherPlatformPreview = buildDisplayPreview(
      { platform: "macos", displays: ["UUID-1"], placements: [] },
      liveDisplays,
      false,
    );
    expect(otherPlatformPreview[0]).toMatchObject({ id: "UUID-1", connected: true, primary: true });
  });
});
