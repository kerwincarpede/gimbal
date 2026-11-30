import { invoke } from "@tauri-apps/api/core";
import type { RunOutcome } from "../runtime/types";
import type { Activation as WorkspaceActivation } from "../workspace/api";
import type { HyperStatus, LeaderConfig, LeaderStatus, LoadedConfig, MenuItem } from "./types";

/** Mirrors `LeaderRequest` in src-tauri/src/leader/mod.rs. */
export type LeaderRequest =
  | { kind: "status" }
  | { kind: "load" }
  | { kind: "validate"; items: MenuItem[] }
  | { kind: "saveConfig"; config: LeaderConfig; basedOn: string }
  | { kind: "recordTrigger"; enabled: boolean }
  | { kind: "setHyper"; enabled: boolean }
  | { kind: "run"; leaderId: string; keys: string[]; revision?: string }
  | { kind: "open"; leaderId: string }
  | { kind: "dismiss" }
  | { kind: "activate" };

/** What each leader request returns. */
export interface LeaderResults {
  status: LeaderStatus;
  load: LoadedConfig;
  validate: null;
  saveConfig: { revision: string };
  recordTrigger: null;
  setHyper: HyperStatus;
  /** A portable action's outcome, or a workspace item's reserved progress. */
  run: RunOutcome | WorkspaceActivation;
  open: null;
  dismiss: null;
  activate: null;
}

/** The event the overlay listens for, from `ACTIVATE_EVENT` in Rust. */
export const ACTIVATE_EVENT = "leader://activate";

/** Availability or registration has changed. */
export const TRIGGER_STATUS_EVENT = "leader://trigger-status";

/** The event carrying an action's failure, from `ERROR_EVENT` in Rust. */
export const ERROR_EVENT = "leader://error";

/** Sends one request to the leader feature. */
export function leader<K extends LeaderRequest["kind"]>(
  request: Extract<LeaderRequest, { kind: K }>,
): Promise<LeaderResults[K]> {
  return invoke<LeaderResults[K]>("leader_request", { request });
}
