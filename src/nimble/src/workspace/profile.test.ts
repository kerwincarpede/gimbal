import { describe, expect, it } from "vitest";
import { newShellCommand, unavailableTargets, type Action, type Target } from "../runtime/types";
import type { Profile } from "./api";
import {
  addKinds,
  appIdText,
  appsOf,
  canRearrange,
  colourOf,
  duplicateName,
  duplicateProfile,
  glyphOf,
  itemType,
  metaLine,
  moveItem,
  plural,
  profileProblem,
  removeProfileItem,
  targetSummary,
  toggleProfileRerun,
  uniqueName,
} from "./profile";

const figma: Action = {
  id: "figma",
  label: "Figma",
  targets: {
    ...unavailableTargets(),
    macos: { type: "app", app: { kind: "bundleId", id: "com.figma.Desktop" } },
    windows: { type: "app", app: { kind: "exe", path: "C:\\Figma\\Figma.exe" } },
  },
};

const docs: Action = {
  id: "docs",
  label: "Docs",
  targets: { ...unavailableTargets(), linux: { type: "url", url: "https://example.com" } },
};

const profile = (overrides: Partial<Profile> = {}): Profile => ({ id: "work", name: "Work", items: [figma, docs], ...overrides });

describe("plates", () => {
  it("pluralises counts including irregular nouns", () => {
    expect(plural(1, "thing")).toBe("1 thing");
    expect(plural(0, "thing")).toBe("0 things");
    expect(plural(4, "thing")).toBe("4 things");
    expect(plural(1, "bench", "benches")).toBe("1 bench");
    expect(plural(2, "bench", "benches")).toBe("2 benches");
  });

  it("keeps a chosen colour and derives a stable one otherwise", () => {
    expect(colourOf({ id: "x", color: 3 })).toBe(3);
    const derived = colourOf({ id: "work" });
    expect(derived).toBeGreaterThanOrEqual(1);
    expect(derived).toBeLessThanOrEqual(6);
    expect(colourOf({ id: "work", color: 9 })).toBe(derived);
    expect(colourOf({ id: "work", color: 0 })).toBe(derived);
    expect(colourOf({ id: "work", color: null })).toBe(derived);
    expect(colourOf({ id: "" })).toBe(1);
  });

  it("keeps a known glyph and falls back to a ring", () => {
    expect(glyphOf({ glyph: "diamond" })).toBe("diamond");
    expect(glyphOf({})).toBe("ring");
    expect(glyphOf({ glyph: null })).toBe("ring");
  });
});

describe("items", () => {
  it("knows what an item opens on each platform", () => {
    expect(itemType(figma, "macos")).toBe("app");
    expect(itemType(figma, "linux")).toBeNull();
  });

  it("gives an app ID's text", () => {
    expect(appIdText({ kind: "exe", path: "C:\\a.exe" })).toBe("C:\\a.exe");
    expect(appIdText({ kind: "desktopId", id: "org.gnome.Nautilus" })).toBe("org.gnome.Nautilus");
  });

  it("summarises each kind of target", () => {
    const targets: [Target, string][] = [
      [{ type: "unavailable" }, ""],
      [{ type: "app", app: { kind: "bundleId", id: "com.a" } }, "com.a"],
      [{ type: "folder", path: "/home/me" }, "/home/me"],
      [{ type: "url", url: "https://a.test" }, "https://a.test"],
      [{ type: "urls", urls: ["https://a.test", "https://b.test"] }, "https://a.test  ·  https://b.test"],
      [{ type: "command", command: newShellCommand("make dev\nmake test") }, "make dev"],
      [
        { type: "command", command: { mode: "argv", program: "code", args: [".", "-n"], cwd: "/src", env: [], timeoutMs: 1, maxOutputBytes: 0 } },
        "code . -n  ·  in /src",
      ],
    ];
    for (const [target, summary] of targets) expect(targetSummary(target)).toBe(summary);
  });

  it("lists the app IDs items open on a platform", () => {
    expect(appsOf([figma, docs], "macos")).toEqual([{ kind: "bundleId", id: "com.figma.Desktop" }]);
    expect(appsOf([figma, docs], "linux")).toEqual([]);
  });

  it("moves an item and ignores moves that do nothing or go out of range", () => {
    const list = ["a", "b", "c"];
    expect(moveItem(list, 0, 2)).toEqual(["b", "c", "a"]);
    expect(moveItem(list, 2, 0)).toEqual(["c", "a", "b"]);
    expect(moveItem(list, 1, 1)).toBe(list);
    expect(moveItem(list, -1, 1)).toBe(list);
    expect(moveItem(list, 0, -1)).toBe(list);
    expect(moveItem(list, 3, 0)).toBe(list);
    expect(moveItem(list, 0, 3)).toBe(list);
  });

  it("offers the four kinds of thing to add", () => {
    const kinds = addKinds("Finder");
    expect(kinds.map(({ kind }) => kind)).toEqual(["app", "folder", "url", "command"]);
    expect(kinds[1].text).toBe("Opens in Finder");
  });
});

