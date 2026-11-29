import { targetProblem, type Action, type AppId, type Platform } from "../runtime/types";
import type { Profile, RelativeRect, SavedLayout, WorkspaceDisplay } from "./api";

/** Named work-area-relative rectangle presets offered in the visual editor. */
export interface LayoutPreset {
  name: string;
  rect: RelativeRect;
}

export const LAYOUT_PRESETS: LayoutPreset[] = [
  { name: "Full", rect: { x: 0, y: 0, width: 100, height: 100 } },
  { name: "Left half", rect: { x: 0, y: 0, width: 50, height: 100 } },
  { name: "Right half", rect: { x: 50, y: 0, width: 50, height: 100 } },
  { name: "Top half", rect: { x: 0, y: 0, width: 100, height: 50 } },
  { name: "Bottom half", rect: { x: 0, y: 50, width: 100, height: 50 } },
  { name: "Top left", rect: { x: 0, y: 0, width: 50, height: 50 } },
  { name: "Top right", rect: { x: 50, y: 0, width: 50, height: 50 } },
  { name: "Bottom left", rect: { x: 0, y: 50, width: 50, height: 50 } },
  { name: "Bottom right", rect: { x: 50, y: 50, width: 50, height: 50 } },
];

/** Clamps a work-area-relative rectangle so it stays inside 0–100%. */
export function clampRect(rect: RelativeRect): RelativeRect {
  const round = (value: number) => (Number.isFinite(value) ? Math.round(value) : 0);
  const width = Math.min(100, Math.max(1, round(rect.width)));
  const height = Math.min(100, Math.max(1, round(rect.height)));
  const x = Math.min(100 - width, Math.max(0, round(rect.x)));
  const y = Math.min(100 - height, Math.max(0, round(rect.y)));
  return { x, y, width, height };
}

/** Updates one rectangle field while keeping the rectangle inside 0–100%. */
export function updateRectField(
  rect: RelativeRect,
  field: keyof RelativeRect,
  rawValue: number,
): RelativeRect {
  const value = Number.isFinite(rawValue) ? Math.round(rawValue) : 0;
  if (field === "x") {
    const x = Math.min(99, Math.max(0, value));
    const width = Math.min(rect.width, 100 - x);
    return clampRect({ ...rect, x, width });
  }
  if (field === "y") {
    const y = Math.min(99, Math.max(0, value));
    const height = Math.min(rect.height, 100 - y);
    return clampRect({ ...rect, y, height });
  }
  return clampRect({ ...rect, [field]: value });
}

/** Whether two display ID lists describe the same set of displays. */
export function sameTopology(left: string[], right: string[]): boolean {
  const a = new Set(left.map((id) => id.trim()).filter(Boolean));
  const b = new Set(right.map((id) => id.trim()).filter(Boolean));
  if (a.size !== b.size) return false;
  for (const id of a) {
    if (!b.has(id)) return false;
  }
  return true;
}

/** Friendly display name from live displays, saved display names, or the stable ID. */
export function displayLabel(
  id: string,
  layout: Pick<SavedLayout, "displayNames">,
  liveDisplays: WorkspaceDisplay[],
): string {
  const live = liveDisplays.find((display) => display.id === id);
  if (live) return live.name;
  const saved = layout.displayNames?.[id];
  return saved && saved.trim() ? saved : id;
}

/** Human-readable label for a saved display topology. */
export function layoutTopologyLabel(layout: SavedLayout, liveDisplays: WorkspaceDisplay[]): string {
  if (layout.displays.length === 0) return "Empty setup";
  return layout.displays.map((id) => displayLabel(id, layout, liveDisplays)).join(" + ");
}

/** Items in `profile` that target an application on `platform`. */
export function appItemsForPlatform(profile: Profile, platform: Platform): Action[] {
  return profile.items.filter((item) => item.targets[platform].type === "app");
}

function normalizeDesktopId(id: string): string {
  return id.endsWith(".desktop") ? id.slice(0, -".desktop".length) : id;
}

