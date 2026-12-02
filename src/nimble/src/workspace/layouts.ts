import { targetProblem, type Action, type AppId, type Platform } from "../runtime/types";
import type { OpenWindow, OpenWindows, Placement, Profile, RelativeRect, SavedLayout, WorkspaceDisplay } from "./api";
import { EXCLUDED_LABEL } from "./rules";

/** Named work-area-relative rectangle presets offered in the visual editor. */
export interface LayoutPreset {
  name: string;
  rect: RelativeRect;
}

export const LAYOUT_PRESETS: LayoutPreset[] = [
  { name: "Full", rect: { x: 0, y: 0, width: 100, height: 100 } },
  { name: "Left half", rect: { x: 0, y: 0, width: 50, height: 100 } },
  { name: "Right half", rect: { x: 50, y: 0, width: 50, height: 100 } },
  { name: "Left third", rect: { x: 0, y: 0, width: 33, height: 100 } },
  { name: "Centre third", rect: { x: 33, y: 0, width: 34, height: 100 } },
  { name: "Right third", rect: { x: 67, y: 0, width: 33, height: 100 } },
  { name: "Top-left quarter", rect: { x: 0, y: 0, width: 50, height: 50 } },
  { name: "Top-right quarter", rect: { x: 50, y: 0, width: 50, height: 50 } },
  { name: "Bottom-left quarter", rect: { x: 0, y: 50, width: 50, height: 50 } },
  { name: "Bottom-right quarter", rect: { x: 50, y: 50, width: 50, height: 50 } },
];

/** The preset a rectangle matches exactly, if any. */
export function presetOf(rect: RelativeRect): LayoutPreset | undefined {
  return LAYOUT_PRESETS.find(({ rect: r }) => r.x === rect.x && r.y === rect.y && r.width === rect.width && r.height === rect.height);
}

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

