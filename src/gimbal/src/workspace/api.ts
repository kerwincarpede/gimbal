import { invoke } from "@tauri-apps/api/core";
import type { Action } from "../runtime/types";

/** Mirrors `Profile` in src-tauri/src/workspace/profiles.rs. */
export interface Profile {
  id: string;
  name: string;
  items: Action[];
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

/** Mirrors `ActivationState` in src-tauri/src/workspace/activation.rs. */
export type ActivationState = "running" | "cancelling" | "finished" | "cancelled";

/** Mirrors `ItemResult` in src-tauri/src/workspace/activation.rs. */
export type ItemResult =
  | { state: "pending" | "running" | "cancelled" | "handedOff" | "reused" | "alreadyRequested" | "completed" | "unavailable" }
  | { state: "failed"; reason: string };

/** Mirrors `ItemProgress` in src-tauri/src/workspace/activation.rs. */
export interface ItemProgress {
  id: string;
  label: string;
  result: ItemResult;
}

/** Mirrors `Activation` in src-tauri/src/workspace/activation.rs. */
export interface Activation {
  id: number;
  profileName: string;
  state: ActivationState;
  items: ItemProgress[];
}

/** Mirrors `WorkspaceRequest` in src-tauri/src/workspace/mod.rs. */
export type WorkspaceRequest =
  | { kind: "status" }
  | { kind: "load" }
  | { kind: "activate"; profileId: string; folder: string; basedOn: string }
  | { kind: "activation" }
  | { kind: "cancel"; id: number }
  | { kind: "save"; config: WorkspaceConfig; folder: string; basedOn: string };

/** What each workspace request returns. */
export interface WorkspaceResults {
  status: { profiles: boolean };
  load: WorkspaceSnapshot;
  activate: Activation;
  activation: Activation | null;
  cancel: Activation | null;
  save: WorkspaceSnapshot;
}

/** Sends one request to the workspace feature. */
export function workspace<K extends WorkspaceRequest["kind"]>(
  request: Extract<WorkspaceRequest, { kind: K }>,
): Promise<WorkspaceResults[K]> {
  return invoke<WorkspaceResults[K]>("workspace_request", { request });
}
