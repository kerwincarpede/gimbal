import type { ManagementStatus, NamedWorkspace } from "../api";
import { displayState, plateStyle } from "../presentation";
import type { Selection } from "../selection";
import { attention, type Attention } from "./attention";
import type { NotConnected } from "./remembered";

export default function DesktopSummary({ status, rows, away, macos, onSelect, onCreate }: {
  status: ManagementStatus;
  macos: boolean;
  rows: NamedWorkspace[];
  away: NotConnected[];
  onSelect: (selection: Selection) => void;
  onCreate: () => void;
}) {
  const states = rows.map((row, index) => ({ row, index, state: displayState(row, status) }));
  const issues = attention(status, rows, away);
  const go = (issue: Attention) => {
    if (issue.kind === "keys") onSelect({ kind: "setup", page: "keys" });
    else if (issue.kind === "events") onSelect({ kind: "setup", page: "events" });
    else if (issue.kind === "away") onSelect({ kind: "display", display: issue.display });
    else if (issue.kind === "name") {
      const found = states.find(({ row }) => row.name === issue.workspace);
      if (found) onSelect({ kind: "workspace", workspace: found.row.name, index: found.index });
    }
  };
  const management = status.ownership !== "manager" ? "Window management is off."
    : status.paused ? "Window management is paused. Windows stay where they are." : null;
  return (
    <>
      <section className="ws-card" aria-labelledby="ws-desktop-now">
        <h3 id="ws-desktop-now">Now</h3>
        {management && <p className="ws-muted">{management}</p>}
        <ul className="ws-now">
          {status.displays.map((display) => {
            const here = states.filter(({ state }) => (state.state?.displayId ?? status.displays.find((screen) => screen.name === state.label)?.id) === display.id);
            const showing = here.find(({ state }) => state.state?.active || state.state?.focused);
            const windows = showing?.state.state?.members ?? 0;
            return (
              <li key={display.id}>
                <button type="button" className="ws-now-display" onClick={() => onSelect({ kind: "display", display: display.id })}>
                  <strong>{display.name}</strong>
                  <small>{here.length} {here.length === 1 ? "Workspace" : "Workspaces"}{display.primary ? " · Main" : ""}</small>
                </button>
                {showing && <button type="button" className="map-part map-chip" onClick={() => onSelect({ kind: "workspace", workspace: showing.row.name, index: showing.index })}>
                  <span className="ws-plate small" style={plateStyle(showing.row.color, showing.index)} aria-hidden="true">{showing.index + 1}</span>
                  {showing.row.name}{showing.state.state?.focused ? " · Focused" : " · Showing"} · {windows} {windows === 1 ? "window" : "windows"}
                </button>}
              </li>
            );
          })}
        </ul>
      </section>
      {issues.length > 0 && <section className="ws-card" aria-labelledby="ws-desktop-attention">
        <h3 id="ws-desktop-attention">Worth a look</h3>
        <ul className="ws-links">
          {issues.map((issue) => <li key={issue.text}>
            <button type="button" className="ws-link" onClick={() => go(issue)}>{issue.text}</button>
          </li>)}
        </ul>
      </section>}
      <section className="ws-card" aria-labelledby="ws-desktop-map">
        <h3 id="ws-desktop-map">On the map</h3>
        <ul className="ws-links">
          <li>Select a display's frame for its Workspaces, layout and bar.</li>
          {macos && <li>Select the bar, a number or a reading to change that part.</li>}
          <li>Select the highlighted window for the focus highlight, or another window for the layout.</li>
          <li>Drag a Workspace under another display to move it there.</li>
        </ul>
      </section>
      <section className="ws-card">
        <p>Changes save to tiling.toml in your Nimble folder.</p>
        <button type="button" className="btn ink" onClick={onCreate}>New Workspace</button>
      </section>
    </>
  );
}
