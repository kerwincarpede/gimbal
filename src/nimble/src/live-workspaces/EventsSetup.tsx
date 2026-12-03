import { useEffect, useId, useRef, useState } from "react";
import { Icon } from "../app/icons";
import { useHost } from "../app/platform";
import { liveWorkspaces, type HookName, type HookResult } from "./api";
import type { SetupProps } from "./SetupControls";
import { ago, HOOK_VARIABLES } from "./events";
import type { TilingSettings } from "./tiling";

const EVENTS = [
  { hook: "workspaceChanged", field: "deskChanged", title: "When the focused Workspace changes", placeholder: "sketchybar --trigger nimble_workspace_change" },
  { hook: "focusChanged", field: "focusChanged", title: "When another window takes focus", placeholder: "sketchybar --trigger nimble_front_app_change" },
] as const satisfies { hook: HookName; field: keyof NonNullable<TilingSettings["hooks"]>; title: string; placeholder: string }[];

/** How recent a save must be for Run now to report the run it started, as `JUST_SAVED` in hooks.rs. */
const JUST_SAVED_MS = 10_000;

function LastResult({ result }: { result: HookResult | undefined }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 5000);
    return () => window.clearInterval(timer);
  }, []);
  if (!result) return <span className="ws-muted">Not run yet</span>;
  const code = result.code === null ? "" : ` · exit ${result.code}`;
  if (result.ok) return <span className="ws-ok"><Icon name="check" /> Ran {ago(result.at, Math.max(now, result.at))}{code}</span>;
  return <span className="ws-warn"><Icon name="warn" /> Failed{code}</span>;
}

/** One event's card: its command, the variables it gets, Run now and the last result. */
function HookCard({ hook, field, title, placeholder, tiling, disabled, save, result, canRun }: {
  hook: HookName;
  field: "deskChanged" | "focusChanged";
  title: string;
  placeholder: string;
  tiling: TilingSettings;
  disabled: boolean;
  save: SetupProps["save"];
  result: HookResult | undefined;
  canRun: boolean;
}) {
  const saved = tiling.hooks?.[field] ?? "";
  const [draft, setDraft] = useState(saved);
  const [base, setBase] = useState(saved);
  if (base !== saved) {
    setBase(saved);
    setDraft(saved);
  }
  const [ran, setRan] = useState<HookResult | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);
  // The command last saved or being saved, so leaving the field and then
  // pressing Run now saves once.
  // `at` is when it last changed the command, since saving runs it.
  const committed = useRef<{ text: string; done: Promise<boolean>; at: number }>({ text: saved.trim(), done: Promise.resolve(true), at: 0 });
  const id = useId();
  useEffect(() => {
    const text = saved.trim();
    committed.current = { text, done: Promise.resolve(true), at: committed.current.text === text ? committed.current.at : 0 };
  }, [saved]);
  const last = [result, ran].filter((item): item is HookResult => !!item).sort((a, b) => b.at - a.at)[0];

  const commit = (value = draft): Promise<boolean> => {
    const text = value.trim();
    if (text === committed.current.text) return committed.current.done;
    const done = save((current) => {
      const hooks = { ...current.hooks };
      if (text) hooks[field] = text;
      else delete hooks[field];
      return { ...current, hooks };
    });
    committed.current = { text, done, at: Date.now() };
    void done.then((ok) => {
      if (!ok && committed.current.done === done) committed.current = { text: saved.trim(), done: Promise.resolve(true), at: 0 };
    });
    return done;
  };
  const insert = (variable: string) => {
    const box = input.current;
    const at = box?.selectionStart ?? draft.length;
    const end = box?.selectionEnd ?? at;
    const text = `"$${variable}"`;
    setDraft(draft.slice(0, at) + text + draft.slice(end));
    requestAnimationFrame(() => {
      box?.focus();
      box?.setSelectionRange(at + text.length, at + text.length);
    });
  };
  const runNow = async () => {
    setError(null);
    // A command saved just now already runs once for the save; the manager
    // reports that run instead of starting another.
    const fresh = draft.trim() !== committed.current.text || Date.now() - committed.current.at < JUST_SAVED_MS;
    if (!(await commit())) return;
    setRunning(true);
    try {
      setRan(await liveWorkspaces({ kind: "runHook", hook, saved: fresh }));
    } catch (failure) {
      setError(String(failure));
    } finally {
      setRunning(false);
    }
  };

  return (
    <section className="ws-card ws-hook" aria-labelledby={`${id}-title`}>
      <header className="ws-hook-head">
        <h3 id={`${id}-title`}>{title}</h3>
        <span role="status"><LastResult result={last} /></span>
      </header>
      <label className="ws-field" htmlFor={`${id}-command`}><span>Command</span></label>
      <textarea id={`${id}-command`} ref={input} className="ws-command" rows={2} spellCheck={false} value={draft} disabled={disabled}
        placeholder={placeholder}
        onChange={(event) => setDraft(event.currentTarget.value)}
        onBlur={() => void commit()}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            void commit();
          }
          if (event.key === "Escape") setDraft(saved);
        }} />
      <div className="ws-chips" role="group" aria-label="Insert a variable">
        {HOOK_VARIABLES.map((variable) => (
          <button key={variable} type="button" className="ws-chip" disabled={disabled} onMouseDown={(event) => event.preventDefault()}
            onClick={() => insert(variable)} aria-label={`Insert $${variable}`}>${variable}</button>
        ))}
      </div>
      {last && !last.ok && last.message && <div className="notice bad">
        <Icon name="warn" /><pre className="ws-hook-error">{last.message}</pre>
      </div>}
      {error && <p className="notice bad" role="alert"><Icon name="warn" /><span>{error}</span></p>}
      <div className="ws-actions">
        <button type="button" className="btn ghost" disabled={disabled || (!draft && !saved)} onClick={() => { setDraft(""); void commit(""); }}>Clear</button>
        <button type="button" className="btn" disabled={disabled || running || !draft.trim() || !canRun} onClick={() => void runNow()}
          title={canRun ? undefined : "Events run on macOS"}>{running ? "Running…" : "Run now"}</button>
      </div>
    </section>
  );
}

