import { useEffect, useId, useRef, useState } from "react";
import { Icon } from "../app/icons";
import { fileManager, hereName } from "../app/platform";
import { APP_ID_HELP, initials, manualAppId, tileTone, useInstalledApps } from "../workspace/apps";
import { sameAppIdentity } from "../workspace/layouts";
import { appIdText } from "../workspace/profile";
import { runtime } from "./api";
import {
  APP_ID_KINDS,
  MAX_URLS,
  PLATFORMS,
  PLATFORM_NAMES,
  blankTarget,
  linksOf,
  linksTarget,
  targetProblem,
  validUrl,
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
  // The picker opens under its field, often at the bottom of a scrolled panel: bring all of it into view.
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    root.current?.scrollIntoView?.({ block: "nearest" });
  }, [apps]);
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
    <div className="adder" ref={root}>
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
              <button type="button" className="app-pick" disabled={added} title={`${app.name} · ${appIdText(app.app)}`} onClick={() => onPick(app.name, app.app)}>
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
  urls: "Websites",
  command: "Command",
};

/** The types the type menu offers: a list of websites is a Website with more addresses. */
const TYPE_CHOICES = (Object.keys(TYPE_NAMES) as Target["type"][]).filter((type) => type !== "urls");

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
  onChange: (target: Target, pickedName?: string) => void;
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
          <select id={`${ids}-type`} value={target.type === "urls" ? "url" : target.type} onChange={(e) => onChange(blankTarget(e.target.value as Target["type"], platform))}>
            {TYPE_CHOICES.map((type) => <option key={type} value={type}>{TYPE_NAMES[type]}</option>)}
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
              <AppPicker platform={platform} title="Choose an app" onClose={() => setPicking(false)} onPick={(name, app) => {
                onChange({ type: "app", app }, name);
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
      {(target.type === "url" || target.type === "urls") && (
        <LinksField links={linksOf(target)} invalid={!!problem} suffix={typeChoice ? "" : ` on ${label}`} onChange={(urls) => onChange(linksTarget(urls))} />
      )}
      {target.type === "command" && <CommandFields command={target.command} onChange={(command) => onChange({ type: "command", command })} />}
      {problem && <p className="msg bad wide">{problem}</p>}
      {here && target.type === "folder" && <p className="faint small wide">It opens in {fileManager(platform)}.</p>}
      {target.type === "urls" && <p className="faint small wide">They open one after another, in this order, as tabs in your browser.</p>}
    </div>
  );
}

/**
 * One website's address, or several opened in order: add, reorder and
 * remove addresses, or paste a list with one address per line.
 */
function LinksField({ links, invalid, suffix, onChange }: { links: string[]; invalid: boolean; suffix: string; onChange: (links: string[]) => void }) {
  const ids = useId();
  const many = links.length > 1;
  const root = useRef<HTMLDivElement>(null);
  // Focus follows a newly added address.
  const added = useRef(false);
  useEffect(() => {
    if (!added.current) return;
    added.current = false;
    const inputs = root.current?.querySelectorAll<HTMLInputElement>("input");
    inputs?.[inputs.length - 1]?.focus();
  }, [links.length]);
  const set = (index: number, value: string) => onChange(links.map((link, i) => (i === index ? value : link)));
  const move = (index: number, by: number) => {
    const next = [...links];
    [next[index], next[index + by]] = [next[index + by], next[index]];
    onChange(next);
  };
  return (
    <div className="field wide links-field" ref={root}>
      <label id={`${ids}-label`} htmlFor={`${ids}-0`}>{many ? "Addresses, opened in this order" : "Address"}{suffix}</label>
      <ol className="links">
        {links.map((link, index) => (
          <li key={index} className="row nowrap">
            {many && <span className="links-n mono" aria-hidden="true">{index + 1}</span>}
            <input
              id={`${ids}-${index}`}
              type="url"
              className="mono"
              value={link}
              aria-label={many ? `Address ${index + 1}` : undefined}
              aria-invalid={invalid && !validUrl(link)}
              placeholder="https://example.com or raycast://…"
              autoComplete="off"
              onChange={(e) => set(index, e.target.value)}
              onPaste={(e) => {
                // A pasted list of addresses, one per line, fills one row each.
                const lines = e.clipboardData.getData("text").split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
                if (lines.length < 2) return;
                e.preventDefault();
                onChange([...links.slice(0, index), ...lines, ...links.slice(index + 1)].filter(Boolean).slice(0, MAX_URLS));
              }}
            />
            {many && (
              <>
                <button type="button" className="icon-btn" aria-label={`Move address ${index + 1} up`} title="Move up" disabled={index === 0} onClick={() => move(index, -1)}><Icon name="chev" className="up" /></button>
                <button type="button" className="icon-btn" aria-label={`Move address ${index + 1} down`} title="Move down" disabled={index === links.length - 1} onClick={() => move(index, 1)}><Icon name="chev" className="down" /></button>
                <button type="button" className="icon-btn" aria-label={`Remove address ${index + 1}`} title="Remove" onClick={() => onChange(links.filter((_, i) => i !== index))}><Icon name="x" /></button>
              </>
            )}
          </li>
        ))}
      </ol>
      <div>
        <button type="button" className="link-btn" disabled={links.length >= MAX_URLS} onClick={() => {
          added.current = true;
          onChange([...links, ""]);
        }}><Icon name="plus" />Add another website</button>
      </div>
    </div>
  );
}

interface OtherProps {
  targets: Record<Platform, Target>;
  /** This computer's platform, which the section leaves out. */
  platform: Platform;
  onChange: (platform: Platform, target: Target) => void;
  className?: string;
}

/**
 * The targets for the other platforms, collapsed until asked for. A copy of Gimbal runs on one
 * platform; these only matter when the configuration is synced or imported onto another.
 */
export function OtherComputers({ targets, platform, onChange, className }: OtherProps) {
  const [open, setOpen] = useState(false);
  const others = PLATFORMS.filter((p) => p !== platform);
  const set = others.filter((p) => targets[p].type !== "unavailable");
  const names = (list: Platform[], joiner: string) =>
    list.length > 1 ? `${list.slice(0, -1).map((p) => PLATFORM_NAMES[p]).join(", ")} ${joiner} ${PLATFORM_NAMES[list[list.length - 1]]}` : PLATFORM_NAMES[list[0]];
  return (
    <div className={`other-computers${className ? ` ${className}` : ""}`}>
      <button type="button" className="link-btn" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? "Hide other computers" : set.length ? `Other computers: set up on ${names(set, "and")}` : "Other computers…"}
      </button>
      {open && (
        <>
          <p className="faint small">Only needed when you sync or import this configuration onto a computer running {names(others, "or")}.</p>
          {others.map((p) => (
            <div key={p} className="plat-block">
              <TargetFields target={targets[p]} platform={p} here={false} onChange={(target) => onChange(p, target)} />
            </div>
          ))}
        </>
      )}
    </div>
  );
}

/** The script and its folder, with the limits under an advanced disclosure. */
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
    </>
  );
}

