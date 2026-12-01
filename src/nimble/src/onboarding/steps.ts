import type { Platform } from "../runtime/types";

/** A step of first-run setup. */
export type StepId = "welcome" | "permissions" | "leader" | "workspace" | "done";

export interface SetupStep {
  id: StepId;
  label: string;
}

/**
 * The steps setup shows on this platform. macOS asks for two permissions and
 * Wayland approves shortcuts; Windows and X11 have nothing to allow, so they
 * skip that step.
 */
export function setupSteps(platform: Platform, wayland: boolean): SetupStep[] {
  const permissions: SetupStep[] =
    platform === "macos" ? [{ id: "permissions", label: "Permissions" }] : platform === "linux" && wayland ? [{ id: "permissions", label: "Shortcuts" }] : [];
  return [
    { id: "welcome", label: "Welcome" },
    ...permissions,
    { id: "leader", label: "Main leader" },
    { id: "workspace", label: "First workspace" },
    { id: "done", label: "Done" },
  ];
}
