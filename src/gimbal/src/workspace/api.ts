import { invoke } from "@tauri-apps/api/core";
import type { Action, CommandSpec, Platform } from "../runtime/types";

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

/** Mirrors `Profile` in src-tauri/src/workspace/profiles.rs. */
export interface Profile {
  id: string;
  name: string;
  items: Action[];
  layouts?: SavedLayout[];
  waylandCommand?: CommandSpec | null;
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
export type ActivationMode = "activate" | "restore";

/** Mirrors `ActivationState` in src-tauri/src/workspace/activation.rs. */
export type ActivationState = "running" | "cancelling" | "finished" | "cancelled";

/** Mirrors `PlacementResult` in src-tauri/src/workspace/layout/mod.rs. */
export type PlacementResult =
  | { state: "restored"; message: string }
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
  | { state: "pending" | "running" | "cancelled" | "handedOff" | "reused" | "alreadyRequested" | "completed" | "unavailable" }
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
  | { kind: "activate"; profileId: string; folder: string; basedOn: string }
  | { kind: "restore"; profileId: string; folder: string; basedOn: string }
  | { kind: "activation" }
  | { kind: "cancel"; id: number }
  | { kind: "save"; config: WorkspaceConfig; folder: string; basedOn: string };

/** What each workspace request returns. */
export interface WorkspaceResults {
  status: { profiles: boolean };
  load: WorkspaceSnapshot;
  displays: Displays;
  activate: Activation;
  restore: Activation;
  activation: Activation | null;
  cancel: Activation | null;
  save: WorkspaceSnapshot;
}

/** Announced when an activation or layout restore starts or ends, from `ACTIVATION_EVENT` in Rust. */
export const ACTIVATION_EVENT = "workspace://activation";

/** Sends one request to the workspace feature. */
export function workspace<K extends WorkspaceRequest["kind"]>(
  request: Extract<WorkspaceRequest, { kind: K }>,
): Promise<WorkspaceResults[K]> {
  return invoke<WorkspaceResults[K]>("workspace_request", { request });
}
