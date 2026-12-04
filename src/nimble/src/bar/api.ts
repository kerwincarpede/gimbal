import { invoke } from "@tauri-apps/api/core";

/** The four layouts a display can choose. */
export type BarLayout = "wings" | "full" | "rail-left" | "rail-right";

/** A widget's place in a display's order and whether it shows. Mirrors `WidgetSetting` in src-tauri/src/bar/settings.rs. */
export interface BarWidgetSetting {
  id: string;
  enabled: boolean;
}

/** Mirrors `Display` in src-tauri/src/bar/mod.rs. Geometry is in AppKit points. */
export interface BarDisplay {
  id: string;
  notchWidth: number;
  notchHeight: number;
  notchOffset: number;
  layout: BarLayout;
  /** Below about 1,500 points wide. */
  narrow: boolean;
  widgets: BarWidgetSetting[];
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
  panel: BarPanel | null;
}

/** Mirrors `PanelId` in src-tauri/src/bar/panels.rs. */
export type BarPanelId = "overview" | "system" | "apple";

/** Mirrors `OpenPanel` in src-tauri/src/bar/panels.rs. Sizes are in AppKit points. */
export interface BarPanel {
  id: BarPanelId;
  session: number;
  width: number;
  height: number;
  inset: number;
  lastStart: number;
  overview: BarOverview | null;
}

/** Mirrors `Overview` in src-tauri/src/bar/overview.rs. */
export interface BarOverview {
  displays: BarOverviewDisplay[];
}

/** Mirrors `OverviewDisplay` in src-tauri/src/bar/overview.rs. */
export interface BarOverviewDisplay {
  id: string | null;
  name: string;
  workspaces: BarOverviewWorkspace[];
}

/** Mirrors `OverviewWorkspace` in src-tauri/src/bar/overview.rs. */
export interface BarOverviewWorkspace {
  name: string;
  showing: boolean;
  windows: number;
  chord: string | null;
  tiles: BarOverviewTile[];
}

/** Mirrors `Tile` in src-tauri/src/bar/overview.rs. Coordinates are fractions of the display. */
export interface BarOverviewTile {
  id: number;
  app: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export function barPanelOpen(id: BarPanelId): Promise<void> {
  return invoke("bar_panel_open", { id });
}

export function barPanelClose(): Promise<void> {
  return invoke("bar_panel_close");
}

/** Sent to the display's webview when its layout or Workspaces change. */
export const BAR_STATE_EVENT = "bar://state-changed";

/** Sent to this display's bar when `bar-focus` gives it the keyboard. */
export const BAR_FOCUS_EVENT = "bar://focus";

/** Sent to this display's bar when its panel lost the keyboard to another app. */
export const BAR_RESIGNED_EVENT = "bar://resigned";

/** Gives the keyboard back to the app in front. */
export function barRelease(): Promise<void> {
  return invoke("bar_release");
}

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

/** Tells Nimble's main window to open Settings after the Apple menu asked for it. */
export const BAR_OPEN_SETTINGS_EVENT = "bar://open-settings";

/** Opens the main window on the Workspaces page. */
export function barOpenWorkspaces(): Promise<void> {
  return invoke("bar_open_workspaces");
}

/** Mirrors `Status` in src-tauri/src/bar/settings.rs. */
export interface BarSettingsStatus {
  enabled: boolean;
  menuBarAutoHide: boolean;
  displays: BarDisplayStatus[];
}

/** A connected display and its saved choices. `auto` means the display's default layout. */
export interface BarDisplayStatus {
  id: string;
  name: string;
  notched: boolean;
  layout: BarLayout | "auto";
  widgets: BarWidgetSetting[];
}

export interface BarSettingsRequest {
  enabled?: boolean;
  openMenuBarSettings?: boolean;
  display?: { id: string; layout?: BarLayout | "auto"; widgets?: BarWidgetSetting[] };
}

/** Reads or saves the opt-in and can open the macOS menu bar preferences. */
export function barSettings(request: BarSettingsRequest = {}): Promise<BarSettingsStatus> {
  return invoke("bar_settings", { ...request });
}
