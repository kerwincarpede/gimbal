import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Icon } from "../app/icons";
import { keyLabel } from "../app/keys";
import { useOpenSettings } from "../app/openSettings";
import { useHost } from "../app/platform";
import PanelRow from "../leader/PanelRow";
import { remember, remembered } from "../leader/storage";
import { CONFIG_CHANGED_EVENT } from "../runtime/api";
import CodeEditor from "../runtime/CodeEditor";
import { liveWorkspaces, type Management, type ManagementStatus, type WorkspaceEdit, type WorkspaceSnapshot } from "./api";
import WorkspaceDialog, { type WorkspaceDialogue } from "./WorkspaceDialog";
import WorkspaceInspector, { WorkspaceStatus } from "./WorkspaceInspector";
import { displayState, plateStyle } from "./presentation";
import "./workspaces.css";

type Selection = { workspace: string } | { setup: "displays" } | null;

/** Set once the upgrade notice is dismissed on this computer. */
const UPGRADE_DISMISSED_KEY = "nimble.workspaces.upgradeNoticeDismissed";

function ManagementStrip({ status, empty, busy, manage }: {
  status: ManagementStatus;
  empty: boolean;
  busy: boolean;
  manage: (action: Management) => void;
}) {
  const openSettings = useOpenSettings();
  if (status.ownership === "unsupported") return <div className="ws-strip">Live window management is available on macOS. Your Workspaces are editable here.</div>;
  const managing = status.ownership === "manager";
  const reason = status.recoveryError ?? (status.ownership === "permissionRequired" || status.permission === false
    ? "Turn on Accessibility access in Settings to manage windows."
    : status.conflict ? `Another window manager is running · ${status.conflict}`
      : status.ownership === "workspaceRecipe" ? "A Bench is placing windows."
        : managing ? `${status.displays.length} displays · ${status.tiledWindows ?? 0} windows tiled`
          : empty ? "With no Workspaces, each display tiles as one group." : "Turn on management when you’re ready.");
  const heading = status.workspaceMode === "recoveryPending" ? "Workspace recovery needed" :
    status.paused ? "Paused" : managing ? "Managing windows" : "Window management is off";
  return (
    <section className="ws-strip" aria-label="Window management">
      <div>
        <strong><span className={managing && !status.paused ? "ws-state" : "ws-muted"} aria-hidden="true">{managing && !status.paused ? "● " : "○ "}</span>{heading}</strong>
        {managing && <span className="ws-mode">{status.workspaceMode === "isolated" ? "Isolated" : "Focus only"}</span>}
        <div className="ws-muted">{reason}</div>
      </div>
      <div className="ws-actions">
        {status.permission === false ? (
          <button className="btn" type="button" onClick={() => openSettings("permissions")}>Open permissions</button>
        ) : !status.enabled && (
          <button className="btn primary" type="button" disabled={busy || !!status.conflict} onClick={() => manage("enable")}>Turn on</button>
        )}
        {managing && <button className="btn" type="button" disabled={busy} onClick={() => manage(status.paused ? "resume" : "pause")}>{status.paused ? "Resume" : "Pause"}</button>}
        {(status.enabled || status.recoveryError) && <details className="ws-menu">
          <summary aria-label="More window management actions">More</summary>
          {status.enabled && <button className="btn" type="button" disabled={busy} onClick={() => manage("disable")}>Turn off</button>}
          <button className="btn" type="button" disabled={busy} onClick={() => manage("recover")}>Bring all windows back</button>
        </details>}
      </div>
    </section>
  );
}

function DisplaysInspector({ snapshot }: { snapshot: WorkspaceSnapshot }) {
  const { workspaces, status } = snapshot;
  const assigned = workspaces.map((row, index) => ({ row, index, resolved: displayState(row, status) }));
  return (
    <>
      <h2>Displays</h2>
      <div className="ws-display-map">
        {status.displays.map((display) => <section className="ws-card" key={display.id}>
          <h3>{display.name}{display.primary ? " · Main" : ""}</h3>
          <ul className="ws-links">
            {assigned.filter(({ resolved }) => (resolved.state?.displayId ?? status.displays.find((screen) => screen.name === resolved.label)?.id) === display.id)
              .map(({ row, index }) => <li key={row.name}>
                <span className="ws-plate small" style={plateStyle(row.color, index)}>{index + 1}</span> <strong>{row.name}</strong>
                <span className="ws-muted"> · <WorkspaceStatus row={row} status={status} /></span>
              </li>)}
          </ul>
        </section>)}
      </div>
      {!status.displays.length && <p className="ws-muted">No connected displays were reported.</p>}
      <div className="ws-card ws-display-table">
        <table>
          <thead><tr><th>Workspace</th><th>Preferred</th><th>Override</th><th>Resolved display</th></tr></thead>
          <tbody>{assigned.map(({ row, resolved }) => <tr key={row.name}>
            <th scope="row">{row.name}</th>
            <td>{row.display || "Main display"}</td>
            <td>{row.computerDisplay || "Same as preferred"}</td>
            <td><WorkspaceStatus row={row} status={status} />{resolved.fallback && <small>{resolved.wanted} is disconnected</small>}</td>
          </tr>)}</tbody>
        </table>
      </div>
    </>
  );
}

