import { invoke } from "@tauri-apps/api/core";

/** Mirrors `Display` in src-tauri/src/bar/mod.rs. Geometry is in AppKit points. */
export interface BarDisplay {
  id: string;
  notchWidth: number;
  notchHeight: number;
  notchOffset: number;
}

/** Mirrors `Workspace` in src-tauri/src/bar/mod.rs. */
export interface BarWorkspace {
  name: string;
  displayId: string | null;
  focused: boolean;
  showing: boolean;
  windows: number;
}

/** Mirrors `Workspaces` in src-tauri/src/bar/mod.rs. */
export interface BarWorkspaces {
  managing: boolean;
  rows: BarWorkspace[];
}

/** Mirrors `Snapshot` in src-tauri/src/bar/mod.rs. */
export interface BarState {
  revision: number;
  display: BarDisplay;
  workspaces: BarWorkspaces;
}

/** Sent to the display's webview when its layout or Workspaces change. */
export const BAR_STATE_EVENT = "bar://state-changed";

/** Gets the initial state of this display's bar. */
export function barState(): Promise<BarState> {
  return invoke("bar_state");
}

/** Closes the bar on this display. */
export function barClose(): Promise<void> {
  return invoke("bar_close");
}

/** Tells Nimble's main window to show Workspaces after reopening. */
export const BAR_OPEN_WORKSPACES_EVENT = "bar://open-workspaces";

/** Opens the main window on the Workspaces page. */
export function barOpenWorkspaces(): Promise<void> {
  return invoke("bar_open_workspaces");
}

/** Mirrors `Status` in src-tauri/src/bar/settings.rs. */
export interface BarSettingsStatus {
  enabled: boolean;
  menuBarAutoHide: boolean;
}

export interface BarSettingsRequest {
  enabled?: boolean;
  openMenuBarSettings?: boolean;
}

/** Reads or saves the opt-in and can open the macOS menu bar preferences. */
export function barSettings(request: BarSettingsRequest = {}): Promise<BarSettingsStatus> {
  return invoke("bar_settings", { ...request });
}
