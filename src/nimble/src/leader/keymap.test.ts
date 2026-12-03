import { describe, expect, it } from "vitest";
import { unavailableTargets, type PlatformTargets } from "../runtime/types";
import {
  KINDS,
  KIND_ICONS,
  RESERVED_ITEM_KEYS,
  convertItem,
  duplicateKeys,
  freeKeyFor,
  insertAt,
  itemAt,
  keyCap,
  kindOf,
  labelOf,
  moveTo,
  newItem,
  removeAt,
  updateAt,
  pasteKey,
  pasted,
  rekey,
} from "./keymap";
import type { MenuItem } from "./types";

const action = (key: string, label = key, targets: PlatformTargets = unavailableTargets()): MenuItem => ({
  type: "action",
  key,
  action: { id: `id-${key}`, label, targets },
});
const submenu = (key: string, label: string, items: MenuItem[]): MenuItem => ({ type: "submenu", key, label, items });
const workspace = (key: string, mode: "activate" | "restore" = "activate"): MenuItem => ({
  type: "workspace",
  key,
  label: "Work",
  profileId: "work",
  mode,
});

const tree: MenuItem[] = [
  action("a", "Alpha"),
  submenu("o", "Open", [action("b", "Browser"), submenu("d", "Deep", [action("x", "Xray")])]),
  action("t", "Terminal"),
];

const keys = (items: MenuItem[]) => items.map((item) => item.key);

describe("keyboard map constants", () => {
  it("keeps the navigation keys", () => {
    expect(RESERVED_ITEM_KEYS).toEqual(["?", "Escape", "Backspace"]);
    expect(KINDS.map((kind) => kind.kind)).toEqual(Object.keys(KIND_ICONS));
  });
});

describe("kindOf", () => {
  it("names menus and workspaces", () => {
    expect(kindOf(submenu("s", "S", []), "macos")).toBe("menu");
    expect(kindOf(workspace("w"), "macos")).toBe("launch");
    expect(kindOf(workspace("w", "restore"), "macos")).toBe("rearrange");
  });

  it("names actions by what they do here", () => {
    const targets = (macos: PlatformTargets["macos"]): PlatformTargets => ({ ...unavailableTargets(), macos });
    expect(kindOf(action("f", "F", targets({ type: "folder", path: "/" })), "macos")).toBe("folder");
    expect(kindOf(action("u", "U", targets({ type: "url", url: "https://a.b" })), "macos")).toBe("url");
    expect(kindOf(action("u", "U", targets({ type: "urls", urls: ["https://a.b", "https://c.d"] })), "macos")).toBe("url");
    expect(kindOf(action("c", "C", targets({ type: "command", command: { mode: "shell", script: "ls", cwd: null, env: [], timeoutMs: 1, maxOutputBytes: 1 } })), "macos")).toBe("cmd");
    expect(kindOf(action("p", "P", targets({ type: "app", app: { kind: "bundleId", id: "x" } })), "macos")).toBe("app");
  });

  it("falls back to the first platform set up, else an app", () => {
    const elsewhere: PlatformTargets = { ...unavailableTargets(), linux: { type: "url", url: "https://a.b" } };
    expect(kindOf(action("u", "U", elsewhere), "macos")).toBe("url");
    expect(kindOf(action("n"), "macos")).toBe("app");
  });
});

describe("labelOf", () => {
  it("reads the action's label or the item's", () => {
    expect(labelOf(action("a", "Alpha"))).toBe("Alpha");
    expect(labelOf(workspace("w"))).toBe("Work");
    expect(labelOf(submenu("s", "Sub", []))).toBe("Sub");
  });
});

