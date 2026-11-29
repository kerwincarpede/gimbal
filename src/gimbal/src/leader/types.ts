import type { Action } from "../runtime/types";

/** Mirrors `HelpMode` in src-tauri/src/leader/model.rs. */
export type HelpMode = "delayed" | "always" | "never";

/** Mirrors `WorkspaceMode` in src-tauri/src/leader/model.rs. */
export type WorkspaceMode = "activate" | "restore";

/** Mirrors `MenuItem` in src-tauri/src/leader/model.rs. */
export type MenuItem =
  | { type: "action"; key: string; action: Action }
  | { type: "workspace"; key: string; label: string; profileId: string; mode: WorkspaceMode }
  | { type: "submenu"; key: string; label: string; items: MenuItem[] };

/** Mirrors `TriggerMode` in src-tauri/src/leader/model.rs. */
export type TriggerMode = "shortcut" | "tap" | "hold";

/** Mirrors `LeaderTrigger` in src-tauri/src/leader/model.rs. */
export interface LeaderTrigger {
  key: string;
  mode: TriggerMode;
  path: string[];
  holdMs: number;
}

export const DEFAULT_HOLD_MS = 300;

/** Mirrors `LeaderConfig` in src-tauri/src/leader/model.rs. */
export interface LeaderConfig {
  triggers: LeaderTrigger[];
  helpMode: HelpMode;
  helpDelayMs: number;
  items: MenuItem[];
}

/** Mirrors `Activation` in src-tauri/src/leader/mod.rs. */
export interface Activation {
  config: Omit<LeaderConfig, "triggers"> & { triggers?: LeaderTrigger[] };
  revision: string;
  path: string[];
}

/** Mirrors `PortalStatus` in src-tauri/src/leader/portal.rs. */
export type PortalStatus = { state: "notUsed" } | { state: "pending" } | { state: "bound" } | { state: "unavailable"; reason: string };

/** Mirrors `LeaderStatus` in src-tauri/src/leader/mod.rs. */
export interface LeaderStatus {
  defaultTrigger?: LeaderTrigger | null;
  error: string | null;
  suggestions: string[];
  nativeInput: boolean;
  nativeError?: string | null;
  portal: PortalStatus;
}

/** A new user's configuration: no shortcut, help after two seconds. */
export function defaultLeaderConfig(): LeaderConfig {
  return { triggers: [], helpMode: "delayed", helpDelayMs: 2000, items: [] };
}
