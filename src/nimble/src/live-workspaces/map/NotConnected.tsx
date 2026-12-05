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
              onClick={(event) => { event.stopPropagation(); onSelect({ kind: "display", display: display.id }); }}>
              <strong>{display.name}</strong>
              <small>{display.workspaces.length ? `${display.workspaces.length} ${display.workspaces.length === 1 ? "Workspace waits" : "Workspaces wait"}` : "Settings kept"}</small>
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

function keptParts(display: NotConnected): string[] {
  return [
    display.layout && "its own layout",
    display.gaps && "its own gaps",
    display.bar && "its bar layout and readings",
  ].filter((part): part is string => !!part);
}

function sentence(parts: string[]): string {
  return parts.length < 2 ? parts.join("") : `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;
}

export function NotConnectedPane({ display, mainName, onForget }: {
  display: NotConnected;
  mainName: string;
  onForget?: () => void;
}) {
  const [asking, setAsking] = useState(false);
  const parts = keptParts(display);
  const kept = [
    ...parts.map((part) => part[0].toUpperCase() + part.slice(1)),
    display.workspaces.length > 0 && `${display.workspaces.join(", ")} ${display.workspaces.length === 1 ? "waits" : "wait"} on ${mainName}`,
  ].filter((line): line is string => !!line);
  const moves = display.workspaces.length ? ` ${display.workspaces.join(", ")} ${display.workspaces.length === 1 ? "moves" : "move"} to the main display.` : "";
  return (
    <>
      <section className="ws-card">
        <h3>Kept for this display</h3>
        <ul className="ws-links">{kept.map((line) => <li key={line}>{line}</li>)}</ul>
        <p className="ws-muted">Plug it in and these come back.</p>
        <button type="button" className="btn" disabled={!onForget} onClick={() => setAsking(true)}>Forget…</button>
      </section>
      {asking && onForget && <Dialog title={`Forget ${display.name}?`} className="ws-dialogue" onClose={() => setAsking(false)} footer={<>
        <button type="button" className="btn ghost" onClick={() => setAsking(false)}>Cancel</button>
        <button type="button" className="btn danger" onClick={() => { setAsking(false); onForget(); }}>Forget</button>
      </>}>
        <div className="dlg-body">
          <p>{parts.length ? `Nimble forgets ${sentence(parts)}.` : "Nimble forgets this display."}{moves}</p>
        </div>
      </Dialog>}
    </>
  );
}
