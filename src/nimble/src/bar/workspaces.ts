import type { BarWorkspace } from "./api";

export interface WorkspaceSlot {
  workspace: BarWorkspace;
  number: string;
  current: boolean;
  showingElsewhere: boolean;
}

/** Gives each Workspace a stable label from its place in the configured order, across displays. */
export function workspaceSlots(rows: BarWorkspace[], displayId: string): WorkspaceSlot[] {
  return rows.map((workspace, index) => ({
    workspace,
    number: /^\d+$/.test(workspace.name) ? workspace.name : String(workspace.position ?? index + 1),
    current: workspace.showing && workspace.displayId === displayId,
    showingElsewhere: workspace.showing && workspace.displayId !== displayId,
  }));
}

/** Splits the visible slots at the camera, with the extra slot to its left. */
export function splitSlots<T>(slots: T[], notched: boolean): [T[], T[]] {
  if (!notched) return [slots, []];
  const midpoint = Math.ceil(slots.length / 2);
  return [slots.slice(0, midpoint), slots.slice(midpoint)];
}

const SLOT_LIMIT = 10;

/** Keeps the current Workspace and selections on other displays visible when possible. */
export function limitSlots(slots: WorkspaceSlot[]): WorkspaceSlot[] {
  if (slots.length <= SLOT_LIMIT) return slots;
  const byPriority = [
    ...slots.filter((slot) => slot.current),
    ...slots.filter((slot) => slot.showingElsewhere),
    ...slots.filter((slot) => !slot.current && !slot.showingElsewhere),
  ];
  // The last slot opens the Workspaces overview.
  const visible = new Set(byPriority.slice(0, SLOT_LIMIT - 1));
  return slots.filter((slot) => visible.has(slot));
}
