import { useState } from "react";
import Dialog from "../../app/Dialog";
import type { Selection } from "../selection";
import type { NotConnected } from "./remembered";

export function NotConnectedRow({ displays, selection, onSelect }: {
  displays: NotConnected[];
  selection: Selection;
  onSelect: (selection: Selection) => void;
}) {
  if (!displays.length) return null;
  return (
    <section className="map-away" aria-label="Not connected">
      <h3>Not connected · settings kept</h3>
      <ul>
        {displays.map((display) => (
          <li key={display.id}>
            <button type="button" className="map-away-display" aria-pressed={selection.kind === "display" && selection.display === display.id}
              onClick={() => onSelect({ kind: "display", display: display.id })}>
              <strong>{display.name}</strong>
              <small>{display.workspaces.length ? `${display.workspaces.length} ${display.workspaces.length === 1 ? "Workspace waits" : "Workspaces wait"}` : "Settings kept"}</small>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

export function NotConnectedPane({ display, mainName, onForget }: {
  display: NotConnected;
  mainName: string;
  onForget?: () => void;
}) {
  const [asking, setAsking] = useState(false);
  const kept = [
    display.layout && "Its own layout",
    display.gaps && "Its own gaps",
    display.bar && "Its bar layout and readings",
    display.workspaces.length > 0 && `${display.workspaces.join(", ")} ${display.workspaces.length === 1 ? "waits" : "wait"} on ${mainName}`,
  ].filter(Boolean) as string[];
  return (
    <>
      <section className="ws-card">
        <h3>Kept for this display</h3>
        <ul className="ws-links">{kept.map((line) => <li key={line}>{line}</li>)}</ul>
        <p className="ws-muted">Plug it in and these come back.</p>
        <button type="button" className="btn" disabled={!onForget} onClick={() => setAsking(true)}>Forget…</button>
      </section>
      {asking && onForget && <Dialog title={`Forget ${display.name}?`} onClose={() => setAsking(false)} footer={<>
        <button type="button" className="btn" onClick={() => setAsking(false)}>Cancel</button>
        <button type="button" className="btn danger" onClick={() => { setAsking(false); onForget(); }}>Forget</button>
      </>}>
        <p>Nimble deletes its layout, gaps and bar settings.{display.workspaces.length ? ` Its Workspaces move to ${mainName}.` : ""}</p>
      </Dialog>}
    </>
  );
}
