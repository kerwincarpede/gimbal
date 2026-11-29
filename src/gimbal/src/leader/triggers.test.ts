import type { KeyboardEvent } from "react";
import { describe, expect, it } from "vitest";
import { unavailableTargets, type ConfigSnapshot } from "../runtime/types";
import { leaderConfigOf } from "./config";
import { duplicateItem, isBelow } from "./tree";
import { destinations, recordedKey, triggerLabel, triggerProblem } from "./triggers";
import { DEFAULT_HOLD_MS, type LeaderTrigger, type MenuItem } from "./types";

const keyEvent = (overrides: Partial<KeyboardEvent>): KeyboardEvent =>
  ({
    code: "",
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...overrides,
  }) as KeyboardEvent;

const snapshot = (leader: Record<string, unknown> = {}): ConfigSnapshot => ({
  folder: "/config",
  revision: "r1",
  document: { version: 1, namespaces: { leader } },
  recoveredFrom: null,
});

const nested: MenuItem[] = [
  {
    type: "submenu",
    key: "w",
    label: "Work",
    items: [
      {
        type: "submenu",
        key: "d",
        label: "Docs",
        items: [{ type: "action", key: "r", action: { id: "a1", label: "Run", targets: unavailableTargets() } }],
      },
    ],
  },
];

describe("leader triggers", () => {
  it("records shortcuts with modifiers and native tap/hold keys without modifiers", () => {
    expect(recordedKey(keyEvent({ code: "KeyK", ctrlKey: true, altKey: true }), "shortcut")).toBe("Control+Alt+KeyK");
    expect(recordedKey(keyEvent({ code: "Space", shiftKey: true, metaKey: true }), "shortcut")).toBe("Shift+Super+Space");
    expect(recordedKey(keyEvent({ code: "ControlLeft", ctrlKey: true }), "shortcut")).toBeNull();
    expect(recordedKey(keyEvent({ code: "Unidentified" }), "shortcut")).toBeNull();

    expect(recordedKey(keyEvent({ code: "Tab" }), "hold")).toBe("Tab");
    expect(recordedKey(keyEvent({ code: "F12" }), "tap")).toBe("F12");
    expect(recordedKey(keyEvent({ code: "MetaRight", metaKey: true }), "tap")).toBe("MetaRight");
    expect(recordedKey(keyEvent({ code: "Tab", shiftKey: true }), "hold")).toBeNull();
    expect(recordedKey(keyEvent({ code: "KeyA" }), "tap")).toBeNull();
  });

  it("formats readable labels and submenu breadcrumbs", () => {
    expect(triggerLabel("MetaRight")).toBe("Right Command");
    expect(triggerLabel("Control+Alt+KeyK")).toBe("Control+Alt+K");
    expect(triggerLabel("Super+Digit5")).toBe("Super+5");
    expect(destinations(nested)).toEqual([
      { path: [], label: "Root" },
      { path: ["w"], label: "Root › Work" },
      { path: ["w", "d"], label: "Root › Work › Docs" },
    ]);
  });

  it("detects incomplete, duplicate, reserved, out-of-range and stale triggers", () => {
    const valid: LeaderTrigger[] = [
      { key: "Control+Alt+KeyK", mode: "shortcut", path: [], holdMs: DEFAULT_HOLD_MS },
      { key: "Tab", mode: "hold", path: ["w", "d"], holdMs: 300 },
    ];
    expect(triggerProblem(valid, nested)).toBeNull();
    expect(triggerProblem([{ key: "", mode: "shortcut", path: [], holdMs: 300 }], nested)).toMatch(/Record a key/);
    expect(triggerProblem([{ key: "Escape", mode: "shortcut", path: [], holdMs: 300 }], nested)).toMatch(/reserved/);
    expect(triggerProblem([{ key: "Control+Backspace", mode: "shortcut", path: [], holdMs: 300 }], nested)).toMatch(/reserved/);
    expect(
      triggerProblem(
        [
          { key: "Control+Alt+KeyK", mode: "shortcut", path: [], holdMs: 300 },
          { key: "Option+Ctrl+K", mode: "shortcut", path: ["w"], holdMs: 300 },
        ],
        nested,
      ),
    ).toMatch(/Two triggers/);
    expect(triggerProblem([{ key: "Control+Alt+Space", mode: "hold", path: [], holdMs: 300 }], nested)).toMatch(/supported key/);
    expect(triggerProblem([{ key: "Tab", mode: "hold", path: [], holdMs: 0 }], nested)).toMatch(/between 1 ms and 5000 ms/);
    expect(triggerProblem([{ key: "Tab", mode: "hold", path: [], holdMs: 5001 }], nested)).toMatch(/between 1 ms and 5000 ms/);
    expect(triggerProblem([{ key: "Tab", mode: "hold", path: ["w", "d"], holdMs: 5000 }], nested)).toBeNull();
    expect(triggerProblem([{ key: "Tab", mode: "tap", path: ["missing"], holdMs: 300 }], nested)).toMatch(/could not be found/);
  });

  it("migrates legacy rootShortcut and honours explicit trigger lists", () => {
    const macDefault: LeaderTrigger = { key: "MetaRight", mode: "tap", path: [], holdMs: 300 };
    expect(leaderConfigOf(snapshot({ rootShortcut: "Control+Alt+Space" }), macDefault).triggers).toEqual([
      { key: "Control+Alt+Space", mode: "shortcut", path: [], holdMs: 300 },
    ]);
    expect(leaderConfigOf(snapshot({ rootShortcut: "Control+Alt+Space", triggers: [] }), macDefault).triggers).toEqual([]);
    expect(leaderConfigOf(snapshot({}), macDefault).triggers).toEqual([macDefault]);
    expect(leaderConfigOf(snapshot({}), null).triggers).toEqual([]);
  });

  it("checks path containment and duplicates nested trees with fresh action IDs", () => {
    expect(isBelow(["w", "d"], ["w"])).toBe(true);
    expect(isBelow(["w"], ["w", "d"])).toBe(false);
    const copy = duplicateItem(nested[0]);
    expect(copy.type).toBe("submenu");
    if (copy.type === "submenu" && copy.items[0].type === "submenu" && copy.items[0].items[0].type === "action") {
      expect(copy.items[0].items[0].action.id).not.toBe("a1");
    }
  });
});
