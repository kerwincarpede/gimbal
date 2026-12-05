import type { ReactNode } from "react";
import { remember } from "../../leader/storage";
import { PaneHeader } from "./Panes";
import type { Selection } from "../selection";
import { FOCUS_KEY, type GuideStep } from "./guideSteps";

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
