import { invoke } from "@tauri-apps/api/core";
import type { Action, AppId, CommandSpec, Platform } from "../runtime/types";

/** Mirrors `RelativeRect` in src-tauri/src/workspace/layout/mod.rs. */
export interface RelativeRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Mirrors `Placement` in src-tauri/src/workspace/layout/mod.rs. */
export interface Placement {
  id: string;
  itemId: string;
  title: string;
  displayId: string;
  rect: RelativeRect;
  desk?: string | null;
}

/** Mirrors `SavedLayout` in src-tauri/src/workspace/layout/mod.rs. */
export interface SavedLayout {
  platform: Platform;
  displays: string[];
  displayNames?: Record<string, string>;
  placements: Placement[];
}

/** Mirrors `Rect` in src-tauri/src/workspace/layout/mod.rs. */
export interface DisplayRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Mirrors `Display` in src-tauri/src/workspace/layout/mod.rs. */
export interface WorkspaceDisplay {
  id: string;
  name: string;
  workArea: DisplayRect;
  primary: boolean;
}

/** Mirrors `Displays` in src-tauri/src/workspace/layout/mod.rs. */
export interface Displays {
  platform: Platform;
  displays: WorkspaceDisplay[];
  wayland: boolean;
  unavailable: string | null;
}

/** Mirrors the glyph names `Profile` accepts in src-tauri/src/workspace/profiles.rs. */
export type GlyphShape = "ring" | "square" | "tri" | "diamond" | "bars" | "cross";

/** Mirrors `Profile` in src-tauri/src/workspace/profiles.rs. */
export interface Profile {
  id: string;
  name: string;
  items: Action[];
  layouts?: SavedLayout[];
  waylandCommand?: CommandSpec | null;
  /** The plate colour, 1–6. */
  color?: number | null;
  glyph?: GlyphShape | null;
  landingDesk?: string | null;
  rerunOnSwitch?: string[];
}

/** Mirrors `InstalledApp` in src-tauri/src/workspace/apps/mod.rs. */
export interface InstalledApp {
  name: string;
  app: AppId;
}

/** Mirrors `CapturedAssignment` in src-tauri/src/workspace/layout/mod.rs. */
export type CapturedAssignment = { state: "managed"; desk: string; order: number } | { state: "skipped"; reason: string };

/** Mirrors `OpenWindow` in src-tauri/src/workspace/layout/mod.rs. */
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

/** Mirrors `AppRule` in src-tauri/src/tiling/rules.rs. */
export interface AppRule {
  platform?: Platform;
  bundleId?: string;
  appName?: string;
  exe?: string;
  aumid?: string;
  desktopId?: string;
  wmClass?: string;
  /** The name App rules shows, which also groups an app's IDs into one row. Never matches windows. */
  label?: string;
}

/** Mirrors `AppPlacementRule` in src-tauri/src/tiling/rules.rs. */
export type AppPlacementRule = "useWorkspaceLayout" | "floatOnWorkspace" | "excludeFromManagement";

/** Mirrors `RuleChange` in src-tauri/src/tiling/rule_edit.rs. */
export interface RuleChange {
  /** The name the rule shows; never used to match windows. */
  label: string | null;
  /** Every ID of the app the rule covers. */
  apps: AppRule[];
  /** `useWorkspaceLayout` removes the app's rules. */
  rule: AppPlacementRule;
  /** IDs to take out of the app's rule. */
  remove?: AppRule[];
}

/** Mirrors `ReleaseState` in src-tauri/src/tiling/rules.rs. */
export type ReleaseState = "releasing" | "blocked";

/** Mirrors `PendingExclusionRelease` in src-tauri/src/tiling/rules.rs. */
export interface PendingExclusionRelease {
  bundleId: string;
  appName: string;
  workspace: string;
  state: ReleaseState;
  reason?: string;
}

/** Mirrors `AppRulesSnapshot` in src-tauri/src/workspace/mod.rs. */
export interface AppRulesSnapshot {
  folder: string;
  revision: string;
  /** Why the rules can't be changed in the app now. */
  problem: string | null;
  float: AppRule[];
  exclude: AppRule[];
  pendingReleases: PendingExclusionRelease[];
  /** Rules that match nothing, and why. */
  problems: string[];
}

/** Mirrors `OpenWindows` in src-tauri/src/workspace/layout/mod.rs. */
export interface OpenWindows {
  available: boolean;
  reason: string | null;
  displays: WorkspaceDisplay[];
  windows: OpenWindow[];
}

/** Mirrors `ActivityEntry` in src-tauri/src/workspace/activity.rs. */
export interface ActivityEntry {
  /** Unix milliseconds. */
  at: number;
  mode: ActivationMode;
  state: "finished" | "cancelled";
  total: number;
  done: number;
  note: string | null;
}

/** Mirrors `WorkspaceConfig` in src-tauri/src/workspace/profiles.rs. */
export interface WorkspaceConfig {
  profiles: Profile[];
}

/** Mirrors `WorkspaceSnapshot` in src-tauri/src/workspace/profiles.rs. */
export interface WorkspaceSnapshot {
  folder: string;
  revision: string;
  recoveredFrom: string | null;
  config: WorkspaceConfig;
  profileErrors: Record<string, string>;
}

/** Mirrors `ActivationMode` in src-tauri/src/workspace/activation.rs. */
export type ActivationMode = "activate" | "switch" | "restore";

/** Mirrors `ActivationState` in src-tauri/src/workspace/activation.rs. */
export type ActivationState = "running" | "cancelling" | "finished" | "cancelled";

/** Mirrors `PlacementResult` in src-tauri/src/workspace/layout/mod.rs. */
export type PlacementResult =
  | { state: "restored"; message: string }
  | { state: "preserved"; message: string }
  | { state: "fallback"; message: string }
  | { state: "skipped"; message: string };

/** Mirrors `LayoutOutcome` in src-tauri/src/workspace/layout/mod.rs. */
export type LayoutOutcome =
  | { state: "restored"; message: string }
  | { state: "partial"; message: string }
  | { state: "unavailable"; message: string }
  | { state: "failed"; message: string };

/** Mirrors `ItemResult` in src-tauri/src/workspace/activation.rs. */
export type ItemResult =
  | { state: "pending" | "running" | "cancelled" | "handedOff" | "reused" | "skipped" | "alreadyRequested" | "completed" | "unavailable" }
  | { state: "failed"; reason: string };

/** Mirrors `ItemProgress` in src-tauri/src/workspace/activation.rs. */
export interface ItemProgress {
  id: string;
  label: string;
  result: ItemResult;
  placements?: PlacementResult[];
}

/** Mirrors `Activation` in src-tauri/src/workspace/activation.rs. */
export interface Activation {
  id: number;
  profileName: string;
  mode?: ActivationMode;
  state: ActivationState;
  items: ItemProgress[];
  layout?: LayoutOutcome | null;
}

/** Mirrors `WorkspaceRequest` in src-tauri/src/workspace/mod.rs. */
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

/** What each workspace request returns. */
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

/** Announced when an activation or layout restore starts or ends, from `ACTIVATION_EVENT` in Rust. */
export const ACTIVATION_EVENT = "workspace://activation";

/** Sends one request to the workspace feature. */
export function workspace<K extends WorkspaceRequest["kind"]>(
  request: Extract<WorkspaceRequest, { kind: K }>,
): Promise<WorkspaceResults[K]> {
  return invoke<WorkspaceResults[K]>("workspace_request", { request });
}
