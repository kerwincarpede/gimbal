import { PLATFORMS, PLATFORM_NAMES, targetProblem, type Action, type AppId, type Platform, type Target } from "../runtime/types";
import type { IconName } from "../app/icons";
import type { GlyphShape, Profile } from "./api";
import { layoutProblem, profileHasLayoutForPlatform, pruneLayoutsForRemovedItem } from "./layouts";

export const GLYPHS: { shape: GlyphShape; name: string }[] = [
  { shape: "ring", name: "Ring" },
  { shape: "square", name: "Square" },
  { shape: "tri", name: "Triangle" },
  { shape: "diamond", name: "Diamond" },
  { shape: "bars", name: "Lines" },
  { shape: "cross", name: "Cross" },
];

export const COLOURS = ["Slate", "Teal", "Moss", "Ochre", "Brick", "Heather"];

export function plural(count: number, word: string, many = `${word}s`): string {
  return `${count} ${count === 1 ? word : many}`;
}

export function colourOf(profile: Pick<Profile, "id" | "color">): number {
  if (profile.color && profile.color >= 1 && profile.color <= 6) return profile.color;
  let hash = 0;
  for (const char of profile.id) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
  return (hash % 6) + 1;
}

export function glyphOf(profile: Pick<Profile, "glyph">): GlyphShape {
  return GLYPHS.some(({ shape }) => shape === profile.glyph) ? (profile.glyph as GlyphShape) : "ring";
}

export function itemType(item: Action, platform: Platform): Exclude<Target["type"], "unavailable"> | null {
  const target = item.targets[platform];
  return target.type === "unavailable" ? null : target.type;
}

export function appIdText(app: AppId): string {
  return app.kind === "exe" ? app.path : app.id;
}

export function targetSummary(target: Target): string {
  switch (target.type) {
    case "unavailable":
      return "";
    case "app":
      return appIdText(target.app);
    case "folder":
      return target.path;
    case "url":
      return target.url;
    case "urls":
      return target.urls.join("  ·  ");
    case "command": {
      const command = target.command;
      const text = command.mode === "shell" ? command.script.split("\n")[0] : [command.program, ...command.args].join(" ");
      return command.cwd ? `${text}  ·  in ${command.cwd}` : text;
    }
  }
}

export function metaLine(profile: Profile, platform: Platform, wayland: boolean): string {
  const setups = (profile.layouts ?? []).filter((layout) => layout.platform === platform).length;
  const windows = platform === "linux" && wayland
    ? (profile.waylandCommand ? "Wayland command" : "")
    : setups ? plural(setups, "display setup") : "no layout";
  return [plural(profile.items.length, "thing"), windows].filter(Boolean).join(" · ");
}

export function canRearrange(profile: Profile, platform: Platform, wayland: boolean): boolean {
  return profileHasLayoutForPlatform(profile, platform, wayland);
}

export function profileProblem(profile: Profile): string | null {
  if (!profile.name.trim()) return "Give the Bench a name.";
  if (profile.landingDesk !== undefined && profile.landingDesk !== null && !profile.landingDesk.trim()) {
    return "Choose a landing Workspace, or leave it unset.";
  }
  const rerun = new Set<string>();
  for (const id of profile.rerunOnSwitch ?? []) {
    if (rerun.has(id)) return "List each rerun item at most once.";
    rerun.add(id);
    const item = profile.items.find((entry) => entry.id === id);
    if (!item) return "Each rerun item must belong to this Bench.";
    const nonApp = PLATFORMS.some((platform) => {
      const type = item.targets[platform].type;
      return type === "folder" || type === "url" || type === "urls" || type === "command";
    });
    if (!nonApp) return "Only folders, websites and commands can rerun on switch.";
  }
  for (const item of profile.items) {
    if (!item.label.trim()) return "Give each thing a name.";
    for (const platform of PLATFORMS) {
      const issue = targetProblem(item.targets[platform], platform);
      if (issue) return `${item.label} on ${PLATFORM_NAMES[platform]}: ${issue}`;
    }
  }
  return layoutProblem(profile);
}

export function duplicateName(profiles: Profile[], name: string, exceptId?: string): boolean {
  const wanted = name.trim().toLowerCase();
  return !!wanted && profiles.some(({ id, name: other }) => id !== exceptId && other.trim().toLowerCase() === wanted);
}

export function uniqueName(profiles: Profile[], name: string): string {
  if (!duplicateName(profiles, name)) return name;
  for (let n = 2; ; n += 1) {
    const candidate = `${name} ${n}`;
    if (!duplicateName(profiles, candidate)) return candidate;
  }
}

export function removeProfileItem(profile: Profile, itemId: string): Profile {
  const rerun = profile.rerunOnSwitch?.filter((id) => id !== itemId);
  return {
    ...profile,
    items: profile.items.filter(({ id }) => id !== itemId),
    layouts: pruneLayoutsForRemovedItem(profile.layouts ?? [], itemId),
    ...(profile.rerunOnSwitch !== undefined ? { rerunOnSwitch: rerun } : {}),
  };
}

export function toggleProfileRerun(profile: Profile, itemId: string, enabled: boolean): Profile {
  const current = profile.rerunOnSwitch ?? [];
  const rerunOnSwitch = enabled
    ? (current.includes(itemId) ? current : [...current, itemId])
    : current.filter((id) => id !== itemId);
  return { ...profile, rerunOnSwitch };
}

export function duplicateProfile(profile: Profile, profiles: Profile[]): Profile {
  const ids = new Map(profile.items.map((item) => [item.id, crypto.randomUUID()]));
  return {
    ...profile,
    id: crypto.randomUUID(),
    name: uniqueName(profiles, profile.name),
    items: profile.items.map((item) => ({ ...item, id: ids.get(item.id) ?? crypto.randomUUID() })),
    layouts: (profile.layouts ?? []).map((layout) => ({
      ...layout,
      placements: layout.placements.map((placement) => ({
        ...placement,
        id: crypto.randomUUID(),
        itemId: ids.get(placement.itemId) ?? placement.itemId,
      })),
    })),
    ...(profile.rerunOnSwitch !== undefined ? { rerunOnSwitch: profile.rerunOnSwitch.map((id) => ids.get(id) ?? id) } : {}),
  };
}

export function moveItem<T>(items: T[], from: number, to: number): T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) return items;
  const next = [...items];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved);
  return next;
}

export function appsOf(items: Action[], platform: Platform): AppId[] {
  return items.flatMap((item) => {
    const target = item.targets[platform];
    return target.type === "app" ? [target.app] : [];
  });
}

export type AddKind = "app" | "folder" | "url" | "command";

export function addKinds(manager: string): { kind: AddKind; label: string; text: string; icon: IconName }[] {
  return [
    { kind: "app", label: "App", text: "Choose from your apps", icon: "app" },
    { kind: "folder", label: "Folder", text: `Opens in ${manager}`, icon: "folder" },
    { kind: "url", label: "Website", text: "Any address, including raycast:// links", icon: "url" },
    { kind: "command", label: "Command", text: "Runs a script or program", icon: "cmd" },
  ];
}
