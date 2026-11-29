import { invoke } from "@tauri-apps/api/core";
import type { RunOutcome } from "../runtime/types";
import type { LeaderStatus, MenuItem } from "./types";

/** Mirrors `LeaderRequest` in src-tauri/src/leader/mod.rs. */
export type LeaderRequest =
  | { kind: "status" }
  | { kind: "validate"; items: MenuItem[] }
  | { kind: "setShortcut"; shortcut: string | null }
  | { kind: "run"; keys: string[] }
  | { kind: "dismiss" }
  | { kind: "activate" };

/** What each leader request returns. */
export interface LeaderResults {
  status: LeaderStatus;
  validate: null;
  setShortcut: null;
  run: RunOutcome;
  dismiss: null;
  activate: null;
}

/** The event the overlay listens for, from `ACTIVATE_EVENT` in Rust. */
export const ACTIVATE_EVENT = "leader://activate";

/** The event carrying an action's failure, from `ERROR_EVENT` in Rust. */
export const ERROR_EVENT = "leader://error";

/** Sends one request to the leader feature. */
export function leader<K extends LeaderRequest["kind"]>(
  request: Extract<LeaderRequest, { kind: K }>,
): Promise<LeaderResults[K]> {
  return invoke<LeaderResults[K]>("leader_request", { request });
}