/** Saved selectors that overlap: they remain editable but are never routed. */
export function ambiguousPlacements(profile: Profile, layout: SavedLayout): Set<string> {
  const ambiguous = new Set<string>();
  for (const placement of layout.placements) {
    const target = profile.items.find((item) => item.id === placement.itemId)?.targets[layout.platform];
    if (target?.type !== "app") continue;
    for (const other of layout.placements) {
      if (other === placement) continue;
      const otherTarget = profile.items.find((item) => item.id === other.itemId)?.targets[layout.platform];
      if (otherTarget?.type === "app" && sameAppIdentity(target.app, otherTarget.app)
        && (!placement.title.trim() || !other.title.trim() || placement.title.trim() === other.title.trim())) ambiguous.add(placement.id);
    }
  }
  return ambiguous;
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
    for (const placement of layout.placements) {
      if (!placement.id.trim() || ids.has(placement.id)) {
        return "Each window placement needs a unique ID.";
      }
      ids.add(placement.id);
      const item = profile.items.find(({ id }) => id === placement.itemId);
      const target = item?.targets[layout.platform];
      if (!target || target.type !== "app") {
        return "Each placement needs a bench application on its platform.";
      }
      if (!layout.displays.includes(placement.displayId)) {
        return "Choose a display from this setup for each placement.";
      }
      if (placement.desk !== undefined && placement.desk !== null && !placement.desk.trim()) {
        return "Enter a workspace name for the placement, or omit it.";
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

/** A display drawn on the arrange canvas, in percent of the canvas. */
export interface CanvasDisplay {
  id: string;
  name: string;
  connected: boolean;
  left: number;
  top: number;
  width: number;
  height: number;
}

/** The canvas is 16:7. */
const CANVAS = { width: 1600, height: 700 };

/**
 * Lays a display setup out on the canvas, to scale and in position when its
 * displays are connected, side by side when they are not.
 */
export function canvasDisplays(layout: Pick<SavedLayout, "displays" | "displayNames">, live: WorkspaceDisplay[]): CanvasDisplay[] {
  const byId = new Map(live.map((display) => [display.id, display]));
  const allLive = layout.displays.length > 0 && layout.displays.every((id) => {
    const display = byId.get(id);
    return !!display && display.workArea.width > 0 && display.workArea.height > 0;
  });
  const rects = layout.displays.map((id, index) => {
    const display = byId.get(id);
    return allLive && display ? display.workArea : { x: index * 1800, y: 0, width: 1600, height: 1000 };
  });
  if (!rects.length) return [];
  const minX = Math.min(...rects.map((r) => r.x));
  const minY = Math.min(...rects.map((r) => r.y));
  const spanX = Math.max(1, Math.max(...rects.map((r) => r.x + r.width)) - minX);
  const spanY = Math.max(1, Math.max(...rects.map((r) => r.y + r.height)) - minY);
  const scale = Math.min((CANVAS.width * 0.9) / spanX, (CANVAS.height * 0.84) / spanY);
  const offsetX = (CANVAS.width - spanX * scale) / 2;
  const offsetY = (CANVAS.height - spanY * scale) / 2;
  return layout.displays.map((id, index) => {
    const r = rects[index];
    return {
      id,
      name: displayLabel(id, layout, live),
      connected: byId.has(id),
      left: ((offsetX + (r.x - minX) * scale) / CANVAS.width) * 100,
      top: ((offsetY + (r.y - minY) * scale) / CANVAS.height) * 100,
      width: ((r.width * scale) / CANVAS.width) * 100,
      height: ((r.height * scale) / CANVAS.height) * 100,
    };
  });
}

/** A new display setup for the displays connected now. */
export function connectedSetup(platform: SavedLayout["platform"], displays: WorkspaceDisplay[]): SavedLayout {
  return {
    platform,
    displays: displays.map((display) => display.id),
    displayNames: Object.fromEntries(displays.map((display) => [display.id, display.name])),
    placements: [],
  };
}

/**
 * Puts `windows` into the display setup for `displays`: each placement for
 * the same app (and title, when it has one) takes the window's place.
 * Returns the new layouts and how many placements moved or were added.
 */
export function placeFromWindows(
  profile: Profile,
  platform: SavedLayout["platform"],
  displays: WorkspaceDisplay[],
  windows: OpenWindow[],
  addMissing = true,
): { layouts: SavedLayout[]; placed: number } {
  const layouts = [...(profile.layouts ?? [])];
  const ids = displays.map((display) => display.id);
  let index = layouts.findIndex((layout) => layout.platform === platform && sameTopology(layout.displays, ids));
  if (index < 0) {
    layouts.push(connectedSetup(platform, displays));
    index = layouts.length - 1;
  }
  const layout = layouts[index];
  const used = new Set<string>();
  let placed = 0;
  const placements: Placement[] = layout.placements.map((placement) => {
    const item = profile.items.find(({ id }) => id === placement.itemId);
    const target = item?.targets[platform];
    if (!target || target.type !== "app") return placement;
    const window = windows.find((candidate) => !candidate.excluded
      && !used.has(candidate.id)
      && sameAppIdentity(candidate.app, target.app)
      && (!placement.title.trim() || candidate.title === placement.title.trim()));
    if (!window) return placement;
    used.add(window.id);
    placed += 1;
    return { ...placement, displayId: window.displayId, rect: clampRect(window.rect) };
  });
  if (addMissing) {
    for (const item of profile.items) {
      const target = item.targets[platform];
      if (target.type !== "app" || placements.some((placement) => placement.itemId === item.id)) continue;
      const window = windows.find((candidate) => !candidate.excluded && !used.has(candidate.id) && sameAppIdentity(candidate.app, target.app));
      if (!window) continue;
      used.add(window.id);
      placed += 1;
      placements.push({ id: crypto.randomUUID(), itemId: item.id, title: "", displayId: window.displayId, rect: clampRect(window.rect) });
    }
  }
  layouts[index] = {
    ...layout,
    displayNames: { ...(layout.displayNames ?? {}), ...Object.fromEntries(displays.map((display) => [display.id, display.name])) },
    placements,
  };
  return { layouts, placed };
}

/** Why this row cannot safely supply a saved workspace selector. */
export function captureAssignmentProblem(window: OpenWindow, all: OpenWindow[]): string | null {
  if (window.excluded) return EXCLUDED_LABEL;
  const peers = all.filter((other) => sameAppIdentity(other.app, window.app));
  if ((peers.length > 1 && !window.title.trim()) || peers.some((other) => other.id !== window.id && other.title.trim() === window.title.trim())) {
    return "Skipped workspace and order: give same-app windows distinct, non-empty titles.";
  }
  if (window.assignment?.state !== "managed") return window.assignment?.reason ?? "Workspace and order are unavailable for this window.";
  return null;
}

function orderedCapture(open: OpenWindows, chosen: Set<string>, assignments: boolean): OpenWindow[] {
  const picked = open.windows.filter((window) => !window.excluded && chosen.has(window.id));
  if (!assignments) return picked;
  // Only managed, unambiguous rows participate; skipped rows keep their slots.
  const sorted = picked.filter((window) => !captureAssignmentProblem(window, open.windows)).sort((a, b) => {
    if (a.assignment?.state !== "managed" || b.assignment?.state !== "managed") return 0;
    return a.assignment.desk.localeCompare(b.assignment.desk) || a.assignment.order - b.assignment.order;
  });
  let index = 0;
  return picked.map((window) => captureAssignmentProblem(window, open.windows) ? window : sorted[index++]);
}

/** Updates only ticked windows, retaining every unticked placement and its order. */
export function mergeCapturedWindows(profile: Profile, open: OpenWindows, chosen: Set<string>, platform: SavedLayout["platform"], assignments: boolean): Profile {
  const captured = captureItems(open, chosen, platform, assignments);
  const items = [...profile.items];
  const itemIds = new Map<string, string>();
  for (const item of captured.items) {
    const target = item.targets[platform];
    const existing = items.find((candidate) => {
      const other = candidate.targets[platform];
      return target.type === "app" && other.type === "app" && sameAppIdentity(target.app, other.app);
    });
    itemIds.set(item.id, existing?.id ?? item.id);
    if (!existing) items.push(item);
  }
  const layout = captured.layouts[0];
  if (!layout) return { ...profile, items };
  const layouts = [...(profile.layouts ?? [])];
  const index = layouts.findIndex((other) => other.platform === platform && sameTopology(other.displays, layout.displays));
  if (index < 0) {
    layouts.push({ ...layout, placements: layout.placements.map((placement) => ({ ...placement, itemId: itemIds.get(placement.itemId)! })) });
    return { ...profile, items, layouts };
  }
  const before = layouts[index];
  const placements = [...before.placements];
  const used = new Set<string>();
  const changed: Placement[] = [];
  const reorder = new Set<string>();
  const picked = orderedCapture(open, chosen, assignments);
  layout.placements.forEach((placement, row) => {
    const itemId = itemIds.get(placement.itemId)!;
    const window = picked[row];
    const candidates = placements.filter((other) => !used.has(other.id) && other.itemId === itemId && other.title.trim() === window.title.trim());
    const wildcard = placements.filter((other) => !used.has(other.id) && other.itemId === itemId && !other.title.trim());
    const peers = open.windows.filter((other) => sameAppIdentity(other.app, window.app));
    const match = candidates.length === 1 ? candidates[0] : peers.length === 1 && wildcard.length === 1 ? wildcard[0] : undefined;
    const next = match ? { ...match, displayId: placement.displayId, rect: placement.rect,
      ...(placement.desk ? { desk: placement.desk, title: window.title } : {}) }
      : { ...placement, itemId, title: peers.length > 1 || before.placements.some((other) => other.itemId === itemId) ? window.title : placement.title };
    used.add(next.id);
    if (match) placements[placements.indexOf(match)] = next;
    else placements.push(next);
    if (assignments && !captureAssignmentProblem(window, open.windows)) {
      reorder.add(next.id);
      changed.push(next);
    }
  });
  // Only successful assignments exchange slots; unticked and skipped rows stay put.
  let row = 0;
  layouts[index] = { ...before, displayNames: { ...before.displayNames, ...layout.displayNames },
    placements: assignments ? placements.map((placement) => reorder.has(placement.id) ? changed[row++] : placement) : placements };
  return { ...profile, items, layouts };
}

/** What a group of captured windows of one app becomes: one item, a placement per window. */
export function captureItems(open: OpenWindows, chosen: Set<string>, platform: SavedLayout["platform"], assignments = false): { items: Action[]; layouts: SavedLayout[] } {
  const picked = orderedCapture(open, chosen, assignments);
  const groups: { app: OpenWindow["app"]; name: string; windows: OpenWindow[] }[] = [];
  for (const window of picked) {
    const group = groups.find((candidate) => sameAppIdentity(candidate.app, window.app));
    if (group) group.windows.push(window);
    else groups.push({ app: window.app, name: window.appName, windows: [window] });
  }
  const items = groups.map((group) => ({
    id: crypto.randomUUID(),
    label: group.name,
    targets: { windows: { type: "unavailable" as const }, macos: { type: "unavailable" as const }, linux: { type: "unavailable" as const }, [platform]: { type: "app" as const, app: group.app } },
  }));
  if (!open.displays.length) return { items, layouts: [] };
  const layout = connectedSetup(platform, open.displays);
  layout.placements = picked.map((window) => {
    const index = groups.findIndex((group) => sameAppIdentity(group.app, window.app));
    return {
      id: crypto.randomUUID(),
      itemId: items[index].id,
      title: open.windows.filter((other) => sameAppIdentity(other.app, window.app)).length > 1 || assignments ? window.title : "",
      displayId: window.displayId,
      rect: clampRect(window.rect),
      ...(assignments && !captureAssignmentProblem(window, open.windows) && window.assignment?.state === "managed" ? { desk: window.assignment.desk } : {}),
    };
  });
  return { items, layouts: [layout] };
}
