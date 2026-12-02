import { invoke } from "@tauri-apps/api/core";
import type { WorkspaceDisplay } from "../workspace/api";

/** Mirrors `ActionTrigger` in manager/desk_config.rs. */
export type ActionTrigger = "enter" | "leave";

/** Mirrors `WorkspaceAction` in manager/desk_config.rs. */
export type WorkspaceAction =
  | { command: string }
  | { bench: string }
  | { app: string; label?: string | null }
  | { url: string };

/** Mirrors `ActionResult` in manager/actions.rs. */
export interface ActionResult {
  ok: boolean;
  message: string;
  atMs: number;
}

/** Mirrors the editor's Workspace description in manager/editor.rs. */
export interface NamedWorkspace {
  name: string;
  color: string | null;
  display: string;
  computerDisplay: string | null;
  enter: WorkspaceAction[];
  leave: WorkspaceAction[];
  keys: { chord: string; scope: "direct" | "service"; command: string }[];
  benches: { name: string; landing: boolean; placements: number }[];
  commands: string[];
}

/** Mirrors the live Workspace snapshot in manager/desks.rs. */
export interface WorkspaceState {
  name: string;
  displayId: string | null;
  fallback: boolean;
  active: boolean;
  focused: boolean;
  members: number;
  parked: number;
}

/** Mirrors the manager status in manager/mod.rs. */
export interface ManagementStatus {
  ownership: "unsupported" | "disabled" | "permissionRequired" | "conflict" | "workspaceRecipe" | "manager";
  enabled?: boolean;
  paused?: boolean;
  permission?: boolean | null;
  conflict?: string | null;
  recoveryError?: string | null;
  tiledWindows?: number;
  workspaceMode?: "focus" | "isolated" | "recoveryPending";
  displays: (WorkspaceDisplay & { builtIn?: boolean })[];
  workspaces?: WorkspaceState[];
  actionResults?: Record<string, { enter: (ActionResult | null)[]; leave: (ActionResult | null)[] }>;
}

/** Mirrors the editor snapshot in manager/editor.rs. */
export interface WorkspaceSnapshot {
  folder: string;
  revision: string;
  /** Why a file a Workspace edit saves to opened from its last good copy. */
  problem: string | null;
  /** Why Nimble undid or set aside an unfinished Workspace edit. */
  notice: string | null;
  /** The earlier built-in Workspaces are in use: saved to tiling.toml, or kept in memory until they can be. */
  upgraded: boolean;
  /** Why the earlier built-in Workspaces could not be saved yet. */
  upgradeError: string | null;
  /** The saved Bench names a Bench action can switch to. */
  benches: string[];
  workspaces: NamedWorkspace[];
  status: ManagementStatus;
}

/** Mirrors `Edit` in manager/editor.rs. */
export type WorkspaceEdit =
  | { kind: "create"; name: string; color: string | null; display: string; position: number }
  | { kind: "rename"; name: string; target: string }
  | { kind: "remove"; name: string; target: string | null }
  | { kind: "reorder"; name: string; position: number }
  | { kind: "color"; name: string; color: string | null }
  | { kind: "preferred"; name: string; display: string }
  | { kind: "override"; name: string; display: string | null }
  | { kind: "addAction"; name: string; trigger: ActionTrigger; action: WorkspaceAction }
  | { kind: "reorderAction"; name: string; trigger: ActionTrigger; from: number; to: number }
  | { kind: "removeAction"; name: string; trigger: ActionTrigger; index: number };

/** Mirrors `Management` in manager/editor.rs. */
export type Management = "enable" | "disable" | "pause" | "resume" | "recover" | "retryRelease" | { switch: string };

/** Mirrors `Request` in manager/editor.rs. */
export type LiveWorkspaceRequest =
  | { kind: "load" }
  | { kind: "status" }
  | { kind: "edit"; folder: string; basedOn: string; edit: WorkspaceEdit }
  | { kind: "manage"; action: Management };

export type LiveWorkspaceResults = {
  load: WorkspaceSnapshot;
  status: ManagementStatus;
  edit: WorkspaceSnapshot;
  manage: WorkspaceSnapshot;
};

export function liveWorkspaces<R extends LiveWorkspaceRequest>(request: R): Promise<LiveWorkspaceResults[R["kind"]]> {
  return invoke("live_workspace_request", { request });
}
