import { useId, type ReactNode } from "react";
import { keyLabel } from "../app/keys";
import Menu from "../app/Menu";
import { hereName, useHost } from "../app/platform";
import type { ManagementStatus, NamedWorkspace, WorkspaceEdit, WorkspaceState } from "./api";
import WorkspaceActions from "./WorkspaceActions";

import { displayState, matchDisplay, plateStyle, PLATES, type Displays } from "./presentation";

export function ColourPicker({ color, onChange, disabled }: {
  color: string | null;
  onChange: (color: string | null) => void;
  disabled?: boolean;
}) {
  const custom = color && !PLATES.some(([, value]) => value === color.toLowerCase());
  return (
    <fieldset className="ws-colours" disabled={disabled}>
      <legend>Colour</legend>
      <button type="button" className="ws-plate auto" aria-label="Auto" aria-pressed={color === null} onClick={() => onChange(null)}>A</button>
      {PLATES.map(([name, value], index) => (
        <button key={name} type="button" className="ws-plate" style={plateStyle(value, index)} aria-label={name} aria-pressed={color?.toLowerCase() === value} onClick={() => onChange(value)} />
      ))}
      {custom && <span className="ws-custom"><span className="ws-plate" style={plateStyle(color, 0)} />{color}</span>}
    </fieldset>
  );
}

export function WorkspaceStatus({ row, status }: { row: NamedWorkspace; status: ManagementStatus }) {
  const { state, fallback, label } = displayState(row, status);
  if (state?.focused) return <><span className="ws-state" aria-hidden="true">●</span> Focused · {label}</>;
  if (state?.active) return <><span className="ws-state" aria-hidden="true">□</span> Active · {label}</>;
  if (fallback) return <><span aria-hidden="true">↪</span> Waiting · on {label} when selected</>;
  return <>{label}</>;
}

export function DisplayPicker({ label, value, displays, automatic, onChange, disabled, local = false }: {
  label: string;
  value: string;
  displays: Displays;
  automatic: string;
  onChange: (display: string) => void;
  disabled?: boolean;
  local?: boolean;
}) {
  const defaultOption = <option value="">{automatic}</option>;
  const matched = matchDisplay(value, displays);
  const preference = (display: Displays[number]) => {
    if (matched === display) return value;
    if (display.builtIn) return "built-in";
    if (!local && displays.filter((candidate) => candidate.name.toLowerCase() === display.name.toLowerCase()).length === 1) return display.name;
    return display.id;
  };
  return (
    <label className="ws-field">
      <span>{label}</span>
      <select value={value} disabled={disabled} onChange={(event) => onChange(event.currentTarget.value)}>
        {defaultOption}
        {value && !matched && <option value={value}>{value} · Not connected</option>}
        {displays.map((display) => (
          <option key={display.id} value={preference(display)}>
            {display.name}{display.primary ? " · Main" : ""}
          </option>
        ))}
      </select>
    </label>
  );
}

export function WorkspaceLinks({ row, state, includeActionCount = false }: { row: NamedWorkspace; state?: WorkspaceState; includeActionCount?: boolean }) {
  const { platform } = useHost();
  const here = hereName(platform);
  const actionsCount = row.enter.length + row.leave.length;
  return (
    <ul className="ws-links">
      {row.keys.map((key) => <li key={`${key.scope} ${key.chord}`}><kbd className="kc xs">{keyLabel(key.chord, platform)}</kbd> {key.scope === "service" ? "Service" : "Direct"} · {key.command}</li>)}
      {row.benches.map((bench, index) => <li key={index}>Bench <strong>{bench.name}</strong>{bench.landing ? " · Lands here" : ""}{bench.placements ? ` · ${bench.placements} placements` : ""}</li>)}
      {row.computerDisplay && <li>Display on {here} · {row.computerDisplay}</li>}
      {includeActionCount && actionsCount > 0 && <li>{actionsCount} {actionsCount === 1 ? "Workspace action" : "Workspace actions"}</li>}
      {!!state?.members && <li>{state.members} {state.members === 1 ? "window" : "windows"}{state.parked > 0 ? ` · ${state.parked} parked` : ""}</li>}
    </ul>
  );
}

