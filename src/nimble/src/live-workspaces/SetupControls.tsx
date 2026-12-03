import { useId, useState, type ReactNode } from "react";
import type { WorkspaceSnapshot } from "./api";
import type { TilingSettings } from "./tiling";

/**
 * A whole number of points that saves when you press Enter or leave the
 * field, never on each keystroke. Empty means "inherit" when `optional`.
 */
export function NumberField({ label, value, placeholder, onCommit, disabled, optional = false, unit = "pt", hideLabel = false, bold = false }: {
  label: string;
  value: number | undefined;
  placeholder?: number;
  onCommit: (value: number | null) => void;
  disabled?: boolean;
  optional?: boolean;
  unit?: string;
  hideLabel?: boolean;
  bold?: boolean;
}) {
  const shown = value === undefined ? "" : String(value);
  const [draft, setDraft] = useState(shown);
  const [base, setBase] = useState(shown);
  const [invalid, setInvalid] = useState(false);
  if (base !== shown) {
    setBase(shown);
    setDraft(shown);
    setInvalid(false);
  }
  const id = useId();
  const errorId = `${id}-error`;
  const commit = (input: HTMLInputElement) => {
    const text = input.value.trim();
    const number = text ? Number(text) : null;
    if (input.validity.badInput || (number === null ? !optional : !Number.isInteger(number) || number < 0 || number > 5000)) {
      setInvalid(true);
      return;
    }
    setInvalid(false);
    if (text !== shown) onCommit(number);
  };
  return (
    <span className={`ws-number${bold ? " own" : ""}`}>
      <label htmlFor={id} className={hideLabel ? "ws-hidden" : undefined}>{label}</label>
      <input id={id} type="number" inputMode="numeric" min={0} max={5000} step={1} value={draft} disabled={disabled}
        placeholder={placeholder === undefined ? undefined : String(placeholder)}
        aria-invalid={invalid || undefined} aria-describedby={invalid ? errorId : undefined}
        onChange={(event) => { setDraft(event.currentTarget.value); setInvalid(false); }}
        onBlur={(event) => commit(event.currentTarget)}
        onKeyDown={(event) => {
          if (event.key === "Enter") commit(event.currentTarget);
          if (event.key === "Escape") {
            setDraft(shown);
            setInvalid(false);
          }
        }} />
      {unit && <span className="ws-unit" aria-hidden="true">{unit}</span>}
      {invalid && <small className="ws-number-error" id={errorId} role="alert">Enter a whole number from 0 to 5000.</small>}
    </span>
  );
}

/** A radio group of cards, each with a title and a sentence. */
export function ChoiceCards<T extends string>({ label, value, options, onChange, disabled }: {
  label: string;
  value: T;
  options: { value: T; title: string; text: ReactNode }[];
  onChange: (value: T) => void;
  disabled?: boolean;
}) {
  const name = useId();
  return (
    <fieldset className="ws-choices" disabled={disabled}>
      <legend className="ws-hidden">{label}</legend>
      {options.map((option) => (
        <label key={option.value} className="ws-choice">
          <input type="radio" name={name} value={option.value} checked={value === option.value}
            onChange={() => onChange(option.value)} />
          <span><strong>{option.title}</strong><small>{option.text}</small></span>
        </label>
      ))}
    </fieldset>
  );
}

/** What every setup screen gets from the Workspaces page. */
export interface SetupProps {
  snapshot: WorkspaceSnapshot;
  saveStatus: ReactNode;
  /** Saving, or a file a save would write has a problem. */
  disabled: boolean;
  /**
   * Saves the tiling namespace as `update` changes the latest saved copy,
   * one save at a time; resolves false when the save failed.
   */
  save: (update: (current: TilingSettings) => TilingSettings) => Promise<boolean>;
}
