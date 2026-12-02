import { Icon } from "../app/icons";
import { AppTile } from "../runtime/TargetFields";
import type { OpenWindows } from "./api";
import { captureAssignmentProblem } from "./layouts";

/** Shared opt-in selection for new and existing benches. */
export default function CaptureWindows({ open, chosen, onChoose, assignments, onAssignments }: {
  open: OpenWindows;
  chosen: Set<string>;
  onChoose: (chosen: Set<string>) => void;
  assignments: boolean;
  onAssignments: (enabled: boolean) => void;
}) {
  return (
    <>
      <label className="row">
        <input type="checkbox" checked={assignments} onChange={(event) => onAssignments(event.target.checked)} />
        Capture workspace and order
      </label>
      <p className="sub">Only ticked windows are saved. Workspace and order capture reads the macOS manager without moving or managing any window. Skipped assignments keep their saved workspace, if any.</p>
      <ul className="cap-list" aria-label="Open now">
        {!open.windows.length && <li className="faint">No windows are open.</li>}
        {open.windows.map((window) => {
          const on = chosen.has(window.id);
          const problem = assignments ? captureAssignmentProblem(window, open.windows) : null;
          const display = open.displays.find(({ id }) => id === window.displayId)?.name;
          return (
            <li key={window.id}>
              <button type="button" className="cap-row" role="checkbox" aria-checked={on} onClick={() => {
                const next = new Set(chosen);
                if (!next.delete(window.id)) next.add(window.id);
                onChoose(next);
              }}>
                <span className="cbx"><Icon name="check" /></span>
                <AppTile name={window.appName} size={26} />
                <span style={{ minWidth: 0 }}>
                  <b>{window.appName}</b>
                  <small>{[window.title, display].filter(Boolean).join(" · ")}</small>
                  {assignments && <small className={`cap-assignment ${problem ? "warn" : "ok"}`}>{problem ?? (window.assignment?.state === "managed" ? `${window.assignment.desk} · position ${window.assignment.order + 1}` : "")}</small>}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </>
  );
}
