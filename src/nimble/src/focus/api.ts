import { invoke } from "@tauri-apps/api/core";
import type { HighlightState, HighlightSupport } from "./highlight";

export type HighlightRequest = { kind: "support" } | { kind: "state" };

export interface HighlightResults {
  support: HighlightSupport;
  state: HighlightState;
}

export const HIGHLIGHT_STATE_EVENT = "highlight://state";

export function highlight<K extends HighlightRequest["kind"]>(request: Extract<HighlightRequest, { kind: K }>): Promise<HighlightResults[K]> {
  return invoke<HighlightResults[K]>("highlight_request", { request });
}
