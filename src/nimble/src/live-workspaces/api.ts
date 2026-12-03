import { invoke } from "@tauri-apps/api/core";
import { runtime } from "../runtime/api";
import type { PendingExclusionRelease, WorkspaceDisplay } from "../workspace/api";
import type { TilingSettings } from "./tiling";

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

/** Mirrors `HookResult` in manager/hooks.rs: how a hook's last run ended. */
export interface HookResult {
  /** When the run finished, in milliseconds since 1970. */
  at: number;
  ok: boolean;
  code: number | null;
  message: string | null;
}

/** The `[hooks]` events, as the backend names them. */
export type HookName = "workspaceChanged" | "focusChanged";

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
  /** The mode tiling.toml asks for; `workspaceMode` is the one in effect. */
  workspaceRequestedMode?: "focus" | "isolated";
  /** Why Isolated fell back to Focus only. */
  workspaceFallbackReason?: string | null;
  /** Why a Workspace or window key couldn't be registered. */
  shortcutError?: string | null;
  /** Why the last keyboard action failed. */
  keyActionError?: string | null;
  /** Why the tiling settings or Workspaces couldn't be read. */
  tilingError?: string | null;
  workspaceError?: string | null;
  /** Why management stayed off at the last login. */
  loginManagementReason?: string;
  /** Each hook's last result, by its key in [hooks]. */
  hooks?: Partial<Record<HookName, HookResult>>;
  /** Parked windows of excluded apps that haven't come back into view yet. */
  pendingExclusionReleases?: PendingExclusionRelease[];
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
  /** The switching mode tiling.toml asks for. */
  mode: "focus" | "isolated";
  /** The app that follows focus instead of staying on a Workspace. */
  overlay: string;
  /** The tiling namespace as saved, for the setup screens. */
  tiling: TilingSettings | null;
  /** Leader Cuts that open on a shortcut, whose keys Workspace keys can't take. */
  leaderKeys: { name: string; key: string }[];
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
  | { kind: "removeAction"; name: string; trigger: ActionTrigger; index: number }
  | { kind: "mode"; mode: "focus" | "isolated" }
  | { kind: "overlay"; app: string };

/** Mirrors `Management` in manager/editor.rs. */
export type Management = "enable" | "disable" | "pause" | "resume" | "recover" | "retryRelease" | "restore" | { switch: string };

/** Mirrors `Request` in manager/editor.rs. */
export type LiveWorkspaceRequest =
  | { kind: "load" }
  | { kind: "status" }
  | { kind: "edit"; folder: string; basedOn: string; edit: WorkspaceEdit }
  | { kind: "manage"; action: Management }
  /** `saved`: the command was just saved, so the run that save started counts. */
  | { kind: "runHook"; hook: HookName; saved: boolean }
  /** Releases Nimble's Workspace and window keys for a while, so the Keys screen can record one. */
  | { kind: "recordKeys"; recording: boolean };

export type LiveWorkspaceResults = {
  load: WorkspaceSnapshot;
  status: ManagementStatus;
  edit: WorkspaceSnapshot;
  manage: WorkspaceSnapshot;
  runHook: HookResult;
  recordKeys: null;
};

export function liveWorkspaces<R extends LiveWorkspaceRequest>(request: R): Promise<LiveWorkspaceResults[R["kind"]]> {
  return invoke("live_workspace_request", { request });
}

/**
 * Saves the tiling namespace onto tiling.toml as it was at `basedOn`,
 * keeping the file's spelling, comments and links. Rejects when the file
 * changed since.
 */
export function saveTiling(value: TilingSettings, basedOn: string): Promise<{ revision: string }> {
  return runtime({ kind: "saveNamespace", namespace: "tiling", value, basedOn });
}
