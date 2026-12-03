import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { Grip, Icon, type IconName } from "../app/icons";
import { useHost } from "../app/platform";
import { AppPicker } from "../runtime/TargetFields";
import type { AppId } from "../runtime/types";
import { actionUrlProblem } from "./actionUrl";
import type {
  ActionResult,
  ActionTrigger,
  ManagementStatus,
  NamedWorkspace,
  WorkspaceAction,
  WorkspaceEdit,
} from "./api";

type ActionKind = "command" | "bench" | "app" | "url";

const MENU_ITEMS: { kind: ActionKind; label: string; icon: IconName }[] = [
  { kind: "command", label: "Run a command", icon: "cmd" },
  { kind: "bench", label: "Switch to a Bench", icon: "bench" },
  { kind: "app", label: "Open an app", icon: "app" },
  { kind: "url", label: "Open a URL", icon: "url" },
];

function actionIcon(action: WorkspaceAction): IconName {
  if ("command" in action) return "cmd";
  if ("bench" in action) return "bench";
  if ("app" in action) return "app";
  return "url";
}

function actionTitle(action: WorkspaceAction): string {
  if ("command" in action) return "Run a command";
  if ("bench" in action) return `Switch to Bench ${action.bench}`;
  if ("app" in action) return `Open ${action.label?.trim() || action.app}`;
  return "Open a URL";
}

function actionKey(action: WorkspaceAction, index: number): string {
  if ("command" in action) return `cmd-${index}-${action.command}`;
  if ("bench" in action) return `bench-${index}-${action.bench}`;
  if ("app" in action) return `app-${index}-${action.app}`;
  return `url-${index}-${action.url}`;
}

function appIdValue(app: AppId): string {
  return app.kind === "exe" ? app.path : app.id;
}

function ActionAdder({ kind, benches, disabled, onAdd, onClose }: {
  kind: ActionKind;
  benches: string[];
  disabled: boolean;
  onAdd: (action: WorkspaceAction) => void;
  onClose: () => void;
}) {
  const { platform } = useHost();
  const ids = useId();
  const [command, setCommand] = useState("");
  const [bench, setBench] = useState(benches[0] ?? "");
  const [url, setUrl] = useState("");
  const [app, setApp] = useState("");
  const [problem, setProblem] = useState<string | null>(null);

  if (kind === "app" && platform === "macos") {
    return (
      <div className="ws-act-adder">
        <AppPicker
          platform={platform}
          title="Open an app"
          onClose={onClose}
          onPick={(label, app) => {
            onAdd({ app: appIdValue(app), label });
          }}
        />
      </div>
    );
  }

  const submit = () => {
    if (disabled) return;
    if (kind === "command") {
      const value = command.trim();
      if (!value) {
        setProblem("Enter a command to run.");
        return;
      }
      onAdd({ command: value });
      return;
    }
    if (kind === "bench") {
      const value = bench.trim();
      if (!value) {
        setProblem("Choose a Bench to switch to.");
        return;
      }
      onAdd({ bench: value });
      return;
    }
    if (kind === "app") {
      const value = app.trim();
      if (!value) {
        setProblem("Enter the app’s name or bundle ID on your Mac.");
        return;
      }
      onAdd({ app: value });
      return;
    }
    const issue = actionUrlProblem(url);
    if (issue) {
      setProblem(issue);
      return;
    }
    onAdd({ url: url.trim() });
  };

  return (
    <form
      className="ws-act-adder"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.stopPropagation();
          onClose();
        }
      }}
    >
      {kind === "command" && (
        <div className="ws-field">
          <label htmlFor={`${ids}-cmd`}>Command</label>
          <input
            id={`${ids}-cmd`}
            type="text"
            className="mono"
            value={command}
            placeholder='shortcuts run "Focus: Mail"'
            aria-describedby={`${ids}-cmd-help`}
            autoFocus
            disabled={disabled}
            onChange={(event) => {
              setCommand(event.currentTarget.value);
              setProblem(null);
            }}
          />
          <small id={`${ids}-cmd-help`} className="ws-muted">Runs with sh -c, one at a time, with a 60-second limit.</small>
        </div>
      )}
      {kind === "bench" && (
        <div className="ws-field">
          <label htmlFor={`${ids}-bench`}>Bench</label>
          {benches.length > 0 ? (
            <select
              id={`${ids}-bench`}
              value={bench}
              aria-describedby={`${ids}-bench-help`}
              autoFocus
              disabled={disabled}
              onChange={(event) => {
                setBench(event.currentTarget.value);
                setProblem(null);
              }}
            >
              {benches.map((name) => (
                <option key={name} value={name}>{name}</option>
              ))}
            </select>
          ) : (
            <input
              id={`${ids}-bench`}
              type="text"
              value={bench}
              placeholder="Inbox zero"
              aria-describedby={`${ids}-bench-help`}
              autoFocus
              disabled={disabled}
              onChange={(event) => {
                setBench(event.currentTarget.value);
                setProblem(null);
              }}
            />
          )}
          <small id={`${ids}-bench-help`} className="ws-muted">
            {benches.length > 0
              ? "Opens anything missing; leaves open windows where they are."
              : "No Benches saved yet. Enter a Bench name or create one on Benches."}
          </small>
        </div>
      )}
      {kind === "app" && (
        <div className="ws-field">
          <label htmlFor={`${ids}-app`}>The app’s name or bundle ID on your Mac</label>
          <input
            id={`${ids}-app`}
            type="text"
            className="mono"
            value={app}
            autoComplete="off"
            spellCheck={false}
            autoFocus
            disabled={disabled}
            onChange={(event) => {
              setApp(event.currentTarget.value);
              setProblem(null);
            }}
          />
        </div>
      )}
      {kind === "url" && (
        <div className="ws-field">
          <label htmlFor={`${ids}-url`}>URL</label>
          <input
            id={`${ids}-url`}
            type="text"
            className="mono"
            value={url}
            placeholder="https://example.com"
            autoFocus
            disabled={disabled}
            onChange={(event) => {
              setUrl(event.currentTarget.value);
              setProblem(null);
            }}
          />
        </div>
      )}
      {problem && <p className="ws-act-error" role="alert">{problem}</p>}
      <div className="ws-actions">
        <button type="submit" className="btn primary sm" disabled={disabled}>Add</button>
        <button type="button" className="btn sm" disabled={disabled} onClick={onClose}>Cancel</button>
      </div>
    </form>
  );
}