function useWorkspaceSnapshot() {
  const [snapshot, setSnapshot] = useState<WorkspaceSnapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  // Invalidate old background reads when a newer read or a save begins.
  const generation = useRef(0);
  const accept = (next: WorkspaceSnapshot) => {
    generation.current += 1;
    setSnapshot(next);
    setError(null);
    setLoading(false);
  };
  const load = useCallback(async () => {
    const current = ++generation.current;
    try {
      const next = await liveWorkspaces({ kind: "load" });
      if (current === generation.current) {
        setSnapshot(next);
        setError(null);
      }
    } catch (error) {
      if (current === generation.current) setError(String(error));
    } finally {
      if (current === generation.current) setLoading(false);
    }
  }, []);
  useEffect(() => {
    const reload = () => void load();
    reload();
    let gone = false;
    let stop: (() => void) | undefined;
    void listen(CONFIG_CHANGED_EVENT, reload).then((unlisten) => { if (gone) unlisten(); else stop = unlisten; }).catch(() => {});
    window.addEventListener("focus", reload);
    const timer = window.setInterval(() => {
      const current = generation.current;
      void liveWorkspaces({ kind: "status" }).then((status) => {
        if (current === generation.current) setSnapshot((old) => old && { ...old, status });
      }).catch(() => {});
    }, 1500);
    return () => {
      gone = true;
      generation.current += 1;
      stop?.();
      window.removeEventListener("focus", reload);
      window.clearInterval(timer);
    };
  }, [load]);
  return { snapshot, loading, error, accept, reload: load };
}