/** The hooks Nimble already runs, set up without editing a file. */
export default function EventsSetup({ snapshot, disabled, save, saveStatus, openWorkspace }: SetupProps & {
  /** Opens a Workspace in the inspector, where its own actions are. */
  openWorkspace: (name: string) => void;
}) {
  const { platform } = useHost();
  const tiling = snapshot.tiling ?? {};
  return (
    <>
      <header>
        <h2>Events</h2>
        {saveStatus}
      </header>
      <p className="ws-muted">
        {platform === "macos"
          ? "Run your own command when something changes, for example to update SketchyBar. They run while Nimble manages windows, paused or not."
          : "Events run on macOS, while Nimble manages windows. Commands saved here are kept for your Mac."}
      </p>
      {EVENTS.map((event) => (
        <HookCard key={event.hook} {...event} tiling={tiling} disabled={disabled} save={save}
          result={snapshot.status.hooks?.[event.hook]} canRun={platform === "macos"} />
      ))}
      <section className="ws-card" aria-labelledby="ws-actions-title">
        <h3 id="ws-actions-title">Workspace actions</h3>
        <p className="ws-muted">Each Workspace can also run its own actions when you switch to it or leave it. Open a Workspace to set them under <strong>When you switch to</strong> and <strong>When you leave</strong>.</p>
        {snapshot.workspaces.length > 0 && <ul className="ws-links">
          {snapshot.workspaces.map((row) => {
            const count = row.enter.length + row.leave.length;
            return <li key={row.name}>
              <button type="button" className="ws-link" onClick={() => openWorkspace(row.name)}>{row.name}</button>
              <span className="ws-muted"> · {count ? `${count} ${count === 1 ? "action" : "actions"}` : "No actions"}</span>
            </li>;
          })}
        </ul>}
      </section>
      <p className="ws-muted">Commands run with <code>sh -c</code>, one at a time, and stop after 60 seconds. Saving a command runs it once while Nimble manages windows. Nimble makes no network request for them; only your command can.</p>
    </>
  );
}