describe("newItem", () => {
  it("makes menus, with a default label", () => {
    expect(newItem("menu", "m", "macos")).toEqual({ type: "submenu", autoLabel: true, key: "m", label: "New menu", items: [] });
    expect(newItem("menu", "m", "macos", "Tools")).toEqual({ type: "submenu", autoLabel: false, key: "m", label: "Tools", items: [] });
  });

  it("makes bench items that launch, switch, rearrange, go back or reapply", () => {
    expect(newItem("launch", "l", "macos")).toEqual({ type: "workspace", autoLabel: true, key: "l", label: "Launch Bench", profileId: "", mode: "activate" });
    expect(newItem("switch", "s", "macos")).toEqual({ type: "workspace", autoLabel: true, key: "s", label: "Switch Bench", profileId: "", mode: "switch" });
    expect(newItem("rearrange", "r", "macos", "Tidy")).toEqual({ type: "workspace", autoLabel: false, key: "r", label: "Tidy", profileId: "", mode: "restore" });
    const back = newItem("back", "p", "macos");
    const reapply = newItem("reapply", "y", "macos");
    expect(back).toEqual({ type: "bench", autoLabel: true, key: "p", label: "Previous Bench", run: "back" });
    expect(reapply).toEqual({ type: "bench", autoLabel: true, key: "y", label: "Reapply Bench", run: "reapply" });
    expect("profileId" in back).toBe(false);
    expect(kindOf(back, "macos")).toBe("back");
    expect(kindOf(reapply, "macos")).toBe("reapply");
    expect(kindOf({ type: "workspace", key: "w", label: "Work", profileId: "work", mode: "switch" }, "macos")).toBe("switch");
  });

  it("makes actions set up only for this computer", () => {
    const app = newItem("app", "a", "windows");
    if (app.type !== "action") throw new Error("expected an action");
    expect(app.action.label).toBe("Open app");
    expect(app.action.id).toMatch(/^action-/);
    expect(app.action.targets.windows).toEqual({ type: "app", app: { kind: "exe", path: "" } });
    expect(app.action.targets.macos).toEqual({ type: "unavailable" });
    const command = newItem("cmd", "c", "linux", "Build");
    if (command.type !== "action") throw new Error("expected an action");
    expect(command.action.label).toBe("Build");
    expect(command.action.targets.linux.type).toBe("command");
    expect(newItem("folder", "f", "macos")).toMatchObject({ action: { label: "Open folder", targets: { macos: { type: "folder", path: "" } } } });
    expect(newItem("url", "u", "macos")).toMatchObject({ action: { label: "Open website", targets: { macos: { type: "url", url: "" } } } });
  });
});

describe("convertItem", () => {
  it("keeps an item already of that kind", () => {
    const item = action("a", "Alpha");
    expect(convertItem(item, "app", "macos")).toBe(item);
  });

  it("switches a workspace item between launch and rearrange", () => {
    expect(convertItem(workspace("w"), "rearrange", "macos", "Work")).toEqual({ ...workspace("w", "restore"), autoLabel: false });
    expect(convertItem(workspace("w", "restore"), "launch", "macos", "Work")).toEqual({ ...workspace("w"), autoLabel: false });

    const autoLaunch: MenuItem = { type: "workspace", key: "w", autoLabel: true, label: "Launch Work", profileId: "work", mode: "activate" };
    const autoRearrange: MenuItem = { type: "workspace", key: "w", autoLabel: true, label: "Rearrange Work", profileId: "work", mode: "restore" };
    expect(convertItem(autoLaunch, "rearrange", "macos", "Work")).toEqual(autoRearrange);
    expect(convertItem(autoRearrange, "launch", "macos", "Work")).toEqual(autoLaunch);

    expect(convertItem(newItem("launch", "l", "macos"), "rearrange", "macos")).toEqual({
      type: "workspace",
      key: "l",
      autoLabel: true,
      label: "Rearrange windows",
      profileId: "",
      mode: "restore",
    });
    expect(convertItem(newItem("rearrange", "r", "macos"), "launch", "macos")).toEqual({
      type: "workspace",
      key: "r",
      autoLabel: true,
      label: "Launch Bench",
      profileId: "",
      mode: "activate",
    });
    expect(convertItem(newItem("launch", "s", "macos"), "switch", "macos", "Work")).toEqual({
      type: "workspace",
      key: "s",
      autoLabel: true,
      label: "Switch Work",
      profileId: "",
      mode: "switch",
    });
    // Both legacy default labels still count as following their target.
    for (const label of ["Launch workspace", "Launch bench"]) {
      expect(
        convertItem({ type: "workspace", key: "l", label, profileId: "work", mode: "activate" }, "switch", "macos", "Work"),
      ).toEqual({
        type: "workspace",
        key: "l",
        autoLabel: true,
        label: "Switch Work",
        profileId: "work",
        mode: "switch",
      });
    }
  });

  it("turns an action into a workspace item or a menu, keeping key and label", () => {
    expect(convertItem(action("a", "Alpha"), "launch", "macos")).toEqual({ type: "workspace", autoLabel: false, key: "a", label: "Alpha", profileId: "", mode: "activate" });
    expect(convertItem(action("a", "Alpha"), "menu", "macos")).toEqual({ ...submenu("a", "Alpha", []), autoLabel: false });
  });

  it("changes only this computer's target of an action", () => {
    const targets: PlatformTargets = { ...unavailableTargets(), linux: { type: "url", url: "https://a.b" }, macos: { type: "app", app: { kind: "bundleId", id: "x" } } };
    const next = convertItem(action("a", "Alpha", targets), "folder", "macos");
    if (next.type !== "action") throw new Error("expected an action");
    expect(next.action.id).toBe("id-a");
    expect(next.action.label).toBe("Alpha");
    expect(next.action.targets.macos).toEqual({ type: "folder", path: "" });
    expect(next.action.targets.linux).toEqual({ type: "url", url: "https://a.b" });
  });

  it("turns a menu or workspace item into a fresh action", () => {
    const next = convertItem(submenu("s", "Sub", [action("a")]), "url", "linux");
    expect(next).toMatchObject({ type: "action", key: "s", action: { label: "Sub", targets: { linux: { type: "url", url: "" } } } });
    expect(convertItem(workspace("w"), "app", "macos")).toMatchObject({ type: "action", key: "w", action: { label: "Work" } });
  });
});

