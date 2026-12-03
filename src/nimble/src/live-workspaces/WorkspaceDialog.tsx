import { useEffect, useId, useRef, useState } from "react";
import Dialog from "../app/Dialog";
import { Icon } from "../app/icons";
import type { NamedWorkspace, WorkspaceEdit, WorkspaceSnapshot } from "./api";
import { ColourPicker, DisplayPicker, WorkspaceLinks } from "./WorkspaceInspector";

export type WorkspaceDialogue = { kind: "create" } | { kind: "rename" | "remove"; row: NamedWorkspace };

export default function WorkspaceDialog({ dialogue, snapshot, saving, error, onSave, onClose, onReload, onRecover }: {
  dialogue: WorkspaceDialogue;
  snapshot: WorkspaceSnapshot;
  saving: boolean;
  error: string | null;
  onSave: (edit: WorkspaceEdit) => void;
  onClose: () => void;
  onReload: () => void;
  onRecover: () => void;
}) {
  const { kind } = dialogue;
  const row = "row" in dialogue ? dialogue.row : undefined;
  const names = snapshot.workspaces.map((workspace) => workspace.name);
  const index = row ? names.indexOf(row.name) : -1;
  const [name, setName] = useState(row?.name ?? "");
  const [color, setColor] = useState<string | null>(null);
  const [display, setDisplay] = useState("");
  const [position, setPosition] = useState(names.length);
  const [target, setTarget] = useState(names[index > 0 ? index - 1 : 1] ?? "");
  const [confirm, setConfirm] = useState(false);
  const formId = useId();
  const nameErrorId = useId();
  const primaryButton = useRef<HTMLButtonElement>(null);
  useEffect(() => { if (confirm) primaryButton.current?.focus(); }, [confirm]);
  const trimmed = name.trim();
  const duplicate = names.find((other) => other !== row?.name && other.trim().toLowerCase() === trimmed.toLowerCase());
  const nameError = duplicate ? `${duplicate} already uses that name. Names ignore case.`
    : /\p{Cc}/u.test(trimmed) ? "Remove control characters from the name." : null;
  const allowed = !saving && (kind === "remove" || (!!trimmed && !nameError && trimmed !== row?.name));
  const state = snapshot.status.workspaces?.find((workspace) => workspace.name === row?.name);
  const stale = error?.includes("Reload") || error?.includes("changed");
  const title = kind === "create" ? "New Workspace" : kind === "rename" ? "Rename Workspace" : "Remove Workspace";
  const primary = kind === "create" ? "Create" : kind === "rename" ? (confirm ? "Rename" : "Continue") : `Remove ${row?.name}`;
  return (
    <Dialog title={title} className="ws-dialogue" onClose={() => { if (!saving) onClose(); }} scrimCloses={!saving}
      footer={<>
        <button type="button" className="btn ghost" disabled={saving} onClick={onClose}>Cancel</button>
        <button ref={primaryButton} type="submit" form={formId} className="btn ink" disabled={!allowed || stale}>{saving ? "Saving…" : primary}</button>
      </>}>
      <form id={formId} className="dlg-body ws-form" onSubmit={(event) => {
        event.preventDefault();
        if (!allowed || stale) return;
        if (kind === "create") onSave({ kind, name: trimmed, color, display, position });
        if (kind === "rename" && row) {
          if (confirm) onSave({ kind, name: row.name, target: trimmed });
          else setConfirm(true);
        }
        if (kind === "remove" && row) onSave({ kind, name: row.name, target: target || null });
      }}>
        {kind !== "remove" && !confirm && (
          <label className="ws-field">
            <span>Name</span>
            <input value={name} data-autofocus onChange={(event) => setName(event.currentTarget.value)}
              aria-invalid={!!nameError} aria-describedby={nameError ? nameErrorId : undefined} disabled={saving} />
            {nameError && <span id={nameErrorId} role="alert">{nameError}</span>}
          </label>
        )}
        {kind === "create" && <>
          <ColourPicker color={color} onChange={setColor} disabled={saving} />
          <DisplayPicker label="Preferred display" value={display} displays={snapshot.status.displays} automatic="Main display" onChange={setDisplay} disabled={saving} />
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
          <p>Workspace links, display overrides and window history move to the new name together.</p>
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
            <li>{target ? `Windows and Bench targets move to ${target}.` : "Bench targets are cleared."} Keys and display overrides are removed.</li>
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
