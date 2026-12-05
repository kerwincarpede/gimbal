import { invoke } from "@tauri-apps/api/core";
import type { RunOutcome } from "../runtime/types";
import type { Activation as WorkspaceActivation } from "../workspace/api";
import type { MenuSettings } from "./menuSettings";
import type { HyperConfig, HyperStatus, LeaderConfig, LeaderStatus, LoadedConfig, MenuItem } from "./types";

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

export interface LeaderResults {
  status: LeaderStatus;
  load: LoadedConfig;
  validate: null;
  saveConfig: { revision: string };
  recordTrigger: null;
  setHyper: HyperStatus;
  menuSettings: MenuSettings;
  setMenuSettings: MenuSettings;
  run: RunOutcome | WorkspaceActivation;
  open: null;
  dismiss: null;
  reveal: null;
  activate: null;
}

export const ACTIVATE_EVENT = "leader://activate";

export const TRIGGER_STATUS_EVENT = "leader://trigger-status";

export const MENU_SETTINGS_EVENT = "leader://menu-settings";

export const ERROR_EVENT = "leader://error";

export function leader<K extends LeaderRequest["kind"]>(
  request: Extract<LeaderRequest, { kind: K }>,
): Promise<LeaderResults[K]> {
  return invoke<LeaderResults[K]>("leader_request", { request });
}
