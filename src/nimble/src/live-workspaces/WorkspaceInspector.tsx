import { useId, type ReactNode } from "react";
import { keyLabel } from "../app/keys";
import { DIGITS, describe } from "./keyBindings";
import Menu from "../app/Menu";
import { useHost } from "../app/platform";
import type { ManagementStatus, NamedWorkspace, WorkspaceEdit, WorkspaceLayout, WorkspaceState } from "./api";
import { Segmented } from "../app/controls";
import WorkspaceActions from "./WorkspaceActions";

import { displayState, matchDisplay, plateStyle, PLATES, type Displays } from "./presentation";

export function ColourPicker({ color, onChange, disabled, index }: {
  color: string | null;
  onChange: (color: string | null) => void;
  disabled?: boolean;
  index?: number;
}) {
  const custom = color && !PLATES.some(([, value]) => value === color.toLowerCase());
  const auto = index === undefined ? null : { name: PLATES[index % PLATES.length][0], style: plateStyle(null, index) };
  return (
    <fieldset className="ws-colours" disabled={disabled}>
      <legend>Colour</legend>
      <button type="button" className="ws-plate auto" aria-label="Auto" aria-pressed={color === null} onClick={() => onChange(null)}
        title={auto ? `Auto: ${auto.name}` : undefined} style={auto ? { boxShadow: `inset 0 -5px 0 ${String(auto.style.background)}` } : undefined}>A</button>
      {PLATES.map(([name, value], index) => (
        <button key={name} type="button" className="ws-plate" style={plateStyle(value, index)} aria-label={name} aria-pressed={color?.toLowerCase() === value} onClick={() => onChange(value)} />
      ))}
      {custom && <span className="ws-custom"><span className="ws-plate" style={plateStyle(color, 0)} />{color}</span>}
      {auto && color === null && <small className="ws-muted ws-auto-note">Auto picks {auto.name} from its place in the list.</small>}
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

function keyMeaning(key: NamedWorkspace["keys"][number]): string {
  const meaning = describe(key.command);
  return `${meaning[0].toUpperCase()}${meaning.slice(1)}${key.scope === "service" ? " in service mode" : ""}`;
}

export function WorkspaceLinks({ row, state, includeActionCount = false }: { row: NamedWorkspace; state?: WorkspaceState; includeActionCount?: boolean }) {
  const { platform } = useHost();
  const actionsCount = row.enter.length + row.leave.length;
  return (
    <ul className="ws-links">
      {row.keys.map((key) => <li key={`${key.scope} ${key.chord}`}><kbd className="kc xs">{keyLabel(key.chord, platform)}</kbd> {keyMeaning(key)}</li>)}
      {row.benches.map((bench, index) => <li key={index}>Bench <strong>{bench.name}</strong>{bench.landing ? " · Lands here" : ""}{bench.placements ? ` · ${bench.placements} placements` : ""}</li>)}
      {includeActionCount && actionsCount > 0 && <li>{actionsCount} {actionsCount === 1 ? "Workspace action" : "Workspace actions"}</li>}
      {!!state?.members && <li>{state.members} {state.members === 1 ? "window" : "windows"}{state.parked > 0 ? ` · ${state.parked} parked` : ""}</li>}
    </ul>
  );
}

export interface DigitChoice {
  value: string | null;
  free: string[];
  onChange: (digit: string | null) => void;
}

export default function WorkspaceInspector({ row, index, total, status, benches, saveStatus, editBlockedReason, edit, rename, remove, switchTo, keyDigit, displayLayout = "tiles" }: {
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
  keyDigit?: DigitChoice;
  displayLayout?: WorkspaceLayout;
}) {
  const { state, fallback, label, wanted } = displayState(row, status);
  const switchReasonId = useId();
  const disabled = !!editBlockedReason;
  let switchReason = editBlockedReason;
  if (state?.focused) switchReason = "This Workspace is already focused.";
  else if (status.paused) switchReason = "Resume window management to switch.";
  else if (status.workspaceMode === "recoveryPending") switchReason = "Bring your windows back before switching.";
  return (
    <>
      <header className="ws-inspector-head ws-workspace-head">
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
          <Menu label={`More actions for ${row.name}`} items={[
            { label: "Rename", disabled, onSelect: rename },
            { label: "Move up", disabled: disabled || index === 0, onSelect: () => edit({ kind: "reorder", name: row.name, position: index - 1 }) },
            { label: "Move down", disabled: disabled || index === total - 1, onSelect: () => edit({ kind: "reorder", name: row.name, position: index + 1 }) },
            { label: "Remove…", disabled, danger: true, separatorBefore: true, onSelect: remove },
          ]}>More</Menu>
        </div>
      </header>
      <section className="ws-card">
        <h3>Display</h3>
        <DisplayPicker label="Preferred display" value={row.display} displays={status.displays} automatic="Main display" local disabled={disabled}
          onChange={(display) => edit({ kind: "display", name: row.name, display })} />
        <div className="ws-field">
          <span>Shows on</span>
          <strong>{label}</strong>
          {fallback && <small>{wanted} is disconnected. This Workspace falls back to {label}.</small>}
        </div>
      </section>
      <section className="ws-card" aria-labelledby={`${switchReasonId}-layout`}>
        <h3 id={`${switchReasonId}-layout`}>Layout</h3>
        <Segmented<"default" | WorkspaceLayout> label={`Layout for ${row.name}`} size="sm" value={row.layout ?? "default"}
          onChange={(layout) => edit({ kind: "layout", name: row.name, layout: layout === "default" ? null : layout })}
          options={[
            { value: "default", label: `Display default · ${displayLayout === "accordion" ? "Accordion" : "Tiles"}`, disabled: disabled ? editBlockedReason : undefined },
            { value: "tiles", label: "Tiles", disabled: disabled ? editBlockedReason : undefined },
            { value: "accordion", label: "Accordion", disabled: disabled ? editBlockedReason : undefined },
          ]} />
        <p className="ws-muted">{row.layout ? `${row.name} uses ${row.layout === "accordion" ? "Accordion" : "Tiles"} on every display.` : `${row.name} follows its display's layout.`}</p>
      </section>
      <section className="ws-card">
        <ColourPicker color={row.color} index={index} disabled={disabled} onChange={(color) => edit({ kind: "color", name: row.name, color })} />
      </section>
      <WorkspaceActions row={row} status={status} benches={benches} disabled={disabled} edit={edit} />
      <section className="ws-card">
        <h3>Keys and links</h3>
        {keyDigit && <label className="ws-field"><span>Keys</span>
          <select value={keyDigit.value ?? ""} disabled={disabled} onChange={(event) => keyDigit.onChange(event.currentTarget.value || null)}>
            <option value="">No number keys</option>
            {DIGITS.filter((digit) => digit === keyDigit.value || keyDigit.free.includes(digit)).map((digit) => (
              <option key={digit} value={digit}>⌥{digit} switches · ⌥⇧{digit} sends the window</option>
            ))}
          </select>
        </label>}
        <WorkspaceLinks row={row} />
        {row.commands.length > 0 && <ul className="ws-links">{row.commands.map((command) => <li key={command}>{command} · Edit by hand</li>)}</ul>}
        {!row.keys.length && !row.benches.length && !row.commands.length && <p className="ws-muted">No keys or links yet</p>}
      </section>
    </>
  );
}
