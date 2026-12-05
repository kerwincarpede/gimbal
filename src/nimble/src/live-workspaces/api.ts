import { invoke } from "@tauri-apps/api/core";
import { runtime } from "../runtime/api";
import type { PendingExclusionRelease, WorkspaceDisplay } from "../workspace/api";
import type { TilingSettings } from "./tiling";

export type ActionTrigger = "enter" | "leave";

export type WorkspaceAction =
  | { command: string }
  | { bench: string }
  | { app: string; label?: string | null }
  | { url: string };

export interface ActionResult {
  ok: boolean;
  message: string;
  atMs: number;
}

export type WorkspaceLayout = "tiles" | "accordion";

export interface KnownDisplay {
  id: string;
  name: string;
}

export interface NamedWorkspace {
  name: string;
  color: string | null;
  layout?: WorkspaceLayout | null;
  /** The display on this computer, by stable ID or name; empty for the main display. */
  display: string;
  enter: WorkspaceAction[];
  leave: WorkspaceAction[];
  keys: { chord: string; scope: "direct" | "service"; command: string }[];
  benches: { name: string; landing: boolean; placements: number }[];
  commands: string[];
}

export interface WorkspaceState {
  name: string;
  displayId: string | null;
  fallback: boolean;
  active: boolean;
  focused: boolean;
  members: number;
  parked: number;
  apps?: string[];
}

export interface HookResult {
  at: number;
  ok: boolean;
  code: number | null;
  message: string | null;
}

export type HookName = "workspaceChanged" | "focusChanged";

export interface ManagementStatus {
  ownership: "unsupported" | "disabled" | "permissionRequired" | "conflict" | "workspaceRecipe" | "manager";
  enabled?: boolean;
  paused?: boolean;
  permission?: boolean | null;
  conflict?: string | null;
  recoveryError?: string | null;
  tiledWindows?: number;
  workspaceMode?: "focus" | "isolated" | "recoveryPending";
  workspaceFallbackReason?: string | null;
  shortcutError?: string | null;
  keyActionError?: string | null;
  tilingError?: string | null;
  workspaceError?: string | null;
  loginManagementReason?: string;
  hooks?: Partial<Record<HookName, HookResult>>;
  pendingExclusionReleases?: PendingExclusionRelease[];
  displays: (WorkspaceDisplay & { builtIn?: boolean; availableArea?: WorkspaceDisplay["workArea"]; systemBottomInset?: number })[];
  workspaces?: WorkspaceState[];
  knownDisplays?: KnownDisplay[];
  actionResults?: Record<string, { enter: (ActionResult | null)[]; leave: (ActionResult | null)[] }>;
}

export interface WorkspaceSnapshot {
  folder: string;
  revision: string;
  problem: string | null;
  notice: string | null;
  upgraded: boolean;
  upgradeError: string | null;
  benches: string[];
  workspaces: NamedWorkspace[];
  overlay: string;
  tiling: TilingSettings | null;
  leaderKeys: { name: string; key: string }[];
  status: ManagementStatus;
}

export type WorkspaceEdit =
  | { kind: "create"; name: string; color: string | null; display: string; position: number }
  | { kind: "rename"; name: string; target: string }
  | { kind: "remove"; name: string; target: string | null }
  | { kind: "reorder"; name: string; position: number }
  | { kind: "color"; name: string; color: string | null }
  | { kind: "layout"; name: string; layout: WorkspaceLayout | null }
  | { kind: "display"; name: string; display: string }
  | { kind: "addAction"; name: string; trigger: ActionTrigger; action: WorkspaceAction }
  | { kind: "reorderAction"; name: string; trigger: ActionTrigger; from: number; to: number }
  | { kind: "removeAction"; name: string; trigger: ActionTrigger; index: number }
  | { kind: "overlay"; app: string };

export type Management =
  | "enable"
  | "disable"
  | "pause"
  | "resume"
  | "recover"
  | "retryRelease"
  | "restore"
  | { switch: string }
  | { forgetDisplay: string }
  | { rememberDisplays: KnownDisplay[] };

export type LiveWorkspaceRequest =
  | { kind: "load" }
  | { kind: "status" }
  | { kind: "edit"; folder: string; basedOn: string; edit: WorkspaceEdit }
  | { kind: "manage"; action: Management }
  | { kind: "runHook"; hook: HookName; saved: boolean }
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

export function saveTiling(value: TilingSettings, basedOn: string): Promise<{ revision: string }> {
  return runtime({ kind: "saveNamespace", namespace: "tiling", value, basedOn });
}
