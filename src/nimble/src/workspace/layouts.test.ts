import { describe, expect, it } from "vitest";
import { unavailableTargets } from "../runtime/types";
import type { OpenWindow, OpenWindows, Profile, SavedLayout, WorkspaceDisplay } from "./api";
import {
  appItemsForPlatform,
  ambiguousPlacements,
  captureAssignmentProblem,
  mergeCapturedWindows,
  buildDisplayPreview,
  canvasDisplays,
  captureItems,
  clampRect,
  connectedSetup,
  displayLabel,
  layoutProblem,
  layoutTopologyLabel,
  LAYOUT_PRESETS,
  placeFromWindows,
  presetOf,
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
    ).toContain("Bench application");

    expect(
      layoutProblem({
        ...base,
        layouts: [
          {
            platform: "linux",
            displays: ["DP-1"],
            placements: [{ id: "p1", itemId: "editor", title: "", displayId: "DP-1", rect: { x: 0, y: 0, width: 50, height: 100 }, desk: "  " }],
          },
        ],
      }),
    ).toContain("Workspace name");
    expect(
      layoutProblem({
        ...base,
        layouts: [
          {
            platform: "linux",
            displays: ["DP-1"],
            placements: [{ id: "p1", itemId: "editor", title: "", displayId: "DP-1", rect: { x: 0, y: 0, width: 50, height: 100 }, desk: "dev" }],
          },
        ],
      }),
    ).toBeNull();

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
    ).toBeNull();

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

const rect = { x: 0, y: 0, width: 50, height: 100 };

describe("presets and rectangle fields", () => {
  it("finds the preset a rectangle matches exactly", () => {
    expect(presetOf({ x: 50, y: 0, width: 50, height: 100 })?.name).toBe("Right half");
    expect(presetOf({ x: 50, y: 50, width: 50, height: 50 })?.name).toBe("Bottom-right quarter");
    expect(presetOf({ x: 50, y: 0, width: 50, height: 99 })).toBeUndefined();
    for (const preset of LAYOUT_PRESETS) expect(presetOf(preset.rect)).toBe(preset);
  });

  it("keeps an edited field inside the work area", () => {
    expect(updateRectField({ x: 0, y: 0, width: 100, height: 100 }, "x", 150)).toEqual({ x: 99, y: 0, width: 1, height: 100 });
    expect(updateRectField({ x: 0, y: 0, width: 100, height: 100 }, "y", -5)).toEqual({ x: 0, y: 0, width: 100, height: 100 });
    expect(updateRectField({ x: 10, y: 10, width: 50, height: 50 }, "height", Number.NaN)).toEqual({ x: 10, y: 10, width: 50, height: 1 });
    expect(updateRectField({ x: 10, y: 10, width: 50, height: 50 }, "x", 12.6)).toEqual({ x: 13, y: 10, width: 50, height: 50 });
  });
});

