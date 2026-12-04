import { invoke } from "@tauri-apps/api/core";

/** One window of the front app. Mirrors `AppWindow` in src-tauri/src/bar/menus/front_app.rs. */
export interface AppWindow {
  id: number;
  title: string;
  /** The Workspace it belongs to; null while window management is off. */
  workspace: string | null;
  minimized: boolean;
}

/** Another app with windows in the current Workspace. Mirrors `OtherApp` in src-tauri/src/bar/menus/front_app.rs. */
export interface OtherApp {
  bundleId: string;
  name: string;
  windows: number;
  icon: string | null;
}

/** What the front app panel reads while it is open. Mirrors `Detail` in src-tauri/src/bar/menus/front_app.rs. */
export interface FrontAppDetail {
  /** Whether Nimble may read other apps' windows. */
  accessible: boolean;
  windows: AppWindow[];
  others: OtherApp[];
}

/** The requests that act on the front app or the apps around it. */
export type AppRequest =
  | { kind: "hideApp"; pid: number }
  | { kind: "quitApp"; pid: number }
  | { kind: "activateApp"; bundleId: string }
  | { kind: "focusWindow"; pid: number; window: number; workspace: string | null };

/** Mirrors `MenusRequest` in src-tauri/src/bar/menus/mod.rs. */
export type MenusRequest =
  | { kind: "frontApp"; pid: number; workspace: string | null }
  | AppRequest;

export type MenusResults = {
  frontApp: FrontAppDetail;
  hideApp: null;
  quitApp: null;
  activateApp: null;
  focusWindow: null;
};

/** Runs a menu request for this display's bar. */
export function menus<R extends MenusRequest>(request: R): Promise<MenusResults[R["kind"]]> {
  return invoke("menus", { request });
}
