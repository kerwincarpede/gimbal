import { blankTarget, unavailableTargets, type Platform, type PlatformTargets } from "../runtime/types";
import type { Profile } from "../workspace/api";
import { profileHasLayoutForPlatform } from "../workspace/layouts";
import { newActionId } from "./tree";
import type { MenuItem } from "./types";

export type IdeaName = "workspaces" | "projects" | "links";

export interface Idea {
  name: IdeaName;
  title: string;
  text: string;
  icon: "launch" | "folder" | "url";
}

export const IDEAS: Idea[] = [
  { name: "workspaces", title: "Workspaces", text: "One key per workspace. Shift and the same key rearranges its windows.", icon: "launch" },
  { name: "projects", title: "Projects", text: "A menu per project: open its folder and editor, and start its dev server.", icon: "folder" },
  { name: "links", title: "Links", text: "Bookmarks and raycast:// deep links you reach for every day.", icon: "url" },
];

function keyFor(name: string, used: Set<string>): string | null {
  const key = [...name.toLowerCase().replace(/[^a-z]/g, ""), ..."abcdefghijklmnopqrstuvwxyz"].find((candidate) => !used.has(candidate));
  if (key) used.add(key);
  return key ?? null;
}

function urlEverywhere(url: string): PlatformTargets {
  return { macos: { type: "url", url }, windows: { type: "url", url }, linux: { type: "url", url } };
}

function action(key: string, label: string, targets: PlatformTargets, autoLabel = false): MenuItem {
  return { type: "action", key, autoLabel, action: { id: newActionId(), label, targets } };
}

/**
 * The starter menu an idea card fills. Keys follow names; whatever a card
 * cannot know, such as a project's folder, is left for the user to choose.
 */
export function ideaItems(idea: IdeaName, profiles: Profile[], platform: Platform, wayland: boolean): MenuItem[] {
  if (idea === "workspaces") {
    const used = new Set<string>();
    return profiles.flatMap((profile) => {
      const key = keyFor(profile.name, used);
      if (!key) return [];
      const launch: MenuItem = { type: "workspace", key, autoLabel: true, label: `Launch ${profile.name}`, profileId: profile.id, mode: "activate" };
      if (!profileHasLayoutForPlatform(profile, platform, wayland)) return [launch];
      return [launch, { type: "workspace", autoLabel: true, key: key.toUpperCase(), label: `Rearrange ${profile.name}`, profileId: profile.id, mode: "restore" }];
    });
  }
  if (idea === "projects") {
    const here = (type: "folder" | "app" | "command"): PlatformTargets => ({ ...unavailableTargets(), [platform]: blankTarget(type, platform) });
    return [{
      type: "submenu",
      autoLabel: false,
      key: "p",
      label: "My project",
      items: [action("o", "Open folder", here("folder"), true), action("e", "Open in editor", here("app")), action("d", "Dev server", here("command"))],
    }];
  }
  const links = [
    action("g", "GitHub notifications", urlEverywhere("https://github.com/notifications")),
    action("c", "Calendar", urlEverywhere("https://calendar.google.com")),
    action("m", "Mail", urlEverywhere("https://mail.google.com")),
  ];
  if (platform === "macos") {
    links.push(action("s", "My schedule in Raycast", { ...unavailableTargets(), macos: { type: "url", url: "raycast://extensions/raycast/calendar/my-schedule" } }));
  }
  return links;
}

/** The keys a card shows as a preview of what it fills. */
export function ideaKeys(idea: IdeaName, profiles: Profile[], platform: Platform, wayland: boolean): string[] {
  return ideaItems(idea, profiles, platform, wayland).map((item) => item.key).slice(0, 6);
}
