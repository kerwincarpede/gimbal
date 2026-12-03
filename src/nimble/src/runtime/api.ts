import { invoke } from "@tauri-apps/api/core";
import type { BackgroundStatus, ConfigFile, ConfigSnapshot, TextError, PermissionName, Permissions, Platform } from "./types";

/**
 * Mirrors `RuntimeRequest` in src-tauri/src/runtime/mod.rs. Add a variant on
 * both sides for a new operation; the one `runtime_request` command carries
 * them all.
 */
export type RuntimeRequest =
  | { kind: "platform" }
  | { kind: "load" }
  | { kind: "saveNamespace"; namespace: string; value: unknown; basedOn: string }
  | { kind: "revision" }
  | { kind: "chooseFolder" }
  | { kind: "import"; basedOn: string }
  | { kind: "importFolder"; basedOn: string }
  | { kind: "export" }
  | { kind: "files" }
  | { kind: "openFile"; file: string }
  | { kind: "renameBenchFile"; basedOn: string }
  | { kind: "computer" }
  | { kind: "renameComputer"; name: string }
  | { kind: "setting"; key: string }
  | { kind: "setSetting"; key: string; value: unknown }
  | { kind: "setOverride"; key: string; value: unknown }
  | { kind: "readFile"; file: string }
  | { kind: "checkFile"; file: string; text: string }
  | { kind: "saveFile"; file: string; text: string; basedOn: string }
  | { kind: "startAtLogin" }
  | { kind: "setStartAtLogin"; enabled: boolean }
  | { kind: "resumeWindowManagementAtLogin" }
  | { kind: "setResumeWindowManagementAtLogin"; enabled: boolean }
  | { kind: "quit" }
  | { kind: "background" }
  | { kind: "pickFolder" }
  | { kind: "revealFolder" }
  | { kind: "revealLogsFolder" }
  | { kind: "firstRun" }
  | { kind: "permissions" }
  | { kind: "openPermission"; which: PermissionName };

/** What each runtime request returns. */
export interface RuntimeResults {
  platform: Platform;
  load: ConfigSnapshot;
  saveNamespace: { revision: string };
  revision: string;
  chooseFolder: ConfigSnapshot | null;
  import: ConfigSnapshot | null;
  importFolder: ConfigSnapshot | null;
  export: boolean;
  files: ConfigFile[];
  openFile: null;
  renameBenchFile: { revision: string };
  computer: string;
  renameComputer: string;
  setting: unknown;
  setSetting: { revision: string };
  setOverride: { revision: string };
  readFile: { text: string; revision: string };
  checkFile: TextError[];
  saveFile: { saved: boolean; revision?: string; errors: TextError[] };
  startAtLogin: boolean;
  setStartAtLogin: boolean;
  resumeWindowManagementAtLogin: boolean;
  setResumeWindowManagementAtLogin: boolean;
  quit: null;
  background: BackgroundStatus;
  pickFolder: string | null;
  revealFolder: null;
  revealLogsFolder: null;
  firstRun: boolean;
  permissions: Permissions;
  openPermission: null;
}

/** Announced with `{ revision }` when the configuration is replaced; from `CONFIG_CHANGED_EVENT` in Rust. */
export const CONFIG_CHANGED_EVENT = "runtime://config-changed";

/** Sends one request to the shared runtime. */
export function runtime<K extends RuntimeRequest["kind"]>(
  request: Extract<RuntimeRequest, { kind: K }>,
): Promise<RuntimeResults[K]> {
  return invoke<RuntimeResults[K]>("runtime_request", { request });
}
