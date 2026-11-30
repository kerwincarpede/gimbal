import { invoke } from "@tauri-apps/api/core";
import type { RunOutcome } from "../runtime/types";
import type { Activation as WorkspaceActivation } from "../workspace/api";
import type { MenuSettings } from "./menuSettings";
import type { HyperConfig, HyperStatus, LeaderConfig, LeaderStatus, LoadedConfig, MenuItem } from "./types";

/** Mirrors `LeaderRequest` in src-tauri/src/leader/mod.rs. */
export type LeaderRequest =
  | { kind: "status" }
  | { kind: "load" }
  | { kind: "validate"; items: MenuItem[] }
  | { kind: "saveConfig"; config: LeaderConfig; basedOn: string }
  | { kind: "recordTrigger"; enabled: boolean }
  | ({ kind: "setHyper" } & HyperConfig)
  | { kind: "menuSettings" }
  | { kind: "setMenuSettings"; settings: MenuSettings }
  | { kind: "run"; leaderId: string; keys: string[]; revision?: string }
  | { kind: "open"; leaderId: string }
  | { kind: "dismiss" }
  | { kind: "reveal" }
  | { kind: "activate" };

/** What each leader request returns. */
export interface LeaderResults {
  status: LeaderStatus;
  load: LoadedConfig;
  validate: null;
  saveConfig: { revision: string };
  recordTrigger: null;
  setHyper: HyperStatus;
  menuSettings: MenuSettings;
  /** The settings as saved, brought into range. */
  setMenuSettings: MenuSettings;
  /** A portable action's outcome, or a workspace item's reserved progress. */
  run: RunOutcome | WorkspaceActivation;
  open: null;
  dismiss: null;
  reveal: null;
  activate: null;
}

/** The event the overlay listens for, from `ACTIVATE_EVENT` in Rust. */
export const ACTIVATE_EVENT = "leader://activate";

/** Availability or registration has changed. */
export const TRIGGER_STATUS_EVENT = "leader://trigger-status";

/** The menu settings changed, from `SETTINGS_EVENT` in src-tauri/src/leader/menu.rs. */
export const MENU_SETTINGS_EVENT = "leader://menu-settings";

/** The event carrying an action's failure, from `ERROR_EVENT` in Rust. */
export const ERROR_EVENT = "leader://error";

/** Sends one request to the leader feature. */
export function leader<K extends LeaderRequest["kind"]>(
  request: Extract<LeaderRequest, { kind: K }>,
): Promise<LeaderResults[K]> {
  return invoke<LeaderResults[K]>("leader_request", { request });
}
