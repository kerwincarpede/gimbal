import type { ReactNode } from "react";
import type { ManagementStatus, NamedWorkspace } from "../api";
import { displayState, plateStyle } from "../presentation";
import { BAR_PART_NAMES, guidance, type Selection } from "../selection";
import { setDisplayLayout, type TilingSettings } from "../tiling";
import { displayLayout } from "./layout";
import { BarControls, FocusControls, ReadingControls } from "./BarFocusPanes";
import { NotConnectedPane } from "./NotConnected";
import type { NotConnected } from "./remembered";

export function PaneHeader({ title, selection, saveStatus }: { title: string; selection: Selection; saveStatus?: ReactNode }) {
  return (
    <header className="ws-pane-head">
      <h2>{title}</h2>
      <p className="ws-guide">{guidance(selection)}</p>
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
        <PaneHeader title={selection.kind === "guide" ? "Set up your Workspaces" : "Your desktop"} selection={selection} saveStatus={saveStatus} />
        <div className="ws-card">
          <p>Changes save to tiling.toml in your Nimble folder.</p>
          <button type="button" className="btn ink" onClick={() => onCreate()}>New Workspace</button>
        </div>
      </>;
    case "display": {
      const unplugged = !display && away.find((entry) => entry.id === selection.display);
      if (unplugged) {
        const main = status.displays.find((screen) => screen.primary) ?? status.displays[0];
        return <>
          <PaneHeader title={`${unplugged.name} · Not connected`} selection={selection} saveStatus={saveStatus} />
          <NotConnectedPane display={unplugged} mainName={main?.name ?? "the main display"} onForget={onForget && (() => onForget(unplugged))} />
        </>;
      }
      const own = rows.map((row, index) => ({ row, index, state: displayState(row, status) }))
        .filter(({ state }) => (state.state?.displayId ?? status.displays.find((screen) => screen.name === state.label)?.id) === selection.display);
      const { layout } = displayLayout(tiling, display, status.displays);
      return <>
        <PaneHeader title={display?.name ?? "Display"} selection={selection} saveStatus={saveStatus} />
        <section className="ws-card">
          <h3>Workspaces</h3>
          {own.length ? <ul className="ws-links">{own.map(({ row, index }) => <li key={row.name}>
            <button type="button" className="ws-link" onClick={() => onSelect({ kind: "workspace", workspace: row.name, index })}>
              <span className="ws-plate small" style={plateStyle(row.color, index)}>{index + 1}</span> {row.name}
            </button>
          </li>)}</ul> : <p className="ws-muted">No Workspaces on this display.</p>}
          <button type="button" className="btn" onClick={() => onCreate({ display: selection.display })}>New here</button>
        </section>
        <section className="ws-card">
          <h3>Layout</h3>
          <p>{layout === "accordion" ? "Accordion" : "Tiles"}</p>
          <button type="button" className="btn" onClick={() => onSelect({ kind: "layout", display: selection.display })}>Change layout</button>
        </section>
        {macos && (barOn
          ? <section className="ws-card"><h3>Workspace bar</h3>
            <button type="button" className="btn" onClick={() => onSelect({ kind: "bar", display: selection.display })}>Bar on this display</button></section>
          : <BarControls barOn={false} onChanged={onBarChanged} place={name} look={false} readings={false} />)}
      </>;
    }
    case "bar":
    case "barPart":
      return <>
        <PaneHeader title={selection.kind === "bar" ? "Workspace bar" : BAR_PART_NAMES[selection.part]} selection={selection} saveStatus={saveStatus} />
        {selection.kind === "barPart" && selection.part !== "numbers" && selection.display
          && <ReadingControls key={`${selection.display} ${selection.part}`} part={selection.part} displayId={selection.display} place={name} onChanged={onBarChanged} />}
        <BarControls barOn={barOn} onChanged={onBarChanged} place={name} toggle={selection.kind === "bar"}
          look={selection.kind === "bar" || selection.part === "numbers"} readings={selection.kind === "bar" || selection.part !== "numbers"} />
      </>;
    case "focus":
      return <>
        <PaneHeader title="Focus highlight" selection={selection} saveStatus={saveStatus} />
        <FocusControls />
      </>;
    case "layout": {
      const { layout, own } = displayLayout(tiling, display, status.displays);
      const choose = (value: "tiles" | "accordion" | null) => display && saveTiling?.((settings) => setDisplayLayout(settings, display, status.displays, value));
      return <>
        <PaneHeader title={`Layout on ${display?.name ?? "this display"}`} selection={selection} saveStatus={saveStatus} />
        <fieldset className="ws-card ws-layout-choice" disabled={!display || !saveTiling}>
          <legend>Layout</legend>
          {([["tiles", "Tiles", "Windows share the display side by side."], ["accordion", "Accordion", "Windows stack, each a little offset."]] as const).map(([value, label, hint]) => (
            <label key={value}><input type="radio" name="ws-display-layout" checked={layout === value} onChange={() => choose(value)} /> <strong>{label}</strong> <small className="ws-muted">{hint}</small></label>
          ))}
          <p className="ws-muted">{own ? "This display has its own layout." : "Uses the default from Layout and spacing."}</p>
          {own && <button type="button" className="btn" onClick={() => choose(null)}>Use the default</button>}
        </fieldset>
        <section className="ws-card">
          <p>Gaps for this display are under Layout and spacing.</p>
          <button type="button" className="btn" onClick={() => onSelect({ kind: "setup", page: "layout" })}>Layout and spacing</button>
        </section>
      </>;
    }
  }
}
