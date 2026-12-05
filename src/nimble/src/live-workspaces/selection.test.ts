import { describe, expect, it } from "vitest";
import { guidance, rememberSelection, rememberedSelection, type Selection } from "./selection";

describe("selection", () => {
  it("gives every pane one guidance line", () => {
    const all: Selection[] = [{ kind: "desktop" }, { kind: "workspace", workspace: "Mail", index: 0 }, { kind: "display", display: "1" },
      { kind: "bar", display: null }, { kind: "barPart", part: "numbers", display: null }, { kind: "barPart", part: "clock", display: null },
      { kind: "focus" }, { kind: "layout", display: "1" }, { kind: "setup", page: "keys" }, { kind: "setup", page: "layout" },
      { kind: "setup", page: "rules" }, { kind: "setup", page: "events" }, { kind: "guide" }];
    for (const selection of all) expect(guidance(selection)).toMatch(/\.$/);
    expect(guidance({ kind: "barPart", part: "clock", display: null })).toContain("Clock");
  });

  it("is kept across reloads and ignores unknown values", () => {
    rememberSelection({ kind: "focus" });
    expect(rememberedSelection()).toEqual({ kind: "focus" });
    localStorage.setItem("nimble.workspaces.selection", "{\"kind\":\"zones\"}");
    expect(rememberedSelection()).toBeNull();
    localStorage.setItem("nimble.workspaces.selection", "not json");
    expect(rememberedSelection()).toBeNull();
    rememberSelection({ kind: "focus" });
    rememberSelection(null);
    expect(rememberedSelection()).toBeNull();
  });
});
