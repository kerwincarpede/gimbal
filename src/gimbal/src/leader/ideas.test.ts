import { describe, expect, it } from "vitest";
import type { Profile } from "../workspace/api";
import { IDEAS, ideaItems, ideaKeys } from "./ideas";
import type { MenuItem } from "./types";

const placement = { id: "p", itemId: "i", title: "", displayId: "d", rect: { x: 0, y: 0, width: 50, height: 50 } };
const profile = (id: string, name: string, extra: Partial<Profile> = {}): Profile => ({ id, name, items: [], ...extra });

function labels(items: MenuItem[]): string[] {
  return items.map((item) => (item.type === "action" ? item.action.label : item.label));
}

describe("leader ideas", () => {
  it("offers three ideas", () => {
    expect(IDEAS.map((idea) => idea.title)).toEqual(["Workspaces", "Projects", "Links"]);
  });

  it("gives each workspace a key from its name, and Shift rearranges one with a layout here", () => {
    const profiles = [
      profile("work", "Work", { layouts: [{ platform: "macos", displays: ["d"], placements: [placement] }] }),
      profile("writing", "Writing"),
      profile("w2", "!!"),
    ];
    const items = ideaItems("workspaces", profiles, "macos", false);
    expect(items.every((item) => item.autoLabel)).toBe(true);
    expect(items).toMatchObject([
      { type: "workspace", key: "w", label: "Launch Work", profileId: "work", mode: "activate" },
      { type: "workspace", key: "W", label: "Rearrange Work", profileId: "work", mode: "restore" },
      { type: "workspace", key: "r", label: "Launch Writing", profileId: "writing", mode: "activate" },
      // A name with no letters takes the first free letter.
      { type: "workspace", key: "a", label: "Launch !!", profileId: "w2", mode: "activate" },
    ]);
    // The macOS layout is no use on Windows.
    expect(labels(ideaItems("workspaces", profiles.slice(0, 1), "windows", false))).toEqual(["Launch Work"]);
  });

  it("rearranges on Wayland only with a Wayland command or saved layout", () => {
    const sway = profile("s", "Sway", { waylandCommand: { mode: "shell", script: "swaymsg", cwd: null, env: [], timeoutMs: 1000, maxOutputBytes: 1024 } });
    expect(labels(ideaItems("workspaces", [sway], "linux", true))).toEqual(["Launch Sway", "Rearrange Sway"]);
    expect(labels(ideaItems("workspaces", [sway], "linux", false))).toEqual(["Launch Sway"]);
  });

  it("skips workspaces once every letter is taken", () => {
    const profiles = Array.from({ length: 27 }, (_, i) => profile(`p${i}`, "a"));
    const items = ideaItems("workspaces", profiles, "linux", false);
    expect(items).toHaveLength(26);
  });

  it("fills a project menu set up for this computer, leaving the folder to choose", () => {
    const [menu] = ideaItems("projects", [], "windows", false);
    if (menu.type !== "submenu") throw new Error("expected a submenu");
    expect(menu).toMatchObject({ key: "p", label: "My project" });
    expect(menu.items.map((item) => item.key)).toEqual(["o", "e", "d"]);
    expect(labels(menu.items)).toEqual(["Open folder", "Open in editor", "Dev server"]);
    const [folder, editor, server] = menu.items;
    if (folder.type !== "action" || editor.type !== "action" || server.type !== "action") throw new Error("expected actions");
    expect(folder.action.targets.windows).toEqual({ type: "folder", path: "" });
    expect(folder.action.targets.macos).toEqual({ type: "unavailable" });
    expect(editor.action.targets.windows).toEqual({ type: "app", app: { kind: "exe", path: "" } });
    expect(server.action.targets.windows.type).toBe("command");
  });

  it("adds a Raycast link only on macOS", () => {
    expect(ideaKeys("links", [], "macos", false)).toEqual(["g", "c", "m", "s"]);
    expect(ideaKeys("links", [], "linux", false)).toEqual(["g", "c", "m"]);
    const [github] = ideaItems("links", [], "linux", false);
    if (github.type !== "action") throw new Error("expected an action");
    expect(github.action.targets.linux).toEqual({ type: "url", url: "https://github.com/notifications" });
  });

  it("previews at most six keys", () => {
    const profiles = Array.from({ length: 8 }, (_, i) => profile(`p${i}`, String.fromCharCode(97 + i)));
    expect(ideaKeys("workspaces", profiles, "macos", false)).toEqual(["a", "b", "c", "d", "e", "f"]);
  });
});
