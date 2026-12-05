import { invoke } from "@tauri-apps/api/core";
import type { StoredPreset } from "./preset";

export type BarLayout = "capsules" | "centre-wing" | "full" | "rail-left" | "rail-right" | "notch-tab";

export interface BarWidgetSetting {
  id: string;
  enabled: boolean;
}

export interface BarDisplay {
  id: string;
  notchWidth: number;
  notchHeight: number;
  notchOffset: number;
  layout: BarLayout;
  wingLimit?: number;
  narrow: boolean;
  widgets: BarWidgetSetting[];
  preset?: StoredPreset;
  windowSides?: BarWindowSides;
}

export interface BarWindowSides {
  left: number;
  right: number;
}

export interface BarWorkspace {
  name: string;
  displayId: string | null;
  focused: boolean;
  showing: boolean;
  windows: number;
  position?: number;
}

export interface BarWorkspaces {
  managing: boolean;
  rows: BarWorkspace[];
}

export interface BarFrontApp {
  pid: number;
  name: string;
  bundleId: string | null;
  icon: string | null;
}

export interface BarState {
  revision: number;
  display: BarDisplay;
  workspaces: BarWorkspaces;
  frontApp: BarFrontApp | null;
  panel: BarPanel | null;
  wing?: WingPresentation;
}

export interface WingPresentation {
  id: number;
  appeared: boolean;
}

export type BarPanelId = "overview" | "cpu" | "memory" | "aiUsage" | "battery" | "volume" | "clock";

export interface BarPanel {
  id: BarPanelId;
  session: number;
  width: number;
  height: number;
  inset: number;
  lastStart: number;
  overview: BarOverview | null;
}

export interface BarOverview {
  displays: BarOverviewDisplay[];
}

export interface BarOverviewDisplay {
  id: string | null;
  name: string;
  workspaces: BarOverviewWorkspace[];
}

export interface BarOverviewWorkspace {
  name: string;
  showing: boolean;
  windows: number;
  chord: string | null;
  tiles: BarOverviewTile[];
}

export interface BarOverviewTile {
  id: number;
  app: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export function barPanelOpen(id: BarPanelId, hover = false): Promise<void> {
  return invoke("bar_panel_open", hover ? { id, hover } : { id });
}

export const BAR_POINTER_LEFT_EVENT = "bar://pointer-left";

export function barPanelClose(): Promise<void> {
  return invoke("bar_panel_close");
}

export function barPanelFit(session: number, height: number): Promise<void> {
  return invoke("bar_panel_fit", { session, height });
}

export const BAR_STATE_EVENT = "bar://state-changed";

export const BAR_WING_FOLD_EVENT = "bar://wing-fold";

export function barWingUpdate(presentation: number, width?: number): Promise<void> {
  return invoke("bar_wing_update", { presentation, width });
}

export const BAR_FOCUS_EVENT = "bar://focus";

export type BarFocusStart = "first" | "last";

export const BAR_PARKED_EVENT = "bar://parked";

export const BAR_RESIGNED_EVENT = "bar://resigned";

export function barRelease(): Promise<void> {
  return invoke("bar_release");
}

export function barFocusPass(forward: boolean): Promise<boolean> {
  return invoke("bar_focus_pass", { forward });
}

export function barState(): Promise<BarState> {
  return invoke("bar_state");
}

export function barClose(): Promise<void> {
  return invoke("bar_close");
}

export const BAR_OPEN_WORKSPACES_EVENT = "bar://open-workspaces";

export function barOpenWorkspaces(): Promise<void> {
  return invoke("bar_open_workspaces");
}

export const BAR_OPEN_PAGE_EVENT = "bar://open-bar-page";

export function barOpenPage(): Promise<void> {
  return invoke("bar_open_page");
}

export interface BarSettingsStatus {
  enabled: boolean;
  menuBarAutoHide: boolean;
  displays: BarDisplayStatus[];
  /** Displays that aren't connected but still have saved bar settings. */
  kept?: string[];
  preset?: string;
  presets?: BarPresetEntry[];
}

export interface BarPresetEntry {
  name: string;
  readOnly: boolean;
  values: StoredPreset;
}

export interface BarPresetChange {
  select?: string;
  save?: { name: string; values: StoredPreset };
  rename?: { from: string; to: string };
  delete?: string;
}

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
  /** Deletes one display's bar settings. */
  forget?: string;
}

export function barSettings(request: BarSettingsRequest = {}): Promise<BarSettingsStatus> {
  return invoke("bar_settings", { ...request });
}