describe("more layout validation", () => {
  const placement = (overrides: Partial<SavedLayout["placements"][number]> = {}) => ({
    id: "p1",
    itemId: "editor",
    title: "",
    displayId: "DP-1",
    rect,
    ...overrides,
  });
  const withLayouts = (layouts: SavedLayout[]): Profile => ({ ...profileWithApp(), layouts });

  it("accepts a valid Wayland command", () => {
    expect(
      layoutProblem({ ...profileWithApp(), waylandCommand: { mode: "shell", script: "swaymsg", cwd: null, env: [], timeoutMs: 1000, maxOutputBytes: 1024 } }),
    ).toBeNull();
  });

  it("refuses blank and repeated displays in one setup", () => {
    expect(layoutProblem(withLayouts([{ platform: "linux", displays: [""], placements: [] }]))).toContain("distinct set");
    expect(layoutProblem(withLayouts([{ platform: "linux", displays: ["DP-1", "DP-1"], placements: [] }]))).toContain("distinct set");
  });

  it("allows the same displays on different platforms", () => {
    expect(
      layoutProblem(
        withLayouts([
          { platform: "linux", displays: ["DP-1"], placements: [] },
          { platform: "windows", displays: ["DP-1"], placements: [] },
        ]),
      ),
    ).toBeNull();
  });

  it("refuses repeated placement IDs and placements for missing items", () => {
    expect(
      layoutProblem(withLayouts([{ platform: "linux", displays: ["DP-1"], placements: [placement(), placement({ title: "Docs" })] }])),
    ).toContain("unique ID");
    expect(layoutProblem(withLayouts([{ platform: "linux", displays: ["DP-1"], placements: [placement({ itemId: "gone" })] }]))).toContain(
      "Bench application",
    );
  });

  it("allows overlapping titles to remain editable while diagnosing them", () => {
    expect(
      layoutProblem(
        withLayouts([
          { platform: "linux", displays: ["DP-1"], placements: [placement({ title: "Docs" }), placement({ id: "p2", title: "Notes" })] },
        ]),
      ),
    ).toBeNull();
    expect(
      layoutProblem(
        withLayouts([
          { platform: "linux", displays: ["DP-1"], placements: [placement({ title: "Docs" }), placement({ id: "p2", title: " Docs " })] },
        ]),
      ),
    ).toBeNull();
    const profile = withLayouts([{ platform: "linux", displays: ["DP-1"], placements: [placement({ title: "Docs" }), placement({ id: "p2", title: " Docs " })] }]);
    expect([...ambiguousPlacements(profile, profile.layouts![0])]).toEqual(["p1", "p2"]);
  });

  it("refuses offsets outside 0–100% and sizes that are not finite", () => {
    for (const bad of [
      { x: 101, y: 0, width: 50, height: 50 },
      { x: 0, y: -1, width: 50, height: 50 },
      { x: 0, y: 0, width: 50, height: 0 },
      { x: 0, y: 0, width: Number.POSITIVE_INFINITY, height: 50 },
    ]) {
      expect(layoutProblem(withLayouts([{ platform: "linux", displays: ["DP-1"], placements: [placement({ rect: bad })] }]))).toContain(
        "1–100%",
      );
    }
  });

  it("knows when there is nothing to rearrange", () => {
    const empty = { ...profileWithApp(), layouts: undefined };
    expect(profileHasLayoutForPlatform(empty, "linux", true)).toBe(false);
    expect(profileHasLayoutForPlatform(withLayouts([{ platform: "linux", displays: ["DP-1"], placements: [] }]), "linux", false)).toBe(false);
  });

  it("previews displays side by side when one has no size", () => {
    const flat: WorkspaceDisplay = { id: "flat", name: "Flat", workArea: { x: 0, y: 0, width: 0, height: 0 }, primary: false };
    const preview = buildDisplayPreview({ platform: "linux", displays: ["flat", "eDP-1"], placements: [] }, [flat, ...liveDisplays], true);
    expect(preview.map(({ left, width, primary, connected }) => ({ left, width, primary, connected }))).toEqual([
      { left: 0, width: 50, primary: false, connected: true },
      { left: 50, width: 50, primary: true, connected: true },
    ]);
    expect(preview[0].workAreaText).toBe("0×0");
    expect(buildDisplayPreview({ platform: "linux", displays: [], placements: [] }, liveDisplays, true)).toEqual([]);
  });
});

describe("canvasDisplays", () => {
  it("draws nothing for a setup without displays", () => {
    expect(canvasDisplays({ displays: [] }, liveDisplays)).toEqual([]);
  });

  it("draws connected displays to scale and in position, centred on the canvas", () => {
    const [laptop, desk] = canvasDisplays({ displays: ["eDP-1", "DP-1"] }, liveDisplays);
    expect(laptop).toMatchObject({ id: "eDP-1", name: "Laptop", connected: true });
    expect(laptop.left).toBeCloseTo(5);
    expect(laptop.top).toBeCloseTo(12.971, 2);
    expect(laptop.width).toBeCloseTo(32.4);
    expect(laptop.height).toBeCloseTo(46.286, 2);
    expect(desk.left).toBeCloseTo(37.4);
    expect(desk.top).toBeCloseTo(laptop.top);
    expect(desk.width).toBeCloseTo(57.6);
    expect(desk.height).toBeCloseTo(74.057, 2);
  });

  it("draws displays side by side when any is not connected", () => {
    const [laptop, missing] = canvasDisplays({ displays: ["eDP-1", "HDMI-1"], displayNames: { "HDMI-1": "Office" } }, liveDisplays);
    expect(laptop).toMatchObject({ connected: true, name: "Laptop" });
    expect(missing).toMatchObject({ connected: false, name: "Office" });
    expect(missing.left).toBeGreaterThan(laptop.left + laptop.width);
    expect(missing.top).toBe(laptop.top);
    expect(missing.width).toBeCloseTo(laptop.width);
  });

  it("draws a display with no size side by side but still connected", () => {
    const flat: WorkspaceDisplay = { id: "flat", name: "Flat", workArea: { x: 0, y: 0, width: 0, height: 100 }, primary: true };
    const [only] = canvasDisplays({ displays: ["flat"] }, [flat]);
    expect(only.connected).toBe(true);
    expect(only.width).toBeGreaterThan(0);
  });
});

