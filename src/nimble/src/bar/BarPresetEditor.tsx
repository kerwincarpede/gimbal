import { useEffect, useRef, useState } from "react";
import { Segmented, Switch } from "../app/controls";
import type { BarPresetChange, BarPresetEntry } from "./api";
import { DEFAULT_PRESET, DEFAULT_PRESET_NAME, PRESET_SECTIONS, copyName, presetValues, storedPreset, type PresetField, type PresetValues } from "./preset";

/** Shown when the status lists no presets, such as from an older build. */
const FALLBACK: BarPresetEntry[] = [{ name: DEFAULT_PRESET_NAME, readOnly: true, values: storedPreset(DEFAULT_PRESET) }];

/** How long the editor waits after the last change before saving, so the bars follow a dragged slider. */
const SAVE_DELAY = 120;

function formatted(value: number, step: number, unit: string): string {
  const digits = step >= 1 ? 0 : step >= 0.1 ? 1 : step >= 0.01 ? 2 : 3;
  return `${value.toFixed(digits)}${unit ? ` ${unit}` : ""}`;
}

type Edit = <K extends keyof PresetValues>(key: K, value: PresetValues[K]) => void;

function Field({ field, values, disabled, onChange }: {
  field: PresetField;
  values: PresetValues;
  disabled: boolean;
  onChange: Edit;
}) {
  if (field.kind === "slider") {
    const value = values[field.key];
    const id = `bar-preset-${field.key}`;
    return (
      <div className="set-row">
        <div><b><label htmlFor={id}>{field.label}</label></b></div>
        <div className="row-actions bar-preset-slider">
          <input id={id} type="range" min={field.min} max={field.max} step={field.step} value={value} disabled={disabled}
            onChange={(event) => onChange(field.key, Number(event.currentTarget.value))} />
          <output htmlFor={id}>{formatted(value, field.step, field.unit)}</output>
        </div>
      </div>
    );
  }
  if (field.kind === "choice") {
    return (
      <div className="set-row">
        <div><b>{field.label}</b></div>
        <Segmented<string> label={field.label} size="sm" id={`bar-preset-${field.key}`} value={values[field.key]}
          options={disabled ? field.options.map((option) => ({ ...option, disabled: "Duplicate Default to change it." })) : field.options}
          onChange={(next) => onChange(field.key, next as PresetValues[typeof field.key])} />
      </div>
    );
  }
  return (
    <div className="set-row">
      <div><b>{field.label}</b><p>{field.description}</p></div>
      <Switch label={field.label} checked={values[field.key]} disabled={disabled} onChange={(next) => onChange(field.key, next)} />
    </div>
  );
}

/** Picks the active preset and edits the user's own; Default stays read-only. */
export default function BarPresetEditor({ active, presets, disabled, onChange }: {
  active: string;
  presets: BarPresetEntry[];
  disabled: boolean;
  onChange: (change: BarPresetChange) => void;
}) {
  const entries = presets.length ? presets : FALLBACK;
  const current = entries.find((entry) => entry.name === active) ?? entries[0];
  const [draft, setDraft] = useState<PresetValues>(() => presetValues(current.values));
  const [renaming, setRenaming] = useState<string | null>(null);
  const pending = useRef<number | null>(null);
  const names = entries.map((entry) => entry.name);

  // Keyed on the stored values, not the entry object, which each status reload replaces.
  const stored = JSON.stringify(current.values);
  useEffect(() => {
    if (pending.current === null) setDraft(presetValues(JSON.parse(stored) as BarPresetEntry["values"]));
  }, [current.name, stored]);

  useEffect(() => () => {
    if (pending.current !== null) window.clearTimeout(pending.current);
  }, []);

  const edit: Edit = (key, value) => {
    if (current.readOnly) return;
    const next: PresetValues = { ...draft, [key]: value };
    setDraft(next);
    if (pending.current !== null) window.clearTimeout(pending.current);
    pending.current = window.setTimeout(() => {
      pending.current = null;
      onChange({ save: { name: current.name, values: storedPreset(next) } });
    }, SAVE_DELAY);
  };

  const duplicate = () => {
    const name = copyName(current.name, names);
    onChange({ save: { name, values: storedPreset(draft) }, select: name });
  };

  // Enter unmounts the focused input, which then blurs; only the first call renames.
  const renamed = useRef(false);
  const startRename = () => {
    renamed.current = false;
    setRenaming(current.name);
  };
  const rename = () => {
    if (renamed.current) return;
    renamed.current = true;
    const to = renaming?.trim();
    setRenaming(null);
    if (to && to !== current.name) onChange({ rename: { from: current.name, to } });
  };
  const cancelRename = () => {
    renamed.current = true;
    setRenaming(null);
  };

  return (
    <section className="set-group" aria-label="Bar preset">
      <div className="set-row">
        <div>
          <b><label htmlFor="bar-preset">Preset</label></b>
          <p>{current.readOnly ? "Default is read-only. Duplicate it to make your own." : "Changes show on every bar as you make them."}</p>
        </div>
        <div className="row-actions">
          {renaming === null ? (
            <select id="bar-preset" value={current.name} disabled={disabled} onChange={(event) => onChange({ select: event.currentTarget.value })}>
              {entries.map((entry) => <option key={entry.name} value={entry.name}>{entry.name}</option>)}
            </select>
          ) : (
            <input aria-label="Preset name" value={renaming} autoFocus maxLength={40}
              onChange={(event) => setRenaming(event.currentTarget.value)}
              onBlur={rename}
              onKeyDown={(event) => {
                if (event.key === "Enter") rename();
                if (event.key === "Escape") cancelRename();
              }} />
          )}
          <button type="button" className="btn sm" disabled={disabled} onClick={duplicate}>Duplicate</button>
          <button type="button" className="btn sm" disabled={disabled || current.readOnly} onClick={startRename}>Rename</button>
          <button type="button" className="btn sm" disabled={disabled || current.readOnly}
            onClick={() => onChange({ delete: current.name })}>Delete</button>
        </div>
      </div>
      {PRESET_SECTIONS.map((section) => (
        <div key={section.title} role="group" aria-label={section.title}>
          <div className="set-row"><b>{section.title}</b></div>
          {section.fields.map((field) => (
            <Field key={field.key} field={field} values={draft} disabled={current.readOnly} onChange={edit} />
          ))}
        </div>
      ))}
    </section>
  );
}
