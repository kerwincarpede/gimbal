import { invoke } from "@tauri-apps/api/core";

/** Mirrors `WorkspaceRequest` in src-tauri/src/workspace/mod.rs. */
export type WorkspaceRequest = { kind: "status" };

/** What each workspace request returns. */
export interface WorkspaceResults {
  status: { profiles: boolean };
}

/** Sends one request to the workspace feature. */
export function workspace<K extends WorkspaceRequest["kind"]>(
  request: Extract<WorkspaceRequest, { kind: K }>,
): Promise<WorkspaceResults[K]> {
  return invoke<WorkspaceResults[K]>("workspace_request", { request });
}