describe("connectedSetup", () => {
  it("makes an empty setup for the displays connected now", () => {
    expect(connectedSetup("linux", liveDisplays)).toEqual({
      platform: "linux",
      displays: ["eDP-1", "DP-1"],
      displayNames: { "eDP-1": "Laptop", "DP-1": "Desk Monitor" },
      placements: [],
    });
  });
});

const editorId = { kind: "desktopId" as const, id: "org.example.Editor" };
const openWindow = (id: string, overrides: Partial<OpenWindow> = {}): OpenWindow => ({
  id,
  app: editorId,
  appName: "Editor",
  title: `Window ${id}`,
  displayId: "DP-1",
  rect: { x: 10, y: 10, width: 40, height: 80 },
  ...overrides,
});

describe("placeFromWindows", () => {
  it("adds a setup for these displays and a placement for each app item with a window", () => {
    const profile = { ...profileWithApp(), layouts: undefined };
    const { layouts, placed } = placeFromWindows(profile, "linux", liveDisplays, [openWindow("w1", { rect: { x: -5, y: 0, width: 120, height: 50 } })]);
    expect(placed).toBe(1);
    expect(layouts).toHaveLength(1);
    expect(layouts[0]).toMatchObject({ platform: "linux", displays: ["eDP-1", "DP-1"], displayNames: { "eDP-1": "Laptop", "DP-1": "Desk Monitor" } });
    expect(layouts[0].placements).toEqual([
      { id: expect.any(String), itemId: "editor", title: "", displayId: "DP-1", rect: { x: 0, y: 0, width: 100, height: 50 } },
    ]);
  });

  it("moves existing placements in the matching setup, by title when they have one", () => {
    const existing: SavedLayout = {
      platform: "linux",
      displays: ["DP-1", "eDP-1"],
      displayNames: { old: "Old screen" },
      placements: [
        { id: "p1", itemId: "editor", title: "Notes", displayId: "eDP-1", rect },
        { id: "p2", itemId: "editor", title: "Missing", displayId: "eDP-1", rect },
        { id: "p3", itemId: "browser", title: "", displayId: "eDP-1", rect },
        { id: "p4", itemId: "gone", title: "", displayId: "eDP-1", rect },
      ],
    };
    const other: SavedLayout = { platform: "windows", displays: ["DP-1", "eDP-1"], placements: [] };
    const profile = { ...profileWithApp(), layouts: [other, existing] };
    const windows = [openWindow("w1", { title: "Docs" }), openWindow("w2", { title: "Notes", displayId: "eDP-1" })];
    const { layouts, placed } = placeFromWindows(profile, "linux", liveDisplays, windows);
    expect(placed).toBe(1);
    expect(layouts[0]).toBe(other);
    const result = layouts[1];
    expect(result.displayNames).toEqual({ old: "Old screen", "eDP-1": "Laptop", "DP-1": "Desk Monitor" });
    expect(result.placements[0]).toMatchObject({ id: "p1", displayId: "eDP-1", rect: { x: 10, y: 10, width: 40, height: 80 } });
    expect(result.placements.slice(1)).toEqual(existing.placements.slice(1));
  });

  it("uses each window once", () => {
    const existing: SavedLayout = {
      platform: "linux",
      displays: ["eDP-1", "DP-1"],
      placements: [
        { id: "p1", itemId: "editor", title: "", displayId: "eDP-1", rect },
        { id: "p2", itemId: "editor", title: "", displayId: "eDP-1", rect },
      ],
    };
    const { layouts, placed } = placeFromWindows({ ...profileWithApp(), layouts: [existing] }, "linux", liveDisplays, [openWindow("w1")]);
    expect(placed).toBe(1);
    expect(layouts[0].placements[0].displayId).toBe("DP-1");
    expect(layouts[0].placements[1]).toEqual(existing.placements[1]);
  });

  it("adds nothing new when asked only to move", () => {
    const { layouts, placed } = placeFromWindows(profileWithApp(), "linux", liveDisplays, [openWindow("w1")], false);
    expect(placed).toBe(0);
    expect(layouts[0].placements).toEqual([]);
  });

  it("skips app items whose app has no window open", () => {
    const { placed } = placeFromWindows(profileWithApp(), "linux", liveDisplays, [openWindow("w1", { app: { kind: "desktopId", id: "other" } })]);
    expect(placed).toBe(0);
  });

  it("never records frames for excluded windows in capture or placement updates", () => {
    const excludedWindow = openWindow("w-ex", { excluded: true, assignment: { state: "skipped", reason: "Excluded · not positioned" } });
    const { layouts, placed } = placeFromWindows(profileWithApp(), "linux", liveDisplays, [excludedWindow]);
    expect(placed).toBe(0);
    expect(layouts[0].placements).toEqual([]);

    const captured = captureItems(
      { available: true, reason: null, displays: liveDisplays, windows: [excludedWindow] },
      new Set(["w-ex"]),
      "linux",
      true,
    );
    expect(captured.items).toEqual([]);
    expect(captured.layouts[0].placements).toEqual([]);
    expect(captureAssignmentProblem(excludedWindow, [excludedWindow])).toBe("Excluded · not positioned");
  });
});