function ActionRow({ action, index, total, result, disabled, dropping, onDragStart, onDragOver, onDrop, onDragEnd, onMove, onRemove }: {
  action: WorkspaceAction;
  index: number;
  total: number;
  result: ActionResult | null;
  disabled: boolean;
  dropping: boolean;
  onDragStart: () => void;
  onDragOver: () => void;
  onDrop: () => void;
  onDragEnd: () => void;
  onMove: (to: number) => void;
  onRemove: () => void;
}) {
  const title = actionTitle(action);
  const onKeyDown = (event: KeyboardEvent<HTMLLIElement>) => {
    if (!event.altKey || disabled) return;
    if (event.key === "ArrowUp" && index > 0) {
      event.preventDefault();
      onMove(index - 1);
    } else if (event.key === "ArrowDown" && index < total - 1) {
      event.preventDefault();
      onMove(index + 1);
    }
  };

  const detail = () => {
    if ("bench" in action) return <small>Opens anything missing; leaves open windows where they are</small>;
    if ("command" in action) return <small><code>{action.command}</code></small>;
    if ("url" in action) return <small><code>{action.url}</code></small>;
    if (action.label && action.label !== action.app) return <small><code>{action.app}</code></small>;
    return null;
  };

  return (
    <li
      className={`ws-act${result && !result.ok ? " bad" : ""}${dropping ? " drop" : ""}`}
      tabIndex={0}
      aria-label={`${title}, action ${index + 1} of ${total}`}
      draggable={!disabled}
      onKeyDown={onKeyDown}
      onDragStart={(event) => {
        onDragStart();
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", String(index));
      }}
      onDragOver={(event) => {
        event.preventDefault();
        onDragOver();
      }}
      onDrop={(event) => {
        event.preventDefault();
        onDrop();
      }}
      onDragEnd={onDragEnd}
    >
      <span className="ws-act-grip" aria-hidden="true"><Grip /></span>
      <span className="ws-act-icon" aria-hidden="true"><Icon name={actionIcon(action)} /></span>
      <span className="ws-act-body">
        <strong>{title}</strong>
        {result && !result.ok ? (
          <>
            {("command" in action || "url" in action) && detail()}
            <small className="ws-act-result bad" role="status">
              <Icon name="warn" /> Failed · {result.message}
            </small>
          </>
        ) : (
          <>
            {detail()}
            {result?.ok && (
              <small className="ws-act-result ok" role="status">
                <Icon name="check" /> {result.message}
              </small>
            )}
          </>
        )}
      </span>
      <button
        type="button"
        className="icon-btn"
        aria-label={`Remove ${title}`}
        disabled={disabled}
        onClick={onRemove}
      >
        <Icon name="x" />
      </button>
    </li>
  );
}

