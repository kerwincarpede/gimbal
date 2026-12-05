import type { Platform } from "../runtime/types";

export type StepId = "welcome" | "permissions" | "leader" | "workspace" | "done";

export interface SetupStep {
  id: StepId;
  label: string;
}

export interface SetupExisting {
  leader: boolean;
  workspace: boolean;
}

export function setupSteps(platform: Platform, wayland: boolean, existing: SetupExisting = { leader: false, workspace: false }): SetupStep[] {
  const permissions: SetupStep[] =
    platform === "macos" ? [{ id: "permissions", label: "Permissions" }] : platform === "linux" && wayland ? [{ id: "permissions", label: "Shortcuts" }] : [];
  return [
    { id: "welcome", label: "Welcome" },
    ...permissions,
    ...(existing.leader ? [] : [{ id: "leader" as const, label: "Main leader" }]),
    ...(existing.workspace ? [] : [{ id: "workspace" as const, label: "First Bench" }]),
    { id: "done", label: "Done" },
  ];
}
