import type { ReactNode } from "react";
import { forget, remember, remembered } from "../../leader/storage";
import type { NamedWorkspace } from "../api";
import { PaneHeader } from "./Panes";
import { switchDigit } from "./KeysStrip";
import type { Selection } from "../selection";
import type { TilingSettings } from "../tiling";

const HIDDEN_KEY = "nimble.workspaces.guideHidden";
const FOCUS_KEY = "nimble.workspaces.guideFocus";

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

/** The first-run guide, shown in the right pane until it's finished or hidden with Not now. */
export default function Guide({ steps, onOpen, onCreate, onHide, canCreate = true, footer }: {
  steps: GuideStep[];
  canCreate?: boolean;
  footer?: ReactNode;
  onOpen: (selection: Selection) => void;
  onCreate: () => void;
  onHide: () => void;
}) {
  const done = steps.filter((step) => step.done).length;
  return (
    <>
      <PaneHeader title="Set up your Workspaces" selection={{ kind: "guide" }} />
      <p className="ws-muted">Setup {done} of {steps.length}</p>
      {!steps[0].done && <button type="button" className="btn ink" disabled={!canCreate} onClick={onCreate}>New Workspace</button>}
      <ol className="ws-guide-steps">
        {steps.map((step) => (
          <li key={step.title} data-done={step.done}>
            <button type="button" className="ws-link" disabled={step.open === "create" && !canCreate} onClick={() => {
              if (step.title === "Pick a focus highlight") remember(FOCUS_KEY, "true");
              if (step.open === "create") onCreate();
              else onOpen(step.open);
            }}>{step.done ? "✓ " : ""}{step.title}</button>
          </li>
        ))}
      </ol>
      <button type="button" className="btn" onClick={onHide}>Not now</button>
      {footer}
    </>
  );
}
