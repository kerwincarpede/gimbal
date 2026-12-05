import { useEffect, useId, useRef, useState } from "react";
import Dialog from "../app/Dialog";
import { Icon } from "../app/icons";
import type { NamedWorkspace, WorkspaceEdit, WorkspaceSnapshot } from "./api";
import { useHost } from "../app/platform";
import { displayPreference } from "./presentation";
import { DIGITS, freeDigits } from "./keyBindings";
import { ColourPicker, DisplayPicker, WorkspaceLinks } from "./WorkspaceInspector";

/** A New Workspace dialog can open with a display (the + on a shelf) or a free key filled in. */
export type WorkspaceDialogue = { kind: "create"; display?: string; digit?: string } | { kind: "rename" | "remove"; row: NamedWorkspace };

const SUGGESTIONS = ["Code", "Web", "Chat", "Mail", "Design", "Docs", "Notes", "Music"];

const STEPS = ["Name", "Display and place", "Keys"] as const;
const FIRST_FIELD = 'input:not([type="radio"]):not([type="checkbox"]), input[type="radio"]:checked, select, button.kc:not([disabled])';

export default function WorkspaceDialog({ dialogue, snapshot, saving, error, onSave, onClose, onReload, onRecover, onKeys }: {
  dialogue: WorkspaceDialogue;
  snapshot: WorkspaceSnapshot;
  saving: boolean;
  error: string | null;
  onSave: (edit: WorkspaceEdit) => void;
  onClose: () => void;
  onReload: () => void;
  onRecover: () => void;
  /** Gives a newly created Workspace its switch and send keys. */
  onKeys?: (name: string, digit: string) => void;
}) {
  const { kind } = dialogue;
  const { platform } = useHost();
  const keysShown = platform === "macos" && !!onKeys;
  const free = freeDigits(snapshot.tiling, snapshot.leaderKeys, platform);
  const prefill = dialogue.kind === "create" ? dialogue : undefined;
  const [digit, setDigit] = useState<string | null>(() => prefill?.digit && free.includes(prefill.digit) ? prefill.digit : free[0] ?? null);
  const [step, setStep] = useState<number | null>(null);
  const row = "row" in dialogue ? dialogue.row : undefined;
  const names = snapshot.workspaces.map((workspace) => workspace.name);
  const index = row ? names.indexOf(row.name) : -1;
  const [name, setName] = useState(row?.name ?? "");
  const [color, setColor] = useState<string | null>(null);
  const [display, setDisplay] = useState(() => {
    const screen = snapshot.status.displays.find((entry) => entry.id === prefill?.display);
    return screen ? displayPreference(screen, snapshot.status.displays) : prefill?.display ?? "";
  });
  const [position, setPosition] = useState(names.length);
  const [target, setTarget] = useState(names[index > 0 ? index - 1 : 1] ?? "");
  const [confirm, setConfirm] = useState(false);
  const formId = useId();
  const nameErrorId = useId();
  const primaryButton = useRef<HTMLButtonElement>(null);
  const form = useRef<HTMLFormElement>(null);
  const stepped = useRef(false);
  useEffect(() => { if (confirm) primaryButton.current?.focus(); }, [confirm]);
  useEffect(() => {
    if (!stepped.current) return;
    form.current?.querySelector<HTMLElement>(FIRST_FIELD)?.focus();
  }, [step]);
  const goTo = (next: number | null) => {
    stepped.current = true;
    setStep(next);
  };
  const trimmed = name.trim();
  const duplicate = names.find((other) => other !== row?.name && other.trim().toLowerCase() === trimmed.toLowerCase());
  const nameError = duplicate ? `${duplicate} already uses that name. Names ignore case.`
    : /\p{Cc}/u.test(trimmed) ? "Remove control characters from the name." : null;
  const allowed = !saving && (kind === "remove" || (!!trimmed && !nameError && trimmed !== row?.name));
  const state = snapshot.status.workspaces?.find((workspace) => workspace.name === row?.name);
  const stale = error?.includes("Reload") || error?.includes("changed");
  const title = kind === "create" ? "New Workspace" : kind === "rename" ? "Rename Workspace" : "Remove Workspace";
  const lastStep = keysShown ? STEPS.length - 1 : STEPS.length - 2;
  const stepping = kind === "create" && step !== null && step < lastStep;
  const primary = kind === "create" ? (stepping ? "Next" : "Create") : kind === "rename" ? (confirm ? "Rename" : "Continue") : `Remove ${row?.name}`;
  return (
    <Dialog title={title} className="ws-dialogue" onClose={() => { if (!saving) onClose(); }} scrimCloses={!saving}
      footer={<>
        <button type="button" className="btn ghost" disabled={saving} onClick={onClose}>Cancel</button>
        {kind === "create" && step === null && <button type="button" className="btn" disabled={saving} onClick={() => goTo(0)}>Step by step…</button>}
        {kind === "create" && step === 0 && <button type="button" className="btn" disabled={saving} onClick={() => goTo(null)}>All on one page</button>}
        {kind === "create" && step !== null && step > 0 && <button type="button" className="btn" disabled={saving} onClick={() => goTo(step - 1)}>Back</button>}
        <button ref={primaryButton} type="submit" form={formId} className="btn ink" disabled={!allowed || stale}>{saving ? "Saving…" : primary}</button>
      </>}>
      <form ref={form} id={formId} className="dlg-body ws-form" onSubmit={(event) => {
        event.preventDefault();
        if (!allowed || stale) return;
        if (kind === "create" && stepping) goTo((step ?? 0) + 1);
        else if (kind === "create") {
          onSave({ kind, name: trimmed, color, display, position });
          if (keysShown && digit) onKeys?.(trimmed, digit);
        }
        if (kind === "rename" && row) {
          if (confirm) onSave({ kind, name: row.name, target: trimmed });
          else setConfirm(true);
        }
        if (kind === "remove" && row) onSave({ kind, name: row.name, target: target || null });
      }}>
        {kind === "create" && step !== null && <p className="ws-muted" aria-live="polite">Step {step + 1} of {lastStep + 1} · {STEPS[step]}</p>}
        {kind !== "remove" && !confirm && (step === null || step === 0) && (
          <label className="ws-field">
            <span>Name</span>
            <input value={name} data-autofocus onChange={(event) => setName(event.currentTarget.value)}
              aria-invalid={!!nameError} aria-describedby={nameError ? nameErrorId : undefined} disabled={saving} />
            {nameError && <span id={nameErrorId} role="alert">{nameError}</span>}
          </label>
        )}
        {kind === "create" && !trimmed && (step === null || step === 0) && <div className="ws-suggest" role="group" aria-label="Suggested names">
          {SUGGESTIONS.filter((suggestion) => !names.some((taken) => taken.toLowerCase() === suggestion.toLowerCase())).slice(0, 4).map((suggestion) => (
            <button key={suggestion} type="button" className="btn sm ghost" disabled={saving} onClick={() => setName(suggestion)}>{suggestion}</button>
          ))}
        </div>}
        {kind === "create" && (step === null || step === 0) && <ColourPicker color={color} onChange={setColor} disabled={saving} />}
        {kind === "create" && step === null && <DisplayPicker label="Display" value={display} displays={snapshot.status.displays} automatic="Main display" onChange={setDisplay} disabled={saving} />}
        {kind === "create" && step === 1 && <fieldset className="ws-display-cards" disabled={saving}>
          <legend>Display</legend>
          {[{ id: "", name: "Main display", hint: "Follows whichever display is main" }, ...snapshot.status.displays.map((screen) => ({
            id: displayPreference(screen, snapshot.status.displays), name: screen.name, hint: `${screen.workArea.width} × ${screen.workArea.height}${screen.primary ? " · Main" : ""}`,
          }))].map((card) => (
            <label key={card.id || "main"} className="ws-display-card">
              <input type="radio" name="ws-new-display" checked={display === card.id} onChange={() => setDisplay(card.id)} />
              <strong>{card.name}</strong><small>{card.hint}</small>
            </label>
          ))}
        </fieldset>}
        {kind === "create" && keysShown && (step === null || step === 2) && <fieldset className="ws-key-digits" disabled={saving}>
          <legend>Keys</legend>
          <div className="ws-digits">
            {DIGITS.map((value) => (
              <button key={value} type="button" className="kc" aria-pressed={digit === value} disabled={!free.includes(value)} title={free.includes(value) ? undefined : "In use"}
                aria-label={free.includes(value) ? value : `${value}, in use`} onClick={() => setDigit(value)}>{value}</button>
            ))}
          </div>
          <p className="ws-muted">{digit ? `⌥${digit} switches to it; ⌥⇧${digit} sends the front window there.` : "No keys for now. Add them later in Keys."}</p>
          <label><input type="checkbox" checked={!digit} onChange={(event) => setDigit(event.currentTarget.checked ? null : free[0] ?? null)} /> No keys for now</label>
        </fieldset>}
        {kind === "create" && (step === null || step === 1) && <>
          {names.length > 0 && <label className="ws-field"><span>Place it</span>
            <select value={position} onChange={(event) => setPosition(Number(event.currentTarget.value))} disabled={saving}>
              <option value={names.length}>At the end</option>
              <option value={0}>At the start</option>
              {names.slice(0, -1).map((name, index) => <option key={name} value={index + 1}>After {name}</option>)}
            </select>
          </label>}
        </>}
        {kind === "rename" && confirm && row && <>
          <h3>{row.name} → {trimmed}</h3>
          <p>Workspace links, its display and window history move to the new name together.</p>
          <WorkspaceLinks row={row} state={state} includeActionCount />
          {row.commands.length > 0 && <div className="notice warn">
            <Icon name="warn" />
            <div>
              <strong>Commands that mention {row.name}</strong>
              <ul className="ws-links">{row.commands.map((command) => <li key={command}>{command}</li>)}</ul>
              <p>Review these commands by hand after renaming.</p>
            </div>
          </div>}
        </>}
        {kind === "remove" && row && <>
          <h3>Remove {row.name}?</h3>
          {names.length > 1 ? <label className="ws-field"><span>Move its windows and Bench targets to</span>
            <select value={target} data-autofocus onChange={(event) => setTarget(event.currentTarget.value)} disabled={saving}>
              {names.filter((name) => name !== row.name).map((name) => <option key={name}>{name}</option>)}
            </select>
          </label> : <p>Windows stay on their displays. With management on, each display tiles as one group.</p>}
          <ol className="ws-links">
            <li>{saving ? "Recovering parked windows before removal…" : "Parked windows come back first."}</li>
            <li>{target ? `Windows and Bench targets move to ${target}.` : "Bench targets are cleared."} Its keys and display are removed.</li>
          </ol>
          <WorkspaceLinks row={row} state={state} includeActionCount />
        </>}
        {error && <div className="notice bad" role="alert">
          <Icon name="warn" />
          <div>
            {error}{" "}
            {stale && <button type="button" className="btn" onClick={onReload}>Reload</button>}
            {!stale && kind === "remove" && snapshot.status.ownership !== "unsupported"
              && <button type="button" className="btn" onClick={onRecover} disabled={saving}>Bring all windows back</button>}
          </div>
        </div>}
      </form>
    </Dialog>
  );
}
