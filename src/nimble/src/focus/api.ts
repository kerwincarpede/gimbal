import { invoke } from "@tauri-apps/api/core";
import type { HighlightState, HighlightSupport } from "./highlight";

/** Mirrors `HighlightRequest` in src-tauri/src/highlight/mod.rs. */
export type HighlightRequest = { kind: "support" } | { kind: "state" };

export interface HighlightResults {
  support: HighlightSupport;
  state: HighlightState;
}

/** Sent to each overlay window when the focused window, its mark or a signal changes. */
export const HIGHLIGHT_STATE_EVENT = "highlight://state";

/** Sends one request to the focus highlight. */
export function highlight<K extends HighlightRequest["kind"]>(request: Extract<HighlightRequest, { kind: K }>): Promise<HighlightResults[K]> {
  return invoke<HighlightResults[K]>("highlight_request", { request });
}