export default function WorkspaceInspector({ row, index, total, status, benches, saveStatus, editBlockedReason, edit, rename, remove, switchTo }: {
  row: NamedWorkspace;
  index: number;
  total: number;
  status: ManagementStatus;
  benches: string[];
  saveStatus: ReactNode;
  editBlockedReason?: string;
  edit: (edit: WorkspaceEdit) => void;
  rename: () => void;
  remove: () => void;
  switchTo: () => void;
}) {
  const { platform } = useHost();
  const { state, fallback, label, wanted } = displayState(row, status);
  const switchReasonId = useId();
  const disabled = !!editBlockedReason;
  let switchReason = editBlockedReason;
  if (state?.focused) switchReason = "This Workspace is already focused.";
  else if (status.paused) switchReason = "Resume window management to switch.";
  else if (status.workspaceMode === "recoveryPending") switchReason = "Bring your windows back before switching.";
  return (
    <>
      <header className="ws-inspector-head">
        <span className="ws-plate large" style={plateStyle(row.color, index)}>{index + 1}</span>
        <div>
          <h2><button type="button" className="ws-title-button" aria-label={`Rename ${row.name}`} disabled={disabled} onClick={rename}>{row.name}</button></h2>
          {saveStatus}
          <div className="ws-muted">Workspace {index + 1} of {total}{state?.focused ? " · Focused" : state?.active ? " · Active" : ""}</div>
        </div>
        <div className="ws-actions">
          {status.ownership === "manager" && <div className="ws-action">
            <button type="button" className="btn" disabled={!!switchReason} aria-describedby={switchReason ? switchReasonId : undefined} onClick={switchTo}>Switch to</button>
            {switchReason && <small className="ws-muted" id={switchReasonId}>{switchReason}</small>}
          </div>}
          <Menu label={`More actions for ${row.name}`} align="end" items={[
            { label: "Rename", disabled, onSelect: rename },
            { label: "Move up", disabled: disabled || index === 0, onSelect: () => edit({ kind: "reorder", name: row.name, position: index - 1 }) },
            { label: "Move down", disabled: disabled || index === total - 1, onSelect: () => edit({ kind: "reorder", name: row.name, position: index + 1 }) },
            { label: "Remove…", disabled, danger: true, separatorBefore: true, onSelect: remove },
          ]}>More</Menu>
        </div>
      </header>
      <section className="ws-card">
        <h3>Display</h3>
        <DisplayPicker label="Preferred display" value={row.display} displays={status.displays} automatic="Main display" disabled={disabled}
          onChange={(display) => edit({ kind: "preferred", name: row.name, display })} />
        <p className="ws-muted">Shared with your other computers</p>
        <DisplayPicker label={`On ${hereName(platform)}`} value={row.computerDisplay ?? ""} displays={status.displays} automatic="Same as preferred" local
          disabled={disabled} onChange={(display) => edit({ kind: "override", name: row.name, display: display || null })} />
        {row.computerDisplay && <button type="button" className="btn" disabled={disabled} onClick={() => edit({ kind: "override", name: row.name, display: null })}>Clear this display override</button>}
        <div className="ws-field">
          <span>{state?.active ? "Showing on" : "Display when selected"}</span>
          <strong>{label}</strong>
          {fallback && <small>{wanted} is disconnected. This Workspace falls back to {label}.</small>}
        </div>
      </section>
      <section className="ws-card">
        <ColourPicker color={row.color} disabled={disabled} onChange={(color) => edit({ kind: "color", name: row.name, color })} />
      </section>
      <WorkspaceActions row={row} status={status} benches={benches} disabled={disabled} edit={edit} />
      <section className="ws-card">
        <h3>Keys and links</h3>
        <WorkspaceLinks row={row} />
        {row.commands.length > 0 && <ul className="ws-links">{row.commands.map((command) => <li key={command}>{command} · Edit by hand</li>)}</ul>}
        {!row.keys.length && !row.benches.length && !row.commands.length && !row.computerDisplay && <p className="ws-muted">No keys or links yet</p>}
      </section>
    </>
  );
}
