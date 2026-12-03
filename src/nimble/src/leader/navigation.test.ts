import { describe, expect, it } from "vitest";
import { unavailableTargets } from "../runtime/types";
import { breadcrumbs, isModifierKey, itemLabel, itemsAt, menuProblem, restorable, step } from "./navigation";
import type { MenuItem } from "./types";

const action = (key: string, label = key): MenuItem => ({
  type: "action",
  key,
  action: { id: key, label, targets: unavailableTargets() },
});
const menu: MenuItem[] = [{ type: "submenu", key: "o", label: "Open", items: [action("b", "Browser")] }, action("t")];

describe("leader navigation", () => {
  it("enters submenus and shows breadcrumbs", () => {
    expect(step(menu, [], "o")).toEqual({ kind: "enter", path: ["o"] });
    expect(breadcrumbs(menu, ["o"])).toEqual(["Open"]);
    expect(itemsAt(menu, ["o"])).toHaveLength(1);
    expect(itemsAt(menu, ["t"])).toBeNull();
  });

  it("runs actions by their key path", () => {
    expect(step(menu, ["o"], "b")).toEqual({ kind: "run", keys: ["o", "b"], label: "Browser" });
  });

  it("keeps the section on unknown keys and handles help, up and cancel", () => {
    expect(step(menu, ["o"], "z")).toEqual({ kind: "unknown", key: "z" });
    expect(step(menu, ["o"], "?")).toEqual({ kind: "help" });
    expect(step(menu, ["o"], "Backspace")).toEqual({ kind: "up", path: [] });
    expect(step(menu, [], "Backspace")).toEqual({ kind: "cancel" });
    expect(step(menu, ["o"], "Escape")).toEqual({ kind: "cancel" });
  });

  it("refuses duplicate, reserved and empty keys", () => {
    expect(menuProblem([action("a"), action("a")])).toMatch(/Two items/);
    expect(menuProblem([action("?")])).toMatch(/kept/);
    expect(menuProblem([action("")])).toMatch(/single key/);
    expect(menuProblem([{ type: "submenu", key: "s", label: "", items: [] }])).toMatch(/label/);
    expect(menuProblem([action("x", " ")])).toMatch(/label/);
    expect(menuProblem(menu)).toBeNull();
    const badUrl: MenuItem = {
      type: "action",
      key: "u",
      action: { id: "u", label: "Docs", targets: { ...unavailableTargets(), macos: { type: "url", url: "" } } },
    };
    expect(menuProblem([badUrl])).toMatch(/Docs on macOS: Enter a full address/);
    const incompleteRaycast: MenuItem = {
      type: "action",
      key: "r",
      action: { id: "r", label: "Raycast", targets: { ...unavailableTargets(), macos: { type: "url", url: "raycast://" } } },
    };
    expect(menuProblem([incompleteRaycast])).toMatch(/full Raycast deeplink/);
    const listedRaycast: MenuItem = {
      type: "action",
      key: "l",
      action: { id: "l", label: "Links", targets: { ...unavailableTargets(), macos: { type: "urls", urls: ["https://a.test", "raycast://"] } } },
    };
    expect(menuProblem([listedRaycast])).toMatch(/full Raycast deeplink/);
    const validRaycast: MenuItem = {
      type: "action",
      key: "r",
      action: {
        id: "r",
        label: "Raycast",
        targets: { ...unavailableTargets(), macos: { type: "url", url: "raycast://extensions/a/b?arguments=%7B%7D" } },
      },
    };
    expect(menuProblem([validRaycast])).toBeNull();
  });

  it("treats modifier keys as modifiers, not choices", () => {
    for (const key of ["Shift", "Control", "Alt", "Meta", "AltGraph", "CapsLock"]) expect(isModifierKey(key)).toBe(true);
    for (const key of ["?", "a", "Escape", "Backspace"]) expect(isModifierKey(key)).toBe(false);
  });

  it("runs bench items by key path and checks their bench before saving", () => {
    const work: MenuItem = { type: "workspace", key: "w", label: "Work", profileId: "work", mode: "activate" };
    const prev: MenuItem = { type: "bench", key: "p", label: "Previous Bench", run: "back" };
    const reapply: MenuItem = { type: "bench", key: "r", label: "Reapply Bench", run: "reapply" };
    const items: MenuItem[] = [{ type: "submenu", key: "p", label: "Benches", items: [work, prev, reapply] }];
    expect(step(items, ["p"], "w")).toEqual({ kind: "run", keys: ["p", "w"], label: "Work" });
    expect(step(items, ["p"], "p")).toEqual({ kind: "run", keys: ["p", "p"], label: "Previous Bench" });
    expect(itemLabel(work)).toBe("Work");
    expect(itemLabel(prev)).toBe("Previous Bench");
    expect(itemLabel(items[0])).toBe("Benches …");
    expect(menuProblem(items)).toBeNull();
    const profile = { id: "work", name: "Work", items: [] };
    expect(menuProblem(items, [profile])).toBeNull();
    expect(menuProblem(items, [{ ...profile, id: "home" }])).toMatch(/Work: its Bench was removed/);
    // Restoring needs a layout somewhere, as the backend's restore check does.
    const restoring: MenuItem[] = [{ ...work, mode: "restore" }];
    expect(menuProblem(restoring, [profile])).toMatch(/Work has no window layout to rearrange/);
    const switching: MenuItem[] = [{ ...work, mode: "switch" }];
    expect(menuProblem(switching, [profile])).toBeNull();
    const placement = { id: "p", itemId: "i", title: "", displayId: "d", rect: { x: 0, y: 0, width: 50, height: 50 } };
    expect(menuProblem(restoring, [{ ...profile, layouts: [{ platform: "macos", displays: ["d"], placements: [placement] }] }])).toBeNull();
    expect(menuProblem(restoring, [{ ...profile, layouts: [{ platform: "macos", displays: ["d"], placements: [] }] }])).not.toBeNull();
    expect(menuProblem(restoring, [{ ...profile, waylandCommand: { mode: "shell", script: "swaymsg", cwd: null, env: [], timeoutMs: 1000, maxOutputBytes: 1024 } }])).toBeNull();
    expect(menuProblem([{ ...work, profileId: "" }])).toMatch(/choose a Bench\./);
    expect(menuProblem([{ ...work, label: " " }])).toMatch(/label/);
    expect(menuProblem([{ ...prev, label: " " }])).toMatch(/label/);
  });

  it("stops breadcrumbs and items where the path no longer leads", () => {
    expect(breadcrumbs(menu, ["o", "b", "x"])).toEqual(["Open"]);
    expect(breadcrumbs(menu, ["z"])).toEqual([]);
    expect(itemsAt(menu, [])).toBe(menu);
    expect(itemsAt(menu, ["z"])).toBeNull();
    // A stale path shows nothing to choose rather than throwing.
    expect(step(menu, ["z"], "b")).toEqual({ kind: "unknown", key: "b" });
  });

  it("finds problems inside submenus and in commands", () => {
    const nested: MenuItem[] = [{ type: "submenu", key: "s", label: "Sub", items: [action("a"), action("a")] }];
    expect(menuProblem(nested)).toMatch(/Two items/);
    expect(menuProblem([action("ab")])).toMatch(/"ab" is not a single key/);
    expect(menuProblem([action(" ")])).toMatch(/single key/);
    expect(menuProblem([action("Escape")])).toBe("Escape is kept for help, cancel and going up.");
    expect(menuProblem([action("CapsLock")])).toMatch(/not a single key/);
    expect(menuProblem([action("F5"), action("Numpad5"), action("5"), action("Tab"), action("!"), action("/")])).toBeNull();
    expect(menuProblem([action("Numpad5"), action("Numpad5")])).toBe("Two items in one menu use Numpad5.");
    const blankCommand: MenuItem = {
      type: "action",
      key: "c",
      action: {
        id: "c",
        label: "Build",
        targets: { ...unavailableTargets(), linux: { type: "command", command: { mode: "shell", script: "", cwd: null, env: [], timeoutMs: 1000, maxOutputBytes: 1024 } } },
      },
    };
    expect(menuProblem([blankCommand])).toBe("Build on Linux: Enter a command to run.");
  });

  it("knows which workspaces can be rearranged", () => {
    const placement = { id: "p", itemId: "i", title: "", displayId: "d", rect: { x: 0, y: 0, width: 50, height: 50 } };
    expect(restorable({ id: "w", name: "W", items: [] })).toBe(false);
    expect(restorable({ id: "w", name: "W", items: [], waylandCommand: null })).toBe(false);
    expect(restorable({ id: "w", name: "W", items: [], layouts: [{ platform: "linux", displays: [], placements: [placement] }] })).toBe(true);
  });
});
