import { forget, remember, remembered } from "../../leader/storage";
import type { NamedWorkspace } from "../api";
import { switchDigit } from "../keyBindings";
import type { Selection } from "../selection";
import type { TilingSettings } from "../tiling";

const HIDDEN_KEY = "nimble.workspaces.guideHidden";
export const FOCUS_KEY = "nimble.workspaces.guideFocus";

export function guideHidden() {
  return remembered(HIDDEN_KEY) === "true";
}

export function setGuideHidden(hidden: boolean) {
  if (hidden) remember(HIDDEN_KEY, "true");
  else forget(HIDDEN_KEY);
}

export interface GuideStep { title: string; done: boolean; open: Selection | "create" }

export function guideSteps(rows: NamedWorkspace[], tiling: TilingSettings | null, macos: boolean, barOn: boolean): GuideStep[] {
  const first = rows[0];
  const steps: GuideStep[] = [
    { title: "Make a Workspace", done: rows.length > 0, open: "create" },
    ...(macos ? [{ title: "Give it keys", done: rows.some((row) => !!switchDigit(tiling, row.name)), open: { kind: "setup", page: "keys" } as Selection }] : []),
    { title: "Choose its display", done: rows.some((row) => !!row.display), open: first ? { kind: "workspace", workspace: first.name, index: 0 } : "create" },
    ...(macos ? [{ title: "Show the bar", done: barOn, open: { kind: "bar", display: null } as Selection }] : []),
    { title: "Pick a focus highlight", done: remembered(FOCUS_KEY) === "true", open: { kind: "focus" } },
  ];
  return steps;
}