describe("metaLine and canRearrange", () => {
  const layout = { platform: "macos" as const, displays: ["d1"], placements: [{ id: "p", itemId: "figma", title: "", displayId: "d1", rect: { x: 0, y: 0, width: 50, height: 100 } }] };

  it("counts things and display setups", () => {
    expect(metaLine(profile(), "macos", false)).toBe("2 things · no layout");
    expect(metaLine(profile({ layouts: [layout] }), "macos", false)).toBe("2 things · 1 display setup");
    expect(metaLine(profile({ layouts: [layout, { ...layout, displays: ["d2"] }] }), "macos", false)).toBe("2 things · 2 display setups");
  });

  it("mentions a Wayland command instead of setups on Wayland", () => {
    expect(metaLine(profile(), "linux", true)).toBe("2 things");
    expect(metaLine(profile({ waylandCommand: newShellCommand("swaymsg") }), "linux", true)).toBe("2 things · Wayland command");
  });

  it("can rearrange only with a layout for this computer", () => {
    expect(canRearrange(profile({ layouts: [layout] }), "macos", false)).toBe(true);
    expect(canRearrange(profile({ layouts: [layout] }), "windows", false)).toBe(false);
  });
});

describe("profileProblem", () => {
  it("accepts a complete bench", () => {
    expect(profileProblem(profile())).toBeNull();
  });

  it("asks for a bench name and item names", () => {
    expect(profileProblem(profile({ name: "  " }))).toBe("Give the bench a name.");
    expect(profileProblem(profile({ items: [{ ...figma, label: " " }] }))).toBe("Give each thing a name.");
  });

  it("names the item and platform with a target problem", () => {
    const broken: Action = { ...docs, targets: { ...docs.targets, windows: { type: "folder", path: "" } } };
    expect(profileProblem(profile({ items: [broken] }))).toBe("Docs on Windows: Choose a folder.");
  });

  it("validates landingDesk and rerunOnSwitch", () => {
    expect(profileProblem(profile({ landingDesk: "  " }))).toMatch(/workspace/i);
    expect(profileProblem(profile({ landingDesk: "dev" }))).toBeNull();
    expect(profileProblem(profile({ rerunOnSwitch: ["missing"] }))).toBeTruthy();
    expect(profileProblem(profile({ rerunOnSwitch: ["docs", "docs"] }))).toBeTruthy();
    expect(profileProblem(profile({ rerunOnSwitch: ["figma"] }))).toBeTruthy();
    expect(profileProblem(profile({ rerunOnSwitch: ["docs"] }))).toBeNull();
  });

  it("reports layout problems", () => {
    expect(profileProblem(profile({ layouts: [{ platform: "macos", displays: [], placements: [] }] }))).toContain("distinct set");
  });
});

describe("names", () => {
  const profiles = [profile(), profile({ id: "home", name: " Home " })];

  it("spots a name in use, ignoring case, spaces and the workspace itself", () => {
    expect(duplicateName(profiles, "home")).toBe(true);
    expect(duplicateName(profiles, "Home", "home")).toBe(false);
    expect(duplicateName(profiles, "Studio")).toBe(false);
    expect(duplicateName(profiles, "  ")).toBe(false);
  });

  it("numbers a name until it is free", () => {
    expect(uniqueName(profiles, "Studio")).toBe("Studio");
    expect(uniqueName(profiles, "Work")).toBe("Work 2");
    expect(uniqueName([...profiles, profile({ id: "w2", name: "Work 2" })], "Work")).toBe("Work 3");
  });
});

describe("duplicateProfile", () => {
  it("copies with fresh IDs, remaps placements and rerunOnSwitch, and copies a bench without layouts", () => {
    const original = profile({
      landingDesk: "code",
      rerunOnSwitch: ["docs", "gone"],
      layouts: [
        {
          platform: "macos",
          displays: ["d1"],
          placements: [
            { id: "p1", itemId: "figma", title: "", displayId: "d1", rect: { x: 0, y: 0, width: 50, height: 100 }, desk: "design" },
            { id: "p2", itemId: "gone", title: "", displayId: "d1", rect: { x: 50, y: 0, width: 50, height: 100 } },
          ],
        },
      ],
    });
    const copy = duplicateProfile(original, [original]);
    expect(copy.name).toBe("Work 2");
    expect(copy.id).not.toBe(original.id);
    expect(copy.landingDesk).toBe("code");
    expect(copy.items.map(({ label }) => label)).toEqual(["Figma", "Docs"]);
    expect(copy.items[0].id).not.toBe("figma");
    expect(copy.rerunOnSwitch).toEqual([copy.items[1].id, "gone"]);
    const [moved, kept] = copy.layouts?.[0].placements ?? [];
    expect(moved.itemId).toBe(copy.items[0].id);
    expect(moved.desk).toBe("design");
    expect(moved.id).not.toBe("p1");
    expect(kept.itemId).toBe("gone");

    const toggled = toggleProfileRerun(toggleProfileRerun(original, "docs", false), "docs", true);
    expect(toggled.rerunOnSwitch).toEqual(["gone", "docs"]);
    const removed = removeProfileItem(toggled, "docs");
    expect(removed.items.map(({ id }) => id)).toEqual(["figma"]);
    expect(removed.rerunOnSwitch).toEqual(["gone"]);
    expect(duplicateProfile(profile(), []).layouts).toEqual([]);
  });
});
