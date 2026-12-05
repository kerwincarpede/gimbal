import { invoke } from "@tauri-apps/api/core";
import type { BackgroundStatus, ConfigFile, ConfigSnapshot, PermissionName, Permissions, Platform } from "./types";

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
  | { kind: "vscode" }
  | { kind: "openFolderInVsCode" }
  | { kind: "renameBenchFile"; basedOn: string }
  | { kind: "setting"; key: string }
  | { kind: "setSetting"; key: string; value: unknown }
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
  vscode: boolean;
  openFolderInVsCode: null;
  renameBenchFile: { revision: string };
  setting: unknown;
  setSetting: { revision: string };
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

export const CONFIG_CHANGED_EVENT = "runtime://config-changed";

export function runtime<K extends RuntimeRequest["kind"]>(
  request: Extract<RuntimeRequest, { kind: K }>,
): Promise<RuntimeResults[K]> {
  return invoke<RuntimeResults[K]>("runtime_request", { request });
}