function ActionSection({ heading, workspace, trigger, actions, results, benches, disabled, edit }: {
  heading: string;
  workspace: string;
  trigger: ActionTrigger;
  actions: WorkspaceAction[];
  results: (ActionResult | null)[];
  benches: string[];
  disabled: boolean;
  edit: (edit: WorkspaceEdit) => void;
}) {
  const [menuOpen, setMenuOpen] = useState(false);
  const [adding, setAdding] = useState<ActionKind | null>(null);
  const [dropIndex, setDropIndex] = useState<number | null>(null);
  const dragFrom = useRef<number | null>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (event: MouseEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) setMenuOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [menuOpen]);

  const reorder = (from: number, to: number) => {
    if (!disabled && from !== to && from >= 0 && to >= 0 && from < actions.length && to < actions.length) {
      edit({ kind: "reorderAction", name: workspace, trigger, from, to });
    }
  };

  return (
    <section className="ws-card ws-act-sec" aria-label={heading}>
      <h3>{heading}</h3>
      {actions.length > 0 && (
        <ol className="ws-act-list">
          {actions.map((action, index) => (
            <ActionRow
              key={actionKey(action, index)}
              action={action}
              index={index}
              total={actions.length}
              result={results[index] ?? null}
              disabled={disabled}
              dropping={dropIndex === index}
              onDragStart={() => { dragFrom.current = index; }}
              onDragOver={() => { if (dragFrom.current !== null) setDropIndex(index); }}
              onDrop={() => {
                if (dragFrom.current !== null) reorder(dragFrom.current, index);
                dragFrom.current = null;
                setDropIndex(null);
              }}
              onDragEnd={() => {
                dragFrom.current = null;
                setDropIndex(null);
              }}
              onMove={(to) => reorder(index, to)}
              onRemove={() => edit({ kind: "removeAction", name: workspace, trigger, index })}
            />
          ))}
        </ol>
      )}
      {adding ? (
        <ActionAdder
          kind={adding}
          benches={benches}
          disabled={disabled}
          onClose={() => setAdding(null)}
          onAdd={(action) => {
            edit({ kind: "addAction", name: workspace, trigger, action });
            setAdding(null);
          }}
        />
      ) : (
        <div
          className="ws-act-menu"
          ref={menuRef}
          onKeyDown={(event) => {
            if (event.key === "Escape" && menuOpen) {
              event.stopPropagation();
              setMenuOpen(false);
            }
          }}
        >
          <button
            type="button"
            className="btn sm"
            disabled={disabled}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            onClick={() => setMenuOpen((open) => !open)}
          >
            <Icon name="plus" />
            Add action
          </button>
          {menuOpen && (
            <div className="pop ws-act-pop" role="menu">
              {MENU_ITEMS.map((item) => (
                <button
                  key={item.kind}
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setMenuOpen(false);
                    setAdding(item.kind);
                  }}
                >
                  <Icon name={item.icon} />
                  {item.label}
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    </section>
  );
}

export default function WorkspaceActions({ row, status, benches, disabled, edit }: {
  row: NamedWorkspace;
  status: ManagementStatus;
  benches: string[];
  disabled: boolean;
  edit: (edit: WorkspaceEdit) => void;
}) {
  const { platform } = useHost();
  const runs = platform === "macos";
  const results = status.actionResults?.[row.name];
  return (
    <>
      {!runs && <p className="ws-muted ws-act-note">Workspace actions run on macOS.</p>}
      <ActionSection
        heading={`When you switch to ${row.name}`}
        workspace={row.name}
        trigger="enter"
        actions={row.enter}
        results={results?.enter ?? []}
        benches={benches}
        disabled={disabled}
        edit={edit}
      />
      <ActionSection
        heading={`When you leave ${row.name}`}
        workspace={row.name}
        trigger="leave"
        actions={row.leave}
        results={results?.leave ?? []}
        benches={benches}
        disabled={disabled}
        edit={edit}
      />
      {runs && (
        <p className="ws-muted ws-act-note">
          Actions run top to bottom after focus settles for 300 ms, leave before enter. None run while paused or off, and switches made while they run, including by a Bench they start, run no more actions.
        </p>
      )}
    </>
  );
}
