import { useEffect, useId, useState } from "react";
import { Icon } from "../app/icons";
import { fileManager, hereName } from "../app/platform";
import { Switch } from "../app/controls";
import { APP_ID_HELP, initials, manualAppId, tileTone, useInstalledApps } from "../workspace/apps";
import { sameAppIdentity } from "../workspace/layouts";
import { appIdText } from "../workspace/profile";
import { runtime } from "./api";
import {
  APP_ID_KINDS,
  PLATFORM_NAMES,
  blankTarget,
  targetProblem,
  type AppId,
  type CommandSpec,
  type Platform,
  type Target,
} from "./types";
import "./runtime.css";

/** An app's initials on a coloured tile. */
export function AppTile({ name, size = 28 }: { name: string; size?: number }) {
  return (
    <span className={`tile t${tileTone(name)}`} style={{ width: size, height: size, fontSize: Math.round(size * 0.44) }} aria-hidden="true">
      {initials(name)}
    </span>
  );
}

/** "Not trusted yet" or "Trusted", with the switch that changes it. */
export function TrustRow({ command, onTrusted, plain }: { command: CommandSpec; onTrusted?: (trusted: boolean) => void; plain?: boolean }) {
  const [trusted, setTrusted] = useState(false);
  useEffect(() => {
    let current = true;
    runtime({ kind: "isTrusted", command })
      .then((next) => {
        if (!current) return;
        setTrusted(next);
        onTrusted?.(next);
      })
      .catch(() => current && setTrusted(false));
    return () => {
      current = false;
    };
    // The callback is a notification only; the command decides when to ask.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [command]);
  const toggle = (next: boolean) => {
    runtime({ kind: "setTrust", command, trusted: next })
      .then((now) => {
        setTrusted(now);
        onTrusted?.(now);
      })
      .catch(() => setTrusted(false));
  };
  return (
    <div className={`trust${trusted ? " on" : ""}${plain ? " plain" : ""}`}>
      <Icon name="shield" />
      <p>
        {trusted ? <><b>Trusted.</b> Gimbal runs this exactly as written. Editing it turns trust off.</> : <><b>Not trusted yet.</b> Gimbal only runs commands you trust. Editing a command turns trust off again.</>}
      </p>
      <Switch label="Trust this command" checked={trusted} onChange={toggle} />
    </div>
  );
}

interface PickerProps {
  platform: Platform;
  title: string;
  /** Apps already in the list, shown as added. */
  taken?: AppId[];
  onPick: (name: string, app: AppId) => void;
  onClose: () => void;
}

/** A searchable picker of installed apps, with a small link to enter an ID by hand. */
export function AppPicker({ platform, title, taken = [], onPick, onClose }: PickerProps) {
  const apps = useInstalledApps();
  const [query, setQuery] = useState("");
  const [manual, setManual] = useState(false);
  const [id, setId] = useState("");
  const [name, setName] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const ids = useId();
  const q = query.trim().toLowerCase();
  const shown = (apps ?? []).filter((app) => app.name.toLowerCase().includes(q));
  const addManual = () => {
    const app = manualAppId(id, platform);
    const issue = targetProblem({ type: "app", app }, platform);
    if (issue || !name.trim()) {
      setProblem(issue ?? "Give the app a name.");
      return;
    }
    onPick(name.trim(), app);
  };
  return (
    <div className="adder">
      <div className="adder-head">
        <b>{title}</b>
        <button type="button" className="icon-btn" aria-label="Close" onClick={onClose}><Icon name="x" /></button>
      </div>
      <div className="search">
        <Icon name="search" />
        <input type="search" aria-label="Search apps" placeholder={`Search apps on ${hereName(platform)}`} value={query} autoFocus onChange={(e) => setQuery(e.target.value)} />
      </div>
      <ul className="app-grid" aria-label="Installed apps">
        {apps === null && <li className="faint">Looking for apps…</li>}
        {apps !== null && !shown.length && (
          <li className="faint">{apps.length ? `No apps match “${query}”. Try another name, or enter an app ID by hand.` : "Gimbal couldn't list the apps here. Enter an app ID by hand."}</li>
        )}
        {shown.map((app) => {
          const added = taken.some((other) => sameAppIdentity(other, app.app));
          return (
            <li key={`${app.name}-${appIdText(app.app)}`}>
              <button type="button" className="app-pick" disabled={added} title={appIdText(app.app)} onClick={() => onPick(app.name, app.app)}>
                <AppTile name={app.name} size={24} />
                <span>{app.name}</span>
                {added && <small>Added</small>}
              </button>
            </li>
          );
        })}
      </ul>
      <div>
        <button type="button" className="link-btn" aria-expanded={manual} onClick={() => setManual(!manual)}>Enter an app ID by hand</button>
      </div>
      {manual && (
        <div className="adder-grid">
          <div className="field">
            <label htmlFor={`${ids}-id`}>{APP_ID_HELP[platform]}</label>
            <input id={`${ids}-id`} type="text" className="mono" value={id} autoComplete="off" onChange={(e) => setId(e.target.value)} />
          </div>
          <div className="field">
            <label htmlFor={`${ids}-name`}>Name</label>
            <input id={`${ids}-name`} type="text" value={name} autoComplete="off" onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="row">
            <button type="button" className="btn ink" onClick={addManual}>Add app</button>
            {problem && <p className="msg bad" role="alert">{problem}</p>}
          </div>
        </div>
      )}
    </div>
  );
}

const TYPE_NAMES: Record<Target["type"], string> = {
  unavailable: "Not set up",
  app: "App",
  folder: "Folder",
  url: "Website",
  command: "Command",
};

const APP_KIND_NAMES: Record<AppId["kind"], string> = {
  bundleId: "Bundle ID",
  exe: "Path to the .exe",
  aumid: "App ID",
  desktopId: "Desktop entry ID",
};

interface FieldsProps {
  target: Target;
  platform: Platform;
  /** This computer: offers the app picker and the folder chooser. */
  here: boolean;
  onChange: (target: Target) => void;
  /** Let the user choose what kind of target this is. */
  typeChoice?: boolean;
}

/** Edits one platform's target: an app, a folder, a website or a command. */
export function TargetFields({ target, platform, here, onChange, typeChoice = true }: FieldsProps) {
  const ids = useId();
  const [picking, setPicking] = useState(false);
  const problem = targetProblem(target, platform);
  const label = `${PLATFORM_NAMES[platform]}${here ? " (this computer)" : ""}`;
  return (
    <div className="target-fields">
      {typeChoice && (
        <div className="field">
          <label htmlFor={`${ids}-type`}>{label}</label>
          <select id={`${ids}-type`} value={target.type} onChange={(e) => onChange(blankTarget(e.target.value as Target["type"], platform))}>
            {(Object.keys(TYPE_NAMES) as Target["type"][]).map((type) => <option key={type} value={type}>{TYPE_NAMES[type]}</option>)}
          </select>
        </div>
      )}
      {target.type === "app" && (
        <>
          {APP_ID_KINDS[platform].length > 1 && (
            <div className="field">
              <label htmlFor={`${ids}-kind`}>Identify by</label>
              <select id={`${ids}-kind`} value={target.app.kind} onChange={(e) => {
                const kind = e.target.value as AppId["kind"];
                const text = appIdText(target.app);
                onChange({ type: "app", app: kind === "exe" ? { kind, path: text } : { kind, id: text } as AppId });
              }}>
                {APP_ID_KINDS[platform].map((kind) => <option key={kind} value={kind}>{APP_KIND_NAMES[kind]}</option>)}
              </select>
            </div>
          )}
          <div className="field">
            <label htmlFor={`${ids}-app`}>{APP_KIND_NAMES[target.app.kind]}{typeChoice ? "" : ` on ${label}`}</label>
            <input
              id={`${ids}-app`}
              type="text"
              className="mono"
              value={appIdText(target.app)}
              placeholder={APP_ID_HELP[platform]}
              aria-invalid={!!problem}
              autoComplete="off"
              onChange={(e) => onChange({ type: "app", app: target.app.kind === "exe" ? { kind: "exe", path: e.target.value } : { ...target.app, id: e.target.value } as AppId })}
            />
          </div>
          {here && !picking && <div><button type="button" className="btn sm" onClick={() => setPicking(true)}><Icon name="app" />Choose from your apps…</button></div>}
          {here && picking && (
            <div className="wide">
              <AppPicker platform={platform} title="Choose an app" onClose={() => setPicking(false)} onPick={(_, app) => {
                onChange({ type: "app", app });
                setPicking(false);
              }} />
            </div>
          )}
        </>
      )}
      {target.type === "folder" && (
        <div className="field">
          <label htmlFor={`${ids}-folder`}>Folder{typeChoice ? "" : ` on ${label}`}</label>
          <div className="row nowrap">
            <input id={`${ids}-folder`} type="text" className="mono" value={target.path} aria-invalid={!!problem} placeholder={platform === "windows" ? "C:\\Users\\you\\Projects" : "~/Projects"} autoComplete="off" onChange={(e) => onChange({ type: "folder", path: e.target.value })} />
            {here && (
              <button type="button" className="btn sm" onClick={() => runtime({ kind: "pickFolder" }).then((path) => path && onChange({ type: "folder", path })).catch(() => {})}>
                Choose folder…
              </button>
            )}
          </div>
        </div>
      )}
      {target.type === "url" && (
        <div className="field">
          <label htmlFor={`${ids}-url`}>Address{typeChoice ? "" : ` on ${label}`}</label>
          <input id={`${ids}-url`} type="url" className="mono" value={target.url} aria-invalid={!!problem} placeholder="https://example.com or raycast://…" autoComplete="off" onChange={(e) => onChange({ type: "url", url: e.target.value })} />
        </div>
      )}
      {target.type === "command" && <CommandFields command={target.command} onChange={(command) => onChange({ type: "command", command })} />}
      {problem && <p className="msg bad wide">{problem}</p>}
      {here && target.type === "folder" && <p className="faint small wide">It opens in {fileManager(platform)}.</p>}
    </div>
  );
}

/** The script, its folder and trust, with the limits under an advanced disclosure. */
export function CommandFields({ command, onChange }: { command: CommandSpec; onChange: (command: CommandSpec) => void }) {
  const ids = useId();
  const envText = command.env.map((v) => `${v.name}=${v.value}`).join("\n");
  return (
    <>
      {command.mode === "shell" ? (
        <div className="field wide">
          <label htmlFor={`${ids}-script`}>Command</label>
          <textarea id={`${ids}-script`} value={command.script} placeholder="docker compose up" onChange={(e) => onChange({ ...command, script: e.target.value })} />
        </div>
      ) : (
        <>
          <div className="field">
            <label htmlFor={`${ids}-program`}>Program</label>
            <input id={`${ids}-program`} type="text" className="mono" value={command.program} autoComplete="off" onChange={(e) => onChange({ ...command, program: e.target.value })} />
          </div>
          <div className="field">
            <label htmlFor={`${ids}-args`}>Arguments, one per line</label>
            <textarea id={`${ids}-args`} value={command.args.join("\n")} onChange={(e) => onChange({ ...command, args: e.target.value ? e.target.value.split("\n") : [] })} />
          </div>
        </>
      )}
      <div className="field">
        <label htmlFor={`${ids}-cwd`}>Run in folder (optional)</label>
        <input id={`${ids}-cwd`} type="text" className="mono" value={command.cwd ?? ""} autoComplete="off" onChange={(e) => onChange({ ...command, cwd: e.target.value || null })} />
      </div>
      <details className="wide advanced">
        <summary>Advanced</summary>
        <div className="adder-grid">
          <div className="field">
            <label htmlFor={`${ids}-timeout`}>Stop it after (seconds)</label>
            <input id={`${ids}-timeout`} type="number" min={1} max={3600} value={Math.round(command.timeoutMs / 1000)} onChange={(e) => onChange({ ...command, timeoutMs: Math.max(1, Number(e.target.value)) * 1000 })} />
          </div>
          <div className="field">
            <label htmlFor={`${ids}-output`}>Output kept (KB)</label>
            <input id={`${ids}-output`} type="number" min={0} max={1024} value={Math.round(command.maxOutputBytes / 1024)} onChange={(e) => onChange({ ...command, maxOutputBytes: Math.max(0, Number(e.target.value)) * 1024 })} />
          </div>
          <div className="field wide">
            <label htmlFor={`${ids}-env`}>Environment, one NAME=value per line</label>
            <textarea id={`${ids}-env`} defaultValue={envText} onChange={(e) => onChange({
              ...command,
              env: e.target.value.split("\n").filter(Boolean).map((line) => {
                const at = line.indexOf("=");
                return at < 0 ? { name: line, value: "" } : { name: line.slice(0, at), value: line.slice(at + 1) };
              }),
            })} />
          </div>
          {command.mode === "argv" && <p className="faint small wide">This command runs a program with its arguments, without a shell.</p>}
        </div>
      </details>
      <div className="wide"><TrustRow command={command} plain /></div>
    </>
  );
}