describe("itemAt", () => {
  it("finds items by key path", () => {
    expect(itemAt(tree, ["a"])).toBe(tree[0]);
    expect(labelOf(itemAt(tree, ["o", "d", "x"]) as MenuItem)).toBe("Xray");
    expect(itemAt(tree, [])).toBeUndefined();
    expect(itemAt(tree, ["z"])).toBeUndefined();
    expect(itemAt(tree, ["a", "b"])).toBeUndefined();
  });
});

describe("updateAt", () => {
  it("replaces the item at a path and copies only that branch", () => {
    const next = updateAt(tree, ["o", "b"], action("b", "Chrome"));
    expect(labelOf(itemAt(next, ["o", "b"]) as MenuItem)).toBe("Chrome");
    expect(next[0]).toBe(tree[0]);
    expect(labelOf(itemAt(tree, ["o", "b"]) as MenuItem)).toBe("Browser");
    expect(updateAt(tree, ["a"], action("a", "New"))[0]).toEqual(action("a", "New"));
  });

  it("changes nothing for a path that does not lead anywhere", () => {
    expect(updateAt(tree, ["z"], action("z"))).toBe(tree);
    expect(updateAt(tree, ["a", "b"], action("b"))).toEqual(tree);
  });
});

describe("removeAt", () => {
  it("removes top-level and nested items", () => {
    const [top, removed] = removeAt(tree, ["a"]);
    expect(keys(top)).toEqual(["o", "t"]);
    expect(removed).toBe(tree[0]);
    const [nested, deep] = removeAt(tree, ["o", "d", "x"]);
    expect(labelOf(deep as MenuItem)).toBe("Xray");
    expect(itemAt(nested, ["o", "d"])).toEqual(submenu("d", "Deep", []));
  });

  it("removes nothing for a path that does not lead anywhere", () => {
    expect(removeAt(tree, ["z"])).toEqual([tree, undefined]);
    expect(removeAt(tree, ["a", "b"])).toEqual([tree, undefined]);
  });
});

describe("insertAt", () => {
  it("inserts at the end or an index of the top menu", () => {
    expect(keys(insertAt(tree, [], action("n")))).toEqual(["a", "o", "t", "n"]);
    expect(keys(insertAt(tree, [], action("n"), 1))).toEqual(["a", "n", "o", "t"]);
  });

  it("inserts into a submenu", () => {
    const next = insertAt(tree, ["o", "d"], action("n"), 0);
    expect(keys((itemAt(next, ["o", "d"]) as Extract<MenuItem, { type: "submenu" }>).items)).toEqual(["n", "x"]);
    expect(next[0]).toBe(tree[0]);
    // A key that is not a menu takes nothing.
    expect(insertAt(tree, ["a"], action("n"))).toEqual(tree);
  });
});

describe("freeKeyFor", () => {
  it("prefers the letters of the label, then any free letter or digit", () => {
    expect(freeKeyFor(tree, "Alpha Two")).toBe("l");
    expect(freeKeyFor(tree)).toBe("b");
    expect(freeKeyFor([], "#1")).toBe("1");
    const full = [..."abcdefghijklmnopqrstuvwxyz0123456789"].map((key) => action(key));
    expect(freeKeyFor(full, "Alpha")).toBe("");
  });
});

