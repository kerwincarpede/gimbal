import { describe, expect, it } from "vitest";
import type { ManagementStatus, NamedWorkspace } from "../api";
import { attention, list } from "./attention";

const row = (name: string, keys = 0): NamedWorkspace => ({
  name, color: null, display: "", enter: [], leave: [], benches: [], commands: [],
  keys: Array.from({ length: keys }, (_, index) => ({ chord: `Alt+${index}`, scope: "direct" as const, command: `workspace-switch ${name}` })),
});
const status: ManagementStatus = { ownership: "manager", displays: [] };

describe("attention", () => {
  it("is empty when every Workspace is named, has keys and nothing failed", () => {
    expect(attention(status, [row("Code", 1)], [])).toEqual([]);
  });

  it("names Workspaces without keys or names, Workspaces waiting for a display, and failed Events", () => {
    const away = [{ id: "D1", name: "DELL", workspaces: ["Mail"], layout: false, gaps: false, bar: false }];
    const failed = { ...status, hooks: { workspaceChanged: { at: 1, ok: false, code: 1, message: "boom" }, focusChanged: { at: 1, ok: true, code: 0, message: null } } };
    expect(attention(failed, [row("Code", 1), row("3"), row("4", 2), row("Mail")], away)).toEqual([
      { kind: "keys", text: "3 and Mail have no keys" },
      { kind: "name", workspace: "3", text: "Workspaces 3 and 4 have no names yet" },
      { kind: "away", display: "D1", text: "Mail waits for DELL, which isn't connected" },
      { kind: "events", text: "An Event failed the last time it ran" },
    ]);
  });

  it("words one Workspace and several failed Events", () => {
    const failed = { ...status, hooks: { workspaceChanged: { at: 1, ok: false, code: 1, message: null }, focusChanged: { at: 1, ok: false, code: 2, message: null } } };
    expect(attention(failed, [row("5", 1)], []).map((item) => item.text)).toEqual(["Workspace 5 has no name yet", "2 Events failed the last time they ran"]);
    expect(list(["A", "B", "C"])).toBe("A, B and C");
  });
});