export default function WorkspacesPage() {
  const { platform } = useHost();
  const { snapshot, loading, error, accept, reload } = useWorkspaceSnapshot();
  const [selection, setSelection] = useState<Selection>(null);
  const [cursor, setCursor] = useState<number | null>(null);
  const [dialogue, setDialogue] = useState<{ value: WorkspaceDialogue; base: WorkspaceSnapshot } | null>(null);
  const [saving, setSaving] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const [code, setCode] = useState(false);
  const [compact, setCompact] = useState(() => window.innerWidth < 860);
  const [detail, setDetail] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const setup = useRef<HTMLButtonElement>(null);
  const backButton = useRef<HTMLButtonElement>(null);
  const drag = useRef<string | null>(null);
  const [dropIndex, setDropIndex] = useState<number | null>(null);
  const [upgradeDismissed, setUpgradeDismissed] = useState(() => remembered(UPGRADE_DISMISSED_KEY) === "true");
  const [dismissedNotice, setDismissedNotice] = useState<string | null>(null);
  const id = useId();

  useEffect(() => {
    const resize = () => setCompact(window.innerWidth < 860);
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);
  useEffect(() => {
    if (compact && detail) backButton.current?.focus();
  }, [compact, detail]);

  const rows = snapshot?.workspaces ?? [];
  const selected = selection && "workspace" in selection
    ? rows.findIndex((row) => row.name === selection.workspace)
    : compact ? -1 : 0;
  const active = Math.min(cursor ?? Math.max(selected, 0), rows.length - 1);
  const back = () => {
    setDetail(false);
    requestAnimationFrame(() => {
      (selection && "setup" in selection ? setup.current : list.current)?.focus();
    });
  };
  const open = (index: number) => {
    setCursor(index);
    setSelection({ workspace: rows[index].name });
    setDetail(true);
  };
  const openDialog = (value: WorkspaceDialogue) => {
    if (!snapshot) return;
    setFailure(null);
    setDialogue({ value, base: snapshot });
  };
  const showDisplays = () => {
    setSelection({ setup: "displays" });
    setDetail(true);
  };

  const save = async (edit: WorkspaceEdit) => {
    const base = dialogue?.base ?? snapshot;
    if (!base || saving) return;
    setSaving(true);
    setFailure(null);
    try {
      const next = await liveWorkspaces({ kind: "edit", edit, folder: base.folder, basedOn: base.revision });
      accept(next);
      setDialogue(null);
      const name = edit.kind === "rename" ? edit.target : edit.kind === "remove" ? edit.target : edit.name;
      const index = next.workspaces.findIndex((row) => row.name === name);
      setSelection(index >= 0 ? { workspace: next.workspaces[index].name } : null);
      setCursor(index >= 0 ? index : null);
      if (edit.kind === "create" || edit.kind === "rename") setDetail(true);
      if (edit.kind === "remove" && !next.workspaces.length) setDetail(false);
      setAnnouncement(edit.kind === "reorder" ? `${edit.name} moved to position ${index + 1} of ${next.workspaces.length}.`
        : edit.kind === "rename" ? `Renamed ${edit.name} to ${edit.target}.`
          : edit.kind === "remove" ? `Removed ${edit.name}.`
            : edit.kind === "addAction" ? "Action added."
              : edit.kind === "reorderAction" ? `Action moved to position ${edit.to + 1}.`
                : edit.kind === "removeAction" ? "Action removed."
                  : "Workspace saved.");
    } catch (error) {
      setFailure(String(error));
    } finally {
      setSaving(false);
    }
  };
  const manage = async (action: Management) => {
    setSaving(true);
    setFailure(null);
    try {
      accept(await liveWorkspaces({ kind: "manage", action }));
    } catch (error) {
      setFailure(String(error));
    } finally {
      setSaving(false);
    }
  };
  const reorder = (name: string, position: number) => {
    if (!saving && position >= 0 && position < rows.length && rows[position].name !== name) void save({ kind: "reorder", name, position });
  };

  const onListKey = (event: KeyboardEvent) => {
    if (event.key === "Enter") {
      event.preventDefault();
      open(active);
      return;
    }
    const step = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0;
    if (!step) return;
    event.preventDefault();
    const next = Math.max(0, Math.min(rows.length - 1, active + step));
    if (event.altKey) reorder(rows[active].name, next);
    else {
      setCursor(next);
      document.getElementById(`${id}-${next}`)?.scrollIntoView?.({ block: "nearest" });
    }
  };

  const codeButton = <button type="button" className="ws-link" onClick={() => setCode(true)}>Open tiling.toml</button>;
  if (!snapshot) return <section className="ws-page ws-loading">
    <h1>Workspaces</h1>
    {loading ? <p role="status">Loading Workspaces…</p> : <div className="ws-notice" role="alert">{error} <button className="btn" type="button" onClick={() => void reload()}>Reload</button> {codeButton}</div>}
    {code && <CodeEditor file="tiling" onClose={() => { setCode(false); void reload(); }} />}
  </section>;

  const drawList = (fold: ReactNode) => (
    <aside className="ws-list-pane" hidden={compact && detail}>
      <header className="ws-list-head">
        <h1>Workspaces</h1>
        <button type="button" className="btn primary" disabled={saving || !!snapshot.problem} onClick={() => openDialog({ kind: "create" })}>New</button>
        {fold}
      </header>
      <p className="ws-muted">{rows.length === 0 ? "No Workspaces yet" : `${rows.length} ${rows.length === 1 ? "Workspace" : "Workspaces"}`}</p>
      {rows.length > 0 ? (
        <div ref={list} className="ws-list" role="listbox" aria-label="Workspaces" tabIndex={0} aria-activedescendant={`${id}-${active}`} onKeyDown={onListKey}>
          {rows.map((row, index) => {
            const switchKey = row.keys.find((key) => key.scope === "direct" && /^(workspace|desk)-switch\s/.test(key.command));
            return (
              <div key={row.name} id={`${id}-${index}`} className={`ws-row${dropIndex === index ? " drop" : ""}`}
                role="option" aria-selected={selected === index} data-cursor={active === index} draggable={!saving && !snapshot.problem}
                onClick={() => { list.current?.focus(); open(index); }}
                onDragStart={(event) => { drag.current = row.name; event.dataTransfer.effectAllowed = "move"; event.dataTransfer.setData("text/plain", row.name); }}
                onDragOver={(event) => { if (drag.current) { event.preventDefault(); setDropIndex(index); } }}
                onDrop={(event) => { event.preventDefault(); if (drag.current) reorder(drag.current, index); drag.current = null; setDropIndex(null); }}
                onDragEnd={() => { drag.current = null; setDropIndex(null); }}>
                <span className="ws-plate" style={plateStyle(row.color, index)}>{index + 1}</span>
                <span className="ws-row-text"><strong>{row.name}</strong><small><WorkspaceStatus row={row} status={snapshot.status} /></small></span>
                {switchKey && <kbd className="kc xs">{keyLabel(switchKey.chord, platform)}</kbd>}
              </div>
            );
          })}
        </div>
      ) : <button type="button" className="ws-add" disabled={saving || !!snapshot.problem} onClick={() => openDialog({ kind: "create" })}>+ Add a Workspace <small>Name, colour and display</small></button>}
      <section className="ws-setup">
        <h2>Setup</h2>
        <button type="button" className="ws-row" ref={setup} onClick={showDisplays}><Icon name="display" /><span className="ws-row-text"><strong>Displays</strong><small>{snapshot.status.displays.length} connected</small></span><Icon name="chev" /></button>
      </section>
    </aside>
  );

  return (
    <div className="ws-page">
      <ManagementStrip status={snapshot.status} empty={!rows.length} busy={saving} manage={(action) => void manage(action)} />
      {(snapshot.problem || error || (failure && !dialogue)) && <div role="alert" className="ws-notice">
        {failure ?? snapshot.problem ?? error} <button type="button" className="btn" onClick={() => { setFailure(null); void reload(); }}>Reload</button> {codeButton}
      </div>}
      {snapshot.notice && snapshot.notice !== dismissedNotice && <div role="alert" className="ws-notice">
        {snapshot.notice} <button type="button" className="btn" onClick={() => setDismissedNotice(snapshot.notice)}>Dismiss</button>
      </div>}
      {snapshot.upgraded && snapshot.upgradeError ? <div role="alert" className="ws-notice">
        Nimble is using your previous built-in Workspaces but couldn’t save them to tiling.toml yet. {snapshot.upgradeError}{" "}
        <button type="button" className="btn" onClick={() => void reload()}>Try again</button> {codeButton}
      </div> : snapshot.upgraded && !upgradeDismissed && <div className="ws-notice">
        Your previous built-in Workspaces were saved to tiling.toml. {codeButton}{" "}
        <button type="button" className="btn" onClick={() => { remember(UPGRADE_DISMISSED_KEY, "true"); setUpgradeDismissed(true); }}>Dismiss</button>
      </div>}
      <div className="ws-announcement" role="status">{announcement}</div>
      <PanelRow panel="workspaces" first={drawList} compact={compact} second={
        <article className="ws-inspector" hidden={compact && !detail && rows.length > 0}
          onKeyDown={(event) => { if (compact && event.key === "Escape") back(); }}>
          {compact && detail && <button ref={backButton} type="button" className="btn ws-back" onClick={back}><Icon name="back" /> Workspaces</button>}
          {selection && "setup" in selection ? <DisplaysInspector snapshot={snapshot} /> : rows[selected] ? (
            <WorkspaceInspector key={rows[selected].name} row={rows[selected]} index={selected} total={rows.length} status={snapshot.status}
              benches={snapshot.benches} disabled={saving || !!snapshot.problem} edit={(edit) => void save(edit)}
              rename={() => openDialog({ kind: "rename", row: rows[selected] })}
              remove={() => openDialog({ kind: "remove", row: rows[selected] })}
              switchTo={() => void manage({ switch: rows[selected].name })} />
          ) : <>
            <h2>Set up your Workspaces</h2>
            <p>A Workspace groups windows on one display. Give each Workspace a name, colour and preferred display.</p>
            <button type="button" className="btn primary" disabled={saving || !!snapshot.problem} onClick={() => openDialog({ kind: "create" })}>New Workspace</button>
            <div className="ws-card"><p>Changes save to tiling.toml in your Nimble folder.</p>{codeButton}</div>
          </>}
        </article>
      } />
      {dialogue && <WorkspaceDialog dialogue={dialogue.value} snapshot={dialogue.base} saving={saving} error={failure}
        onSave={(edit) => void save(edit)} onClose={() => { setDialogue(null); setFailure(null); }}
        onReload={() => { setDialogue(null); setFailure(null); void reload(); }} onRecover={() => void manage("recover")} />}
      {code && <CodeEditor file="tiling" onClose={() => { setCode(false); void reload(); }} />}
    </div>
  );
}