/** Mirrors `apps::same_identity` in Rust for duplicate-selector validation. */
export function sameAppIdentity(left: AppId, right: AppId): boolean {
  if (left.kind !== right.kind) return false;
  switch (left.kind) {
    case "desktopId":
      return right.kind === "desktopId" && normalizeDesktopId(left.id) === normalizeDesktopId(right.id);
    case "exe":
      return right.kind === "exe" && left.path.replace(/\//g, "\\").toLowerCase() === right.path.replace(/\//g, "\\").toLowerCase();
    case "bundleId":
    case "aumid":
      return right.kind === left.kind && left.id === right.id;
  }
}

/** Client-side layout validation mirroring `layout::validate` in Rust. */
export function layoutProblem(profile: Profile): string | null {
  if (profile.waylandCommand) {
    const issue = targetProblem({ type: "command", command: profile.waylandCommand }, "linux");
    if (issue) return `Wayland command. ${issue}`;
  }
  const layouts = profile.layouts ?? [];
  const seenTopologies: SavedLayout[] = [];
  for (const layout of layouts) {
    if (layout.displays.some((id) => !id || id.trim() !== id)) {
      return "Each display setup needs a distinct set of displays.";
    }
    const unique = new Set(layout.displays);
    if (unique.size === 0 || unique.size !== layout.displays.length) {
      return "Each display setup needs a distinct set of displays.";
    }
    if (seenTopologies.some((other) => other.platform === layout.platform && sameTopology(other.displays, layout.displays))) {
      return "Each display setup needs a distinct set of displays.";
    }
    seenTopologies.push(layout);

    const ids = new Set<string>();
    const selectors: { app: AppId; title: string }[] = [];
    for (const placement of layout.placements) {
      if (!placement.id.trim() || ids.has(placement.id)) {
        return "Each window placement needs a unique ID.";
      }
      ids.add(placement.id);
      const item = profile.items.find(({ id }) => id === placement.itemId);
      const target = item?.targets[layout.platform];
      if (!target || target.type !== "app") {
        return "Each placement needs a profile application on its platform.";
      }
      const title = placement.title.trim();
      if (
        selectors.some(
          (existing) =>
            sameAppIdentity(existing.app, target.app) &&
            (!title || !existing.title || existing.title === title),
        )
      ) {
        return "Give placements for the same application distinct window titles.";
      }
      selectors.push({ app: target.app, title });
      if (!layout.displays.includes(placement.displayId)) {
        return "Choose a display from this setup for each placement.";
      }
      const { x, y, width, height } = placement.rect;
      if (
        width < 1 ||
        height < 1 ||
        [x, y, width, height].some((value) => !Number.isFinite(value) || value < 0 || value > 100)
      ) {
        return "Placement offsets must be 0–100% and sizes must be 1–100%.";
      }
    }
  }
  return null;
}

/** Removes placements referencing a deleted item so the profile stays valid. */
export function pruneLayoutsForRemovedItem(layouts: SavedLayout[], itemId: string): SavedLayout[] {
  return layouts.map((layout) => ({
    ...layout,
    placements: layout.placements.filter((placement) => placement.itemId !== itemId),
  }));
}

/** Whether the profile has a restorable layout or Wayland command on the active platform. */
export function profileHasLayoutForPlatform(profile: Profile, platform: Platform, wayland: boolean): boolean {
  const hasSaved = (profile.layouts ?? []).some(
    (layout) => layout.platform === platform && layout.placements.length > 0,
  );
  if (platform === "linux" && wayland) {
    return hasSaved || !!profile.waylandCommand;
  }
  return hasSaved;
}

/** Normalised preview box (0–100%) for arranging connected displays proportionally. */
export interface DisplayPreviewBox {
  id: string;
  name: string;
  primary: boolean;
  connected: boolean;
  workAreaText: string | null;
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Computes a proportional multi-display layout preview for a saved topology. */
export function buildDisplayPreview(
  layout: SavedLayout,
  liveDisplays: WorkspaceDisplay[],
  isCurrentPlatform: boolean,
): DisplayPreviewBox[] {
  const liveById = new Map(liveDisplays.map((display) => [display.id, display]));
  const matched = layout.displays.map((id) => ({
    id,
    name: displayLabel(id, layout, liveDisplays),
    live: isCurrentPlatform ? liveById.get(id) : undefined,
  }));

  const allLive = matched.length > 0 && matched.every((entry) => entry.live && entry.live.workArea.width > 0 && entry.live.workArea.height > 0);
  if (allLive) {
    const rects = matched.map((entry) => entry.live!.workArea);
    const minX = Math.min(...rects.map((r) => r.x));
    const minY = Math.min(...rects.map((r) => r.y));
    const maxX = Math.max(...rects.map((r) => r.x + r.width));
    const maxY = Math.max(...rects.map((r) => r.y + r.height));
    const spanX = Math.max(1, maxX - minX);
    const spanY = Math.max(1, maxY - minY);
    return matched.map(({ id, name, live }) => {
      const area = live!.workArea;
      return {
        id,
        name,
        primary: live!.primary,
        connected: true,
        workAreaText: `${area.width}×${area.height}`,
        left: ((area.x - minX) / spanX) * 100,
        top: ((area.y - minY) / spanY) * 100,
        width: (area.width / spanX) * 100,
        height: (area.height / spanY) * 100,
      };
    });
  }

  const count = Math.max(1, matched.length);
  const slotWidth = 100 / count;
  return matched.map(({ id, name, live }, index) => ({
    id,
    name,
    primary: live?.primary ?? index === 0,
    connected: isCurrentPlatform ? !!live : true,
    workAreaText: live ? `${live.workArea.width}×${live.workArea.height}` : null,
    left: index * slotWidth,
    top: 0,
    width: slotWidth,
    height: 100,
  }));
}
