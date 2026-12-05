import { invoke } from "@tauri-apps/api/core";
import type { StoredPreset } from "./preset";

/** The layouts a display can choose. */
export type BarLayout = "capsules" | "centre-wing" | "full" | "rail-left" | "rail-right" | "notch-tab";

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
  /** The maximum centred window width for Centre wing, in AppKit points. */
  wingLimit?: number;
  /** Below about 1,500 points wide. */
  narrow: boolean;
  widgets: BarWidgetSetting[];
  /** The active preset as stored; read it with `presetValues`, which fills gaps from Default. */
  preset?: StoredPreset;
  /** Where tiled windows sit from the display's sides, once the tiler has worked it out. */
  windowSides?: BarWindowSides;
}

/** Mirrors `WindowSides` in src-tauri/src/bar/mod.rs. Points from each side edge. */
export interface BarWindowSides {
  left: number;
  right: number;
}

/** Mirrors `Workspace` in src-tauri/src/bar/mod.rs. */
export interface BarWorkspace {
  name: string;
  displayId: string | null;
  focused: boolean;
  showing: boolean;
  windows: number;
  /** Its place in the configured order, from 1, counted across every display. */
  position?: number;
}

/** Mirrors `Workspaces` in src-tauri/src/bar/mod.rs. */
export interface BarWorkspaces {
  managing: boolean;
  rows: BarWorkspace[];
}

/** The app in front. Mirrors `FrontApp` in src-tauri/src/bar/front_app/mod.rs. */
export interface BarFrontApp {
  pid: number;
  name: string;
  bundleId: string | null;
  /** A small PNG as a data URL. */
  icon: string | null;
}

/** Mirrors `Snapshot` in src-tauri/src/bar/mod.rs. */
export interface BarState {
  revision: number;
  display: BarDisplay;
  workspaces: BarWorkspaces;
  frontApp: BarFrontApp | null;
  panel: BarPanel | null;
  wing?: WingPresentation;
}

/** Mirrors `Presentation` in src-tauri/src/bar/wing.rs. */
export interface WingPresentation {
  id: number;
  appeared: boolean;
}

/** Mirrors `PanelId` in src-tauri/src/bar/panels.rs. */
export type BarPanelId = "overview" | "cpu" | "memory" | "aiUsage" | "battery" | "volume" | "clock";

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

/** Opens a panel. One opened by hovering leaves the keyboard with the app in front. */
export function barPanelOpen(id: BarPanelId, hover = false): Promise<void> {
  return invoke("bar_panel_open", hover ? { id, hover } : { id });
}

/** Sent to a bar whose panel opened on hover once the pointer leaves its window. */
export const BAR_POINTER_LEFT_EVENT = "bar://pointer-left";

export function barPanelClose(): Promise<void> {
  return invoke("bar_panel_close");
}

/**
 * Sizes the open panel's window to its content, in points. AppKit keeps it on
 * the display and ignores a request from a panel that is no longer open.
 */
export function barPanelFit(session: number, height: number): Promise<void> {
  return invoke("bar_panel_fit", { session, height });
}

/** Sent to the display's webview when its layout or Workspaces change. */
export const BAR_STATE_EVENT = "bar://state-changed";

/** Tells a wing to fold before its native window is taken off screen. */
export const BAR_WING_FOLD_EVENT = "bar://wing-fold";

/** Gives AppKit the measured width, or tells it that the fold is complete. */
export function barWingUpdate(presentation: number, width?: number): Promise<void> {
  return invoke("bar_wing_update", { presentation, width });
}

/**
 * Sent to this display's bar when `bar-focus` gives it the keyboard. When the
 * keyboard passes between a rail and its notch tab, the payload says which
 * stop takes focus.
 */
export const BAR_FOCUS_EVENT = "bar://focus";

/** Which stop takes focus when the keyboard passes to this window. */
export type BarFocusStart = "first" | "last";

/** Sent to this display's bar when its panel lost the keyboard to another app. */
/** Sent when a bar window is parked: its page unmounts until the next state. */
export const BAR_PARKED_EVENT = "bar://parked";

export const BAR_RESIGNED_EVENT = "bar://resigned";

/** Gives the keyboard back to the app in front. */
export function barRelease(): Promise<void> {
  return invoke("bar_release");
}

/**
 * Moves the keyboard between a rail and its notch tab, forwards past the last
 * stop or backwards past the first. Resolves whether it moved.
 */
export function barFocusPass(forward: boolean): Promise<boolean> {
  return invoke("bar_focus_pass", { forward });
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

/** Opens the main window on the Workspaces page. */
export function barOpenWorkspaces(): Promise<void> {
  return invoke("bar_open_workspaces");
}

/** Tells Nimble's main window to show the Bar page after reopening. */
export const BAR_OPEN_PAGE_EVENT = "bar://open-bar-page";

/** Opens the main window on the Bar page. */
export function barOpenPage(): Promise<void> {
  return invoke("bar_open_page");
}

/** Mirrors `Status` in src-tauri/src/bar/settings.rs. */
export interface BarSettingsStatus {
  enabled: boolean;
  menuBarAutoHide: boolean;
  displays: BarDisplayStatus[];
  /** The active preset's name. */
  preset?: string;
  /** Default first, then the user's presets. */
  presets?: BarPresetEntry[];
}

/** Mirrors `Entry` in src-tauri/src/bar/preset.rs. */
export interface BarPresetEntry {
  name: string;
  readOnly: boolean;
  values: StoredPreset;
}

/** Mirrors `Change` in src-tauri/src/bar/preset.rs. */
export interface BarPresetChange {
  select?: string;
  save?: { name: string; values: StoredPreset };
  rename?: { from: string; to: string };
  delete?: string;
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
  preset?: BarPresetChange;
}

/** Reads or saves the opt-in and can open the macOS menu bar preferences. */
export function barSettings(request: BarSettingsRequest = {}): Promise<BarSettingsStatus> {
  return invoke("bar_settings", { ...request });
}
