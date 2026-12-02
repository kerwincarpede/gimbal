import { invoke } from "@tauri-apps/api/core";
import type { WorkspaceDisplay } from "../workspace/api";

/** Mirrors the editor's Workspace description in manager/editor.rs. */
export interface NamedWorkspace {
  name: string;
  color: string | null;
  display: string;
  computerDisplay: string | null;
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
}

export interface WorkspaceSnapshot {
  folder: string;
  revision: string;
  problem: string | null;
  upgraded: boolean;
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
  | { kind: "override"; name: string; display: string | null };

/** Mirrors `Management` in manager/editor.rs. */
export type Management = "enable" | "disable" | "pause" | "resume" | "recover" | { switch: string };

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
