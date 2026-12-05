import { invoke } from "@tauri-apps/api/core";
import type { Action, AppId, CommandSpec, Platform } from "../runtime/types";

export interface RelativeRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Placement {
  id: string;
  itemId: string;
  title: string;
  displayId: string;
  rect: RelativeRect;
  desk?: string | null;
}

export interface SavedLayout {
  platform: Platform;
  displays: string[];
  displayNames?: Record<string, string>;
  placements: Placement[];
}

export interface DisplayRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface WorkspaceDisplay {
  id: string;
  name: string;
  workArea: DisplayRect;
  primary: boolean;
}

export interface Displays {
  platform: Platform;
  displays: WorkspaceDisplay[];
  wayland: boolean;
  unavailable: string | null;
}

export type GlyphShape = "ring" | "square" | "tri" | "diamond" | "bars" | "cross";

export interface Profile {
  id: string;
  name: string;
  items: Action[];
  layouts?: SavedLayout[];
  waylandCommand?: CommandSpec | null;
  color?: number | null;
  glyph?: GlyphShape | null;
  landingDesk?: string | null;
  rerunOnSwitch?: string[];
}

export interface InstalledApp {
  name: string;
  app: AppId;
}

export type CapturedAssignment = { state: "managed"; desk: string; order: number } | { state: "skipped"; reason: string };

export interface OpenWindow {
  id: string;
  app: AppId;
  appName: string;
  assignment?: CapturedAssignment;
  excluded?: boolean;
  title: string;
  displayId: string;
  rect: RelativeRect;
}

export interface AppRule {
  platform?: Platform;
  bundleId?: string;
  appName?: string;
  exe?: string;
  aumid?: string;
  desktopId?: string;
  wmClass?: string;
  label?: string;
}

export type AppPlacementRule = "useWorkspaceLayout" | "floatOnWorkspace" | "excludeFromManagement";

export interface RuleChange {
  label: string | null;
  apps: AppRule[];
  rule: AppPlacementRule;
  remove?: AppRule[];
}

export type ReleaseState = "releasing" | "blocked";

export interface PendingExclusionRelease {
  bundleId: string;
  appName: string;
  workspace: string;
  state: ReleaseState;
  reason?: string;
}

export interface AppRulesSnapshot {
  folder: string;
  revision: string;
  problem: string | null;
  float: AppRule[];
  exclude: AppRule[];
  pendingReleases: PendingExclusionRelease[];
  problems: string[];
}

export interface OpenWindows {
  available: boolean;
  reason: string | null;
  displays: WorkspaceDisplay[];
  windows: OpenWindow[];
}

export interface ActivityEntry {
  at: number;
  mode: ActivationMode;
  state: "finished" | "cancelled";
  total: number;
  done: number;
  note: string | null;
}

export interface WorkspaceConfig {
  profiles: Profile[];
}

export interface WorkspaceSnapshot {
  folder: string;
  revision: string;
  recoveredFrom: string | null;
  config: WorkspaceConfig;
  profileErrors: Record<string, string>;
}

export type ActivationMode = "activate" | "switch" | "restore";

export type ActivationState = "running" | "cancelling" | "finished" | "cancelled";

export type PlacementResult =
  | { state: "restored"; message: string }
  | { state: "preserved"; message: string }
  | { state: "fallback"; message: string }
  | { state: "skipped"; message: string };

export type LayoutOutcome =
  | { state: "restored"; message: string }
  | { state: "partial"; message: string }
  | { state: "unavailable"; message: string }
  | { state: "failed"; message: string };

export type ItemResult =
  | { state: "pending" | "running" | "cancelled" | "handedOff" | "reused" | "skipped" | "alreadyRequested" | "completed" | "unavailable" }
  | { state: "failed"; reason: string };

export interface ItemProgress {
  id: string;
  label: string;
  result: ItemResult;
  placements?: PlacementResult[];
}

export interface Activation {
  id: number;
  profileName: string;
  mode?: ActivationMode;
  state: ActivationState;
  items: ItemProgress[];
  layout?: LayoutOutcome | null;
}

export type WorkspaceRequest =
  | { kind: "status" }
  | { kind: "load" }
  | { kind: "displays" }
  | { kind: "deskNames" }
  | { kind: "appRules" }
  | { kind: "excludedApps"; apps: AppId[] }
  | { kind: "saveAppRule"; folder: string; basedOn: string; change: RuleChange }
  | { kind: "lastApp" }
  | { kind: "activate"; profileId: string; folder: string; basedOn: string }
  | { kind: "switch"; profileId: string; folder: string; basedOn: string }
  | { kind: "restore"; profileId: string; folder: string; basedOn: string }
  | { kind: "activation" }
  | { kind: "cancel"; id: number }
  | { kind: "save"; config: WorkspaceConfig; folder: string; basedOn: string }
  | { kind: "apps" }
  | { kind: "checkApps"; apps: AppId[] }
  | { kind: "bundleNames"; bundleIds: string[] }
  | { kind: "openWindows" }
  | { kind: "activity"; profileId: string };

export interface WorkspaceResults {
  status: { profiles: boolean };
  load: WorkspaceSnapshot;
  displays: Displays;
  deskNames: string[];
  appRules: AppRulesSnapshot;
  excludedApps: boolean[];
  saveAppRule: AppRulesSnapshot;
  lastApp: InstalledApp | null;
  activate: Activation;
  switch: Activation;
  restore: Activation;
  activation: Activation | null;
  cancel: Activation | null;
  save: WorkspaceSnapshot;
  apps: InstalledApp[];
  checkApps: boolean[];
  bundleNames: (string | null)[];
  openWindows: OpenWindows;
  activity: ActivityEntry[];
}

export const ACTIVATION_EVENT = "workspace://activation";

export function workspace<K extends WorkspaceRequest["kind"]>(
  request: Extract<WorkspaceRequest, { kind: K }>,
): Promise<WorkspaceResults[K]> {
  return invoke<WorkspaceResults[K]>("workspace_request", { request });
}
