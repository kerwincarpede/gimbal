import { useId } from "react";
import type { Displays, Placement, SavedLayout } from "./api";
import { displayLabel } from "./layouts";

export function WorkspacePicker({ label, empty, names, value, onChange }: {
  label: string;
  empty: string;
  names: string[] | null;
  value?: string | null;
  onChange: (value: string | null) => void;
}) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <select id={id} value={value ?? ""} onChange={(event) => onChange(event.target.value || null)}>
        <option value="">{empty}</option>
        {value && !names?.includes(value) && <option value={value}>{value}</option>}
        {names?.map((name) => <option key={name} value={name}>{name}</option>)}
      </select>
      {names === null && <p className="faint small">Workspace names are unavailable. Saved targets are kept.</p>}
      {value && names && !names.includes(value) && <p className="msg bad">Workspace “{value}” is no longer configured.</p>}
    </div>
  );
}

export function PlacementDestination({ placement, label, layout, displays, names, onChange }: {
  placement: Placement;
  label?: string;
  layout: SavedLayout;
  displays: Displays | null;
  names: string[] | null;
  onChange: (patch: Partial<Placement>) => void;
}) {
  const id = useId();
  const live = displays?.platform === layout.platform ? displays.displays : [];
  const disconnected = displays?.platform === layout.platform && !live.some(({ id }) => id === placement.displayId);
  return (
    <div className="destination-fields">
      <WorkspacePicker label={label ? `${label} workspace` : "Workspace"} empty="No workspace" names={names} value={placement.desk} onChange={(desk) => onChange({ desk })} />
      <div className="field">
        <label htmlFor={id}>{label ? `${label} display` : "Display"}</label>
        <select id={id} value={placement.displayId} onChange={(event) => onChange({ displayId: event.target.value })}>
          {layout.displays.map((displayId) => <option key={displayId} value={displayId}>{displayLabel(displayId, layout, live)}</option>)}
        </select>
        {disconnected && <p className="msg bad">Display “{displayLabel(placement.displayId, layout, live)}” is disconnected.</p>}
      </div>
    </div>
  );
}