describe("captureItems", () => {
  const otherId = { kind: "desktopId" as const, id: "org.example.Chat" };
  const open: OpenWindows = {
    available: true,
    reason: null,
    displays: liveDisplays,
    windows: [
      openWindow("w1", { title: "Docs" }),
      openWindow("w2", { title: "Notes", displayId: "eDP-1", app: { kind: "desktopId", id: "org.example.Editor.desktop" } }),
      openWindow("w3", { app: otherId, appName: "Chat", title: "General", rect: { x: 90, y: 0, width: 30, height: 100 } }),
      openWindow("w4", { app: otherId, appName: "Chat", title: "Not chosen" }),
    ],
  };

  it("makes one item per app and a placement per chosen window", () => {
    const { items, layouts } = captureItems(open, new Set(["w1", "w2", "w3"]), "linux");
    expect(items.map(({ label }) => label)).toEqual(["Editor", "Chat"]);
    expect(items[0].targets).toEqual({
      windows: { type: "unavailable" },
      macos: { type: "unavailable" },
      linux: { type: "app", app: editorId },
    });
    expect(layouts).toHaveLength(1);
    expect(layouts[0]).toMatchObject({ platform: "linux", displays: ["eDP-1", "DP-1"] });
    expect(layouts[0].placements.map(({ itemId, title, displayId, rect: r }) => ({ itemId, title, displayId, rect: r }))).toEqual([
      { itemId: items[0].id, title: "Docs", displayId: "DP-1", rect: { x: 10, y: 10, width: 40, height: 80 } },
      { itemId: items[0].id, title: "Notes", displayId: "eDP-1", rect: { x: 10, y: 10, width: 40, height: 80 } },
      { itemId: items[1].id, title: "General", displayId: "DP-1", rect: { x: 70, y: 0, width: 30, height: 100 } },
    ]);
    expect(layoutProblem({ id: "new", name: "New", items, layouts })).toBeNull();
  });

  it("makes items but no setup when no displays are known", () => {
    const { items, layouts } = captureItems({ ...open, displays: [] }, new Set(["w3"]), "windows");
    expect(items).toHaveLength(1);
    expect(items[0].targets.windows).toEqual({ type: "app", app: otherId });
    expect(layouts).toEqual([]);
  });

  it("makes nothing when no window is chosen", () => {
    expect(captureItems(open, new Set(), "linux")).toEqual({ items: [], layouts: [{ ...connectedSetup("linux", liveDisplays) }] });
  });

  it("captures chosen tree order across apps only when opted in", () => {
    const managed: OpenWindows = { ...open, windows: open.windows.slice(0, 3).map((window, i) => ({ ...window, assignment: { state: "managed", desk: "Code", order: 2 - i } })) };
    const chosen = new Set(["w1", "w2", "w3"]);
    expect(captureItems(managed, chosen, "linux").layouts[0].placements.map((p) => p.desk)).toEqual([undefined, undefined, undefined]);
    const captured = captureItems(managed, chosen, "linux", true);
    expect(captured.layouts[0].placements.map((p) => [p.title, p.desk])).toEqual([["General", "Code"], ["Notes", "Code"], ["Docs", "Code"]]);
    expect(captured.items).toHaveLength(2);
  });

  it("reports unmanaged, unavailable, blank and duplicate same-app rows without assigning them", () => {
    const duplicate = { ...open.windows[0], id: "duplicate" };
    expect(captureAssignmentProblem(open.windows[0], [...open.windows, duplicate])).toContain("distinct");
    expect(captureAssignmentProblem({ ...duplicate, title: " " }, [...open.windows, { ...duplicate, title: " " }])).toContain("distinct");
    expect(captureAssignmentProblem(open.windows[0], open.windows)).toContain("unavailable");
    const skipped: OpenWindow = { ...open.windows[0], assignment: { state: "skipped", reason: "Manager disabled" } };
    expect(captureAssignmentProblem(skipped, [skipped])).toBe("Manager disabled");
    const result = captureItems({ ...open, windows: [skipped, duplicate] }, new Set([skipped.id, duplicate.id]), "linux", true);
    expect(result.layouts[0].placements.every((p) => !p.desk)).toBe(true);
    expect(layoutProblem({ id: "new", name: "New", ...result })).toBeNull();
  });

  it("merges only chosen placements and orders selected slots without touching unticked rows", () => {
    const selected = new Set(["w1", "w2"]);
    const baseCapture = captureItems(open, new Set(["w1", "w2", "w3"]), "linux");
    const profile: Profile = { id: "work", name: "Work", ...baseCapture, landingDesk: "Mail" };
    const [first, second, untouched] = profile.layouts![0].placements;
    profile.layouts![0].placements = [first, untouched, second];
    first.desk = "Old";
    const managed: OpenWindows = { ...open, windows: open.windows.map((window, i) => ({ ...window, assignment: { state: "managed", desk: "Code", order: 3 - i } })) };
    const next = mergeCapturedWindows(profile, managed, selected, "linux", true);
    expect(next.landingDesk).toBe("Mail");
    expect(next.items).toEqual(profile.items);
    expect(next.layouts![0].placements.map((p) => p.title)).toEqual(["Notes", "General", "Docs"]);
    expect(next.layouts![0].placements[1]).toBe(untouched);
    expect(next.layouts![0].placements[2].desk).toBe("Code");
    const skipped = mergeCapturedWindows(profile, open, new Set(["w1"]), "linux", true);
    expect(skipped.layouts![0].placements[0].desk).toBe("Old");
    expect(skipped.layouts![0].placements[1]).toBe(untouched);
  });

  it("keeps skipped rows in their saved order when enumeration is reversed", () => {
    const base = captureItems(open, new Set(["w1", "w2", "w3"]), "linux");
    const profile: Profile = { id: "work", name: "Work", ...base };
    const reversed = { ...open, windows: [...open.windows].reverse() };
    const next = mergeCapturedWindows(profile, reversed, new Set(["w1", "w2", "w3"]), "linux", true);
    expect(next.layouts![0].placements.map((p) => p.id)).toEqual(profile.layouts![0].placements.map((p) => p.id));
  });

  it("uses exact selectors for one chosen window while preserving its unticked same-app peer", () => {
    const base = captureItems(open, new Set(["w2"]), "linux");
    const profile: Profile = { id: "work", name: "Work", ...base };
    const untouched = profile.layouts![0].placements[0];
    const next = mergeCapturedWindows(profile, open, new Set(["w1"]), "linux", false);
    expect(next.layouts![0].placements[0]).toBe(untouched);
    expect(next.layouts![0].placements.map((p) => p.title)).toEqual(["Notes", "Docs"]);
    expect(ambiguousPlacements(next, next.layouts![0]).size).toBe(0);
    // Even if the peer has since closed, its saved exact selector is retained.
    const closedPeer = { ...open, windows: [open.windows[0]] };
    const afterClose = mergeCapturedWindows(profile, closedPeer, new Set(["w1"]), "linux", false);
    expect(afterClose.layouts![0].placements.map((p) => p.title)).toEqual(["Notes", "Docs"]);
  });

  it("adds chosen apps and setups, reuses a unique wildcard and handles absent displays", () => {
    const profile = profileWithApp();
    const next = mergeCapturedWindows(profile, open, new Set(["w3"]), "linux", false);
    expect(next.items).toHaveLength(3);
    expect(next.layouts![0].placements).toHaveLength(1);
    const single = { ...open, windows: [open.windows[0]] };
    const first = mergeCapturedWindows(profile, single, new Set(["w1"]), "linux", false);
    const placement = first.layouts![0].placements[0];
    const second = mergeCapturedWindows(first, single, new Set(["w1"]), "linux", false);
    expect(second.layouts![0].placements[0].id).toBe(placement.id);
    expect(second.layouts![0].placements).toHaveLength(1);
    expect(mergeCapturedWindows(profile, { ...open, displays: [] }, new Set(["w3"]), "linux", false).layouts).toEqual([]);
  });
});
