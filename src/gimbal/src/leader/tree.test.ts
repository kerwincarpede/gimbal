import { describe, expect, it } from "vitest";
import { unavailableTargets } from "../runtime/types";
import { duplicateItem, freeKey, isBelow, newActionId, replaceAt } from "./tree";
import type { MenuItem } from "./types";

const action = (key: string, id = key): MenuItem => ({ type: "action", key, action: { id, label: key, targets: unavailableTargets() } });

describe("menu tree helpers", () => {
  it("makes a new action ID each time", () => {
    const first = newActionId();
    expect(first).toMatch(/^action-/);
    expect(newActionId()).not.toBe(first);
  });

  it("finds the first free letter, then digits, else nothing", () => {
    expect(freeKey([])).toBe("a");
    expect(freeKey([action("a"), action("b")])).toBe("c");
    const letters = [..."abcdefghijklmnopqrstuvwxyz"].map((key) => action(key));
    expect(freeKey(letters)).toBe("0");
    const all = [..."abcdefghijklmnopqrstuvwxyz0123456789"].map((key) => action(key));
    expect(freeKey(all)).toBe("");
  });

  it("replaces the items of a submenu, leaving other branches alone", () => {
    const tree: MenuItem[] = [
      { type: "submenu", key: "o", label: "Open", items: [{ type: "submenu", key: "i", label: "Inner", items: [] }] },
      action("o2"),
    ];
    expect(replaceAt(tree, [], [action("z")])).toEqual([action("z")]);
    const next = replaceAt(tree, ["o", "i"], [action("z")]);
    expect(next[0]).toEqual({ type: "submenu", key: "o", label: "Open", items: [{ type: "submenu", key: "i", label: "Inner", items: [action("z")] }] });
    expect(next[1]).toBe(tree[1]);
    // A path through an action changes nothing.
    expect(replaceAt([action("a")], ["a"], [action("z")])).toEqual([action("a")]);
  });

  it("tells whether a path sits at or below a submenu", () => {
    expect(isBelow(["a", "b"], ["a"])).toBe(true);
    expect(isBelow(["a"], ["a"])).toBe(true);
    expect(isBelow(["a"], [])).toBe(true);
    expect(isBelow(["b"], ["a"])).toBe(false);
    expect(isBelow(["a"], ["a", "b"])).toBe(false);
  });

  it("duplicates a branch with fresh action IDs", () => {
    const workspace: MenuItem = { type: "workspace", key: "w", label: "Work", profileId: "p", mode: "activate" };
    const branch: MenuItem = { type: "submenu", key: "s", label: "Sub", items: [action("a", "old"), workspace] };
    const copy = duplicateItem(branch);
    if (copy.type !== "submenu") throw new Error("expected a submenu");
    const [first, second] = copy.items;
    if (first.type !== "action") throw new Error("expected an action");
    expect(first.action.id).not.toBe("old");
    expect(first.action.label).toBe("a");
    expect(second).toEqual(workspace);
    expect(second).not.toBe(workspace);
  });
});
