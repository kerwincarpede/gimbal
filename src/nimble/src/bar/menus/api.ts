import { invoke } from "@tauri-apps/api/core";

/** An Apple menu item that macOS or Nimble runs. Mirrors `AppleAction` in src-tauri/src/bar/menus/mod.rs. */
export type AppleAction =
  | "aboutThisMac"
  | "systemSettings"
  | "appStore"
  | "forceQuit"
  | "sleep"
  | "restart"
  | "shutDown"
  | "lockScreen"
  | "logOut"
  | "nimbleSettings"
  | "recoverWindows";

/** Everything the Apple menu panel can run: its actions, and revealing the native menu bar. */
export type AppleItem = AppleAction | "showMenuBar";

/** The Mac model and macOS version in the panel's header. Mirrors `Header` in src-tauri/src/bar/menus/macos.rs. */
export interface AppleHeader {
  model: string;
  version: string;
}

/** Mirrors `MenusRequest` in src-tauri/src/bar/menus/mod.rs. */
export type MenusRequest =
  | { kind: "appleHeader" }
  | { kind: "apple"; action: AppleAction }
  | { kind: "showMenuBar" };

export type MenusResults = {
  appleHeader: AppleHeader;
  apple: null;
  showMenuBar: null;
};

/** Runs a menu request for this display's bar. */
export function menus<R extends MenusRequest>(request: R): Promise<MenusResults[R["kind"]]> {
  return invoke("menus", { request });
}

/** The request that runs an item. */
export function appleRequest(item: AppleItem): MenusRequest {
  return item === "showMenuBar" ? { kind: "showMenuBar" } : { kind: "apple", action: item };
}
