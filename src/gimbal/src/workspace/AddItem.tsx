import { useEffect, useId, useRef, useState } from "react";
import { Icon } from "../app/icons";
import { fileManager, useHost } from "../app/platform";
import { addKinds, type AddKind } from "./profile";
import { runtime } from "../runtime/api";
import { AppPicker, TrustRow } from "../runtime/TargetFields";
import { addressProblem, newShellCommand, unavailableTargets, type Action, type AppId, type Target } from "../runtime/types";

/** An Add button with the App · Folder · Website · Command menu. */
export function AddMenu({ onChoose, label = "Add" }: { onChoose: (kind: AddKind) => void; label?: string }) {
  const { platform } = useHost();
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (event: MouseEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);
  return (
    <div className="add-menu" ref={root} onKeyDown={(e) => e.key === "Escape" && open && (e.stopPropagation(), setOpen(false))}>
      <button type="button" className="btn sm" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name="plus" />
        {label}
      </button>
      {open && (
        <div className="pop right" role="menu">
          {addKinds(fileManager(platform)).map(({ kind, label: name, text, icon }) => (
            <button key={kind} type="button" role="menuitem" onClick={() => {
              setOpen(false);
              onChoose(kind);
            }}>
              <Icon name={icon} />
              {name}
              <small>{text}</small>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

interface AdderProps {
  kind: AddKind;
  /** Apps already in the list, shown as added in the picker. */
  taken: AppId[];
  onAdd: (action: Action) => void;
  onClose: () => void;
}

/** The form for one new thing: an app picker, a folder, an address or a command. */
export function Adder({ kind, taken, onAdd, onClose }: AdderProps) {
  const { platform } = useHost();
  const ids = useId();
  const [path, setPath] = useState("");
  const [url, setUrl] = useState("");
  const [name, setName] = useState("");
  const [command, setCommand] = useState(newShellCommand());
  const [problem, setProblem] = useState<string | null>(null);
  const add = (label: string, target: Target) => onAdd({ id: crypto.randomUUID(), label, targets: { ...unavailableTargets(), [platform]: target } });
  const head = (title: string) => (
    <div className="adder-head">
      <b>{title}</b>
      <button type="button" className="icon-btn" aria-label="Close" onClick={onClose}><Icon name="x" /></button>
    </div>
  );

  if (kind === "app") {
    return <AppPicker platform={platform} title="Choose an app" taken={taken} onClose={onClose} onPick={(label, app) => add(label, { type: "app", app })} />;
  }
  if (kind === "folder") {
    const submit = () => {
      if (!path.trim()) return setProblem("Choose a folder.");
      add(name.trim() || path.trim().split(/[\\/]/).filter(Boolean).pop() || path.trim(), { type: "folder", path: path.trim() });
    };
    return (
      <div className="adder">
        {head("Add a folder")}
        <div className="row">
          <button type="button" className="btn" onClick={() => runtime({ kind: "pickFolder" }).then((picked) => {
            if (!picked) return;
            setPath(picked);
            setProblem(null);
          }).catch((e: unknown) => setProblem(String(e)))}>
            <Icon name="folder" />
            Choose folder…
          </button>
          <span className="faint">It opens in {fileManager(platform)}.</span>
        </div>
        <div className="adder-grid">
          <div className="field">
            <label htmlFor={`${ids}-path`}>Folder</label>
            <input id={`${ids}-path`} type="text" className="mono" value={path} placeholder={platform === "windows" ? "C:\\Users\\you\\Projects" : "~/Projects"} autoComplete="off" onChange={(e) => setPath(e.target.value)} />
          </div>
          <div className="field">
            <label htmlFor={`${ids}-name`}>Name</label>
            <input id={`${ids}-name`} type="text" value={name} placeholder="Projects" autoComplete="off" onChange={(e) => setName(e.target.value)} />
          </div>
        </div>
        <div className="row">
          <button type="button" className="btn ink" onClick={submit}>Add folder</button>
          {problem && <p className="msg bad" role="alert">{problem}</p>}
        </div>
      </div>
    );
  }
  if (kind === "url") {
    const issue = url ? addressProblem(url) : null;
    const submit = () => {
      const bad = addressProblem(url);
      if (bad) return setProblem(bad);
      let fallback = url.trim();
      try {
        fallback = new URL(url.trim()).hostname || fallback;
      } catch {
        // Keep the address itself as the name.
      }
      add(name.trim() || fallback, { type: "url", url: url.trim() });
    };
    return (
      <div className="adder">
        {head("Add a website")}
        <div className="adder-grid">
          <div className="field">
            <label htmlFor={`${ids}-url`}>Address</label>
            <input id={`${ids}-url`} type="url" className="mono" value={url} aria-invalid={!!issue} placeholder="https://linear.app/acme" autoComplete="off" autoFocus onChange={(e) => {
              setUrl(e.target.value);
              setProblem(null);
            }} />
          </div>
          <div className="field">
            <label htmlFor={`${ids}-name`}>Name</label>
            <input id={`${ids}-name`} type="text" value={name} placeholder="Linear" autoComplete="off" onChange={(e) => setName(e.target.value)} />
          </div>
        </div>
        {(issue ?? problem) && <p className="msg bad" role="alert">{issue ?? problem}</p>}
        <p className="faint small">Gimbal hands the address to your browser, or to the app that owns it, such as raycast:// links.</p>
        <div className="row">
          <button type="button" className="btn ink" onClick={submit}>Add website</button>
        </div>
      </div>
    );
  }
  const submit = () => {
    if (!command.mode || (command.mode === "shell" && !command.script.trim())) return setProblem("Enter a command to run.");
    add(name.trim() || (command.mode === "shell" ? command.script.trim().split("\n")[0].slice(0, 40) : command.program), { type: "command", command });
  };
  return (
    <div className="adder">
      {head("Add a command")}
      <div className="field">
        <label htmlFor={`${ids}-cmd`}>Command</label>
        <textarea id={`${ids}-cmd`} value={command.mode === "shell" ? command.script : ""} placeholder="docker compose up" autoFocus onChange={(e) => {
          setCommand({ ...newShellCommand(e.target.value), cwd: command.cwd });
          setProblem(null);
        }} />
      </div>
      <div className="adder-grid">
        <div className="field">
          <label htmlFor={`${ids}-cwd`}>Run in folder (optional)</label>
          <input id={`${ids}-cwd`} type="text" className="mono" value={command.cwd ?? ""} placeholder="~/Projects/app" autoComplete="off" onChange={(e) => setCommand({ ...command, cwd: e.target.value || null })} />
        </div>
        <div className="field">
          <label htmlFor={`${ids}-name`}>Name</label>
          <input id={`${ids}-name`} type="text" value={name} placeholder="Start services" autoComplete="off" onChange={(e) => setName(e.target.value)} />
        </div>
      </div>
      <TrustRow command={command} plain />
      <div className="row">
        <button type="button" className="btn ink" onClick={submit}>Add command</button>
        {problem && <p className="msg bad" role="alert">{problem}</p>}
      </div>
    </div>
  );
}
