import type { Action } from "../runtime/types";

/** Mirrors `HelpMode` in src-tauri/src/leader/model.rs. */
export type HelpMode = "delayed" | "always" | "never";

/** Mirrors `MenuItem` in src-tauri/src/leader/model.rs. */
export type MenuItem =
  | { type: "action"; key: string; action: Action }
  | { type: "submenu"; key: string; label: string; items: MenuItem[] };

/** Mirrors `LeaderConfig` in src-tauri/src/leader/model.rs. */
export interface LeaderConfig {
  rootShortcut: string | null;
  helpMode: HelpMode;
  helpDelayMs: number;
  items: MenuItem[];
}

/** Mirrors `PortalStatus` in src-tauri/src/leader/portal.rs. */
export type PortalStatus = { state: "notUsed" } | { state: "bound" } | { state: "unavailable"; reason: string };

/** Mirrors `LeaderStatus` in src-tauri/src/leader/mod.rs. */
export interface LeaderStatus {
  shortcut: string | null;
  error: string | null;
  suggestions: string[];
  nativeInput: boolean;
  portal: PortalStatus;
}

/** A new user's configuration: no shortcut, help after two seconds. */
export function defaultLeaderConfig(): LeaderConfig {
  return { rootShortcut: null, helpMode: "delayed", helpDelayMs: 2000, items: [] };
}
