import type { Platform } from "../runtime/types";

/** A step of first-run setup. */
export type StepId = "welcome" | "permissions" | "leader" | "workspace" | "done";

export interface SetupStep {
  id: StepId;
  label: string;
}

/** Whether a leader and a workspace already existed when setup opened. */
export interface SetupExisting {
  leader: boolean;
  workspace: boolean;
}

/**
 * The steps setup shows on this platform, leaving out the leader and
 * workspace steps when those already existed. macOS asks for two permissions and
 * Wayland approves shortcuts; Windows and X11 have nothing to allow, so they
 * skip that step.
 */
export function setupSteps(platform: Platform, wayland: boolean, existing: SetupExisting = { leader: false, workspace: false }): SetupStep[] {
  const permissions: SetupStep[] =
    platform === "macos" ? [{ id: "permissions", label: "Permissions" }] : platform === "linux" && wayland ? [{ id: "permissions", label: "Shortcuts" }] : [];
  return [
    { id: "welcome", label: "Welcome" },
    ...permissions,
    ...(existing.leader ? [] : [{ id: "leader" as const, label: "Main leader" }]),
    ...(existing.workspace ? [] : [{ id: "workspace" as const, label: "First workspace" }]),
    { id: "done", label: "Done" },
  ];
}
