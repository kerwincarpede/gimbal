import type { ManagementStatus } from "./api";

export interface StripState {
  shape: "on" | "off" | "paused" | "working" | "attention";
  heading: string;
  reason: string;
  primary?: "enable" | "resume" | "recover" | "permissions" | "check" | "code";
}

export const SHAPES: Record<StripState["shape"], string> = { on: "●", off: "○", paused: "‖", working: "◌", attention: "⚠" };

export function stripState(status: ManagementStatus, empty: boolean): StripState {
  const managing = status.ownership === "manager";
  if (status.workspaceMode === "recoveryPending") {
    return {
      shape: "attention", heading: "Waiting for windows to come back", primary: "recover",
      reason: status.recoveryError ?? "Nimble won’t place windows until they do. It retries after a display or permission change.",
    };
  }
  if (status.recoveryError) {
    return { shape: "attention", heading: "Some windows couldn’t come back", reason: `${status.recoveryError} Their frames are still saved.`, primary: "recover" };
  }
  if (status.ownership === "permissionRequired" || status.permission === false) {
    return { shape: "attention", heading: "Needs Accessibility access", reason: "macOS must allow Nimble to move windows. Nothing moves until it does.", primary: "permissions" };
  }
  if (status.ownership === "conflict" || status.conflict) {
    return {
      shape: "attention", heading: `${status.conflict ?? "Another window manager"} is managing windows`, primary: "check",
      reason: "Nimble stays out of the way while it runs. Quit it to use Workspaces.",
    };
  }
  const settings = status.tilingError ?? status.workspaceError;
  if (settings && status.enabled) {
    return { shape: "attention", heading: "tiling.toml has a problem", reason: `${settings} Using the last settings that worked.`, primary: "code" };
  }
  if (status.ownership === "workspaceRecipe") {
    return { shape: "working", heading: "A Bench is placing windows", reason: "Tiling waits until it finishes." };
  }
  if (managing && status.paused) {
    return {
      shape: "paused", heading: "Paused", primary: "resume",
      reason: "Windows stay where they are and hidden windows are back. Workspace and window keys don’t work until you resume, and the focus highlight on the map is dashed. Events keep running.",
    };
  }
  if (managing) {
    const hidden = (status.workspaces ?? []).reduce((count, workspace) => count + workspace.parked, 0);
    const reason = empty ? "Each display tiles its windows as one group. Add Workspaces to switch between groups."
      : status.workspaceMode === "isolated" && hidden ? `${hidden} ${hidden === 1 ? "window" : "windows"} hidden on other Workspaces`
        : `${status.displays.length} ${status.displays.length === 1 ? "display" : "displays"} · ${status.tiledWindows ?? 0} windows tiled`;
    return { shape: "on", heading: "Managing windows", reason };
  }
  return {
    shape: "off", heading: "Window management is off", primary: "enable",
    reason: empty ? "With no Workspaces, each display tiles as one group." : "Nothing moves until you turn it on.",
  };
}
