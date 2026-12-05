import type { ReactNode } from "react";
import type { ManagementStatus, NamedWorkspace } from "../api";
import { displayState, plateStyle } from "../presentation";
import { BAR_PART_NAMES, guidance, type Selection } from "../selection";
import { LAYOUT_CHOICES, setDisplayLayout, type TilingSettings } from "../tiling";
import { displayLayout } from "./layout";
import { BarControls, DisplayBarControls, FocusControls, NumbersControls, ReadingControls } from "./BarFocusPanes";
import DesktopSummary from "./DesktopSummary";
import DisplayGaps from "./DisplayGaps";
import { NotConnectedPane } from "./NotConnected";
import { ChoiceCards } from "../SetupControls";
import type { NotConnected } from "./remembered";

export function PaneHeader({ title, selection, saveStatus, guide = guidance(selection) }: { title: string; selection: Selection; saveStatus?: ReactNode; guide?: string }) {
  return (
    <header className="ws-pane-head">
      <h2>{title}</h2>
      <p className="ws-guide">{guide}</p>
      {saveStatus}
    </header>
  );
}

export interface MapPaneProps {
  selection: Exclude<Selection, { kind: "workspace" } | { kind: "setup" }>;
  status: ManagementStatus;
  rows: NamedWorkspace[];
  tiling: TilingSettings | null;
  macos: boolean;
  saveStatus: ReactNode;
  onSelect: (selection: Selection) => void;
  onCreate: (prefill?: { display?: string }) => void;
  barOn?: boolean;
  onBarChanged?: () => void;
  /** Saves tiling.toml; absent while saving is unavailable. */
  saveTiling?: (update: (settings: TilingSettings) => TilingSettings) => void;
  away?: NotConnected[];
  onForget?: (display: NotConnected) => void;
}

export default function MapPane({ selection, status, rows, tiling, macos, saveStatus, onSelect, onCreate, barOn = true, onBarChanged = () => {}, saveTiling, away = [], onForget }: MapPaneProps) {
  const display = "display" in selection ? status.displays.find((screen) => screen.id === selection.display) : undefined;
  const name = display?.name ?? "every display";
  switch (selection.kind) {
    case "desktop":
    case "guide":
      return <>
        <PaneHeader title={selection.kind === "guide" ? "Set up your Workspaces" : "Your desktop"} selection={selection} />
        <DesktopSummary status={status} rows={rows} away={away} macos={macos} onSelect={onSelect} onCreate={() => onCreate()} />
      </>;
    case "display": {
      const unplugged = !display && away.find((entry) => entry.id === selection.display);
      if (unplugged) {
        const main = status.displays.find((screen) => screen.primary) ?? status.displays[0];
        return <>
          <PaneHeader title={unplugged.name} selection={selection} saveStatus={saveStatus}
            guide="Not connected. Nimble keeps these settings until you plug it in again or forget it." />
          <NotConnectedPane display={unplugged} mainName={main?.name ?? "the main display"} onForget={onForget && (() => onForget(unplugged))} />
        </>;
      }
      const own = rows.map((row, index) => ({ row, index, state: displayState(row, status) }))
        .filter(({ state }) => (state.state?.displayId ?? status.displays.find((screen) => screen.name === state.label)?.id) === selection.display);
      const { layout, own: ownLayout } = displayLayout(tiling, display, status.displays);
      return <>
        <PaneHeader title={display?.name ?? "Display"} selection={selection} saveStatus={saveStatus} />
        <section className="ws-card">
          <h3>Workspaces on {name}</h3>
          {!own.length && <p className="ws-muted">No Workspaces on this display.</p>}
          <ul className="map-shelf ws-pane-shelf" aria-label={`Workspaces on ${name}`}>
            {own.map(({ row, index }) => <li key={row.name}>
              <button type="button" className="map-part map-chip" onClick={() => onSelect({ kind: "workspace", workspace: row.name, index })}>
                <span className="ws-plate small" style={plateStyle(row.color, index)} aria-hidden="true">{index + 1}</span>{row.name}
              </button>
            </li>)}
            <li><button type="button" className="map-part map-chip map-add" onClick={() => onCreate({ display: selection.display })}>+ New Workspace</button></li>
          </ul>
        </section>
        <section className="ws-card" aria-labelledby="ws-display-layout">
          <h3 id="ws-display-layout">Layout</h3>
          <label className="ws-field"><span>Layout on {name}</span>
            <select value={ownLayout ? layout : ""} disabled={!display || !saveTiling}
              onChange={(event) => display && saveTiling?.((settings) => setDisplayLayout(settings, display, status.displays, (event.currentTarget.value || null) as "tiles" | "accordion" | null))}>
              <option value="">Default · {(tiling?.layout ?? "tiles") === "accordion" ? "Accordion" : "Tiles"}</option>
              <option value="tiles">Tiles</option>
              <option value="accordion">Accordion</option>
            </select>
          </label>
          <p className="ws-muted">A Workspace with its own layout keeps it on every display. Select the windows on the map for gaps.</p>
        </section>
        {macos && (barOn
          ? <DisplayBarControls displayId={selection.display} onChanged={onBarChanged} />
          : <BarControls barOn={false} onChanged={onBarChanged} place={name} />)}
      </>;
    }
    case "bar":
    case "barPart":
      return <>
        <PaneHeader title={selection.kind === "bar" ? "Workspace bar" : BAR_PART_NAMES[selection.part]} selection={selection}
          saveStatus={selection.kind === "barPart" && selection.part === "numbers" ? undefined : saveStatus} />
        {selection.kind === "bar" && <BarControls barOn={barOn} onChanged={onBarChanged} place={name} displayId={selection.display} />}
        {selection.kind === "barPart" && selection.part === "numbers" && <NumbersControls onChanged={onBarChanged} />}
        {selection.kind === "barPart" && selection.part !== "numbers" && selection.display
          && <ReadingControls key={`${selection.display} ${selection.part}`} part={selection.part} displayId={selection.display} place={name} onChanged={onBarChanged} />}
      </>;
    case "focus":
      return <>
        <PaneHeader title="Focus highlight" selection={selection} />
        <FocusControls />
      </>;
    case "layout": {
      const { layout, own } = displayLayout(tiling, display, status.displays);
      const choose = (value: "tiles" | "accordion" | null) => display && saveTiling?.((settings) => setDisplayLayout(settings, display, status.displays, value));
      return <>
        <PaneHeader title={`Layout on ${display?.name ?? "this display"}`} selection={selection} saveStatus={saveStatus} />
        <section className="ws-card ws-layout-choice">
          <h3>Layout</h3>
          <ChoiceCards label={`Layout on ${display?.name ?? "this display"}`} value={layout} options={LAYOUT_CHOICES}
            disabled={!display || !saveTiling} onChange={choose} />
          <p className="ws-muted">{own ? "This display has its own layout." : "Uses the default from Layout and spacing."}</p>
          {own && <button type="button" className="btn" disabled={!saveTiling} onClick={() => choose(null)}>Use the default</button>}
        </section>
        {display && <DisplayGaps display={display} displays={status.displays} tiling={tiling} saveTiling={saveTiling} />}
      </>;
    }
  }
}