describe("moveTo", () => {
  it("refuses to move a menu into itself or below itself", () => {
    expect(moveTo(tree, ["o"], ["o"], 0)).toBeNull();
    expect(moveTo(tree, ["o"], ["o", "d"], 0)).toBeNull();
  });

  it("refuses a destination that is not a menu, or an item that is not there", () => {
    expect(moveTo(tree, ["t"], ["a"], 0)).toBeNull();
    expect(moveTo(tree, ["t"], ["z"], 0)).toBeNull();
    expect(moveTo(tree, ["z"], [], 0)).toBeNull();
  });

  it("reorders within one menu, counting the gap the item leaves", () => {
    const down = moveTo(tree, ["a"], [], 3);
    expect(down && keys(down.items)).toEqual(["o", "t", "a"]);
    expect(down?.path).toEqual(["a"]);
    const up = moveTo(tree, ["t"], [], 0);
    expect(up && keys(up.items)).toEqual(["t", "a", "o"]);
    const clamped = moveTo(tree, ["a"], [], 99);
    expect(clamped && keys(clamped.items)).toEqual(["o", "t", "a"]);
  });

  it("moves into another menu, giving a clashing key a free one", () => {
    const into = moveTo(tree, ["t"], ["o"], 1);
    expect(into?.path).toEqual(["o", "t"]);
    expect(into && keys(into.items)).toEqual(["a", "o"]);
    expect(into && keys((itemAt(into.items, ["o"]) as Extract<MenuItem, { type: "submenu" }>).items)).toEqual(["b", "t", "d"]);
    const out = moveTo(tree, ["o", "b"], [], 0);
    expect(out?.path).toEqual(["b"]);
    const clash = moveTo(tree, ["o", "d", "x"], ["o"], 0);
    expect(clash?.path).toEqual(["o", "x"]);
    const renamed = moveTo([action("b", "Bee"), submenu("s", "Sub", [action("b", "Bee")])], ["s", "b"], [], 0);
    expect(renamed?.path).toEqual(["e"]);
  });

  it("refuses when the destination has no free key left", () => {
    const full = [..."abcdefghijklmnopqrstuvwxyz0123456789"].map((key) => action(key));
    const items: MenuItem[] = [submenu("s", "Sub", full), action("a")];
    expect(moveTo([...items, submenu("m", "M", [action("a")])], ["m", "a"], ["s"], 0)).toBeNull();
  });
});

describe("duplicateKeys", () => {
  it("lists keys used more than once", () => {
    expect(duplicateKeys(tree)).toEqual(new Set());
    expect(duplicateKeys([action("a"), action("b"), action("a"), action("a")])).toEqual(new Set(["a"]));
  });
});

describe("keyCap", () => {
  it("engraves keys as the map shows them", () => {
    expect(keyCap("a")).toBe("A");
    expect(keyCap("1")).toBe("1");
    expect(keyCap("C")).toBe("⇧C");
    expect(keyCap(";")).toBe(";");
    expect(keyCap("Escape", "windows")).toBe("Esc");
  });
});

describe("rekey", () => {
  const a: MenuItem = { type: "workspace", key: "a", label: "A", profileId: "p", mode: "activate" };
  const b: MenuItem = { type: "workspace", key: "b", label: "B", profileId: "p", mode: "activate" };
  const menu: MenuItem = { type: "submenu", key: "m", label: "M", items: [a, b] };

  it("moves an item to a free key", () => {
    const moved = rekey([a, b], [], "a", "z");
    expect(moved?.swapped).toBeNull();
    expect(moved?.items.map((item) => item.key)).toEqual(["z", "b"]);
  });

  it("swaps two items, inside a submenu too", () => {
    const moved = rekey([menu], ["m"], "a", "b");
    expect(moved?.swapped).toBe(b);
    const inner = moved?.items[0];
    expect(inner?.type === "submenu" && inner.items.map((item) => `${item.key}${labelOf(item)}`)).toEqual(["bA", "aB"]);
  });

  it("refuses what it cannot move", () => {
    expect(rekey([a], [], "a", "a")).toBeNull();
    expect(rekey([a], [], "q", "z")).toBeNull();
    expect(rekey([a], [], "a", "")).toBeNull();
    expect(rekey([a], ["a"], "a", "z")).toBeNull();
  });
});

describe("pasting", () => {
  const app: MenuItem = { type: "action", key: "c", action: { id: "claude", label: "Claude", targets: unavailableTargets() } };
  const taken: MenuItem = { type: "workspace", key: "c", label: "Code", profileId: "p", mode: "activate" };

  it("lands on the wanted key, else its own, else one from its label", () => {
    expect(pasteKey([], app, "x")).toBe("x");
    expect(pasteKey([taken], app, "c")).toBe("l");
    expect(pasteKey([], app)).toBe("c");
    expect(pasteKey([taken], app, null)).toBe("l");
  });

  it("copies with fresh action IDs", () => {
    const copy = pasted(app, "x");
    expect(copy.key).toBe("x");
    expect(copy.type === "action" && copy.action.id).not.toBe("claude");
    expect(labelOf(copy)).toBe("Claude");
  });
});
