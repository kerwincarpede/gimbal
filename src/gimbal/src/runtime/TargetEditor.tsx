import { useEffect, useState } from "react";
import { runtime } from "./api";
import {
  APP_ID_KINDS,
  PLATFORMS,
  PLATFORM_NAMES,
  blankTarget,
  targetProblem,
  type AppId,
  type CommandSpec,
  type EnvVar,
  type Platform,
  type PlatformTargets,
  type Target,
} from "./types";
import "./runtime.css";

const TYPE_NAMES: Record<Target["type"], string> = {
  unavailable: "Not available",
  app: "Application",
  folder: "Folder",
  url: "URL",
  command: "Command",
};
const APP_KIND_NAMES: Record<AppId["kind"], string> = {
  bundleId: "Bundle ID",
  exe: "Executable path",
  aumid: "App User Model ID",
  desktopId: "Desktop entry ID",
};

interface Props {
  value: PlatformTargets;
  onChange: (value: PlatformTargets) => void;
  /** The platform tab shown. Pass it with `onPlatformChange` to keep the tab across actions. */
  platform?: Platform;
  onPlatformChange?: (platform: Platform) => void;
}

/** Edits one action's target on each platform. Shared by leader menus and workspace profiles. */
export default function TargetEditor({ value, onChange, platform: shown, onPlatformChange }: Props) {
  const [own, setOwn] = useState<Platform>("macos");
  const platform = shown ?? own;
  const setPlatform = (next: Platform) => {
    setOwn(next);
    onPlatformChange?.(next);
  };
  const target = value[platform];
  const set = (next: Target) => onChange({ ...value, [platform]: next });
  const problem = targetProblem(target, platform);

  return (
    <fieldset className="target-editor">
      <legend>Targets</legend>
      <div role="tablist" className="seg" aria-label="Platform">
        {PLATFORMS.map((p) => (
          <button key={p} role="tab" type="button" aria-selected={p === platform} onClick={() => setPlatform(p)}>
            {PLATFORM_NAMES[p]}
          </button>
        ))}
      </div>
      <label>
        Type
        <select value={target.type} onChange={(e) => set(blankTarget(e.target.value as Target["type"], platform))}>
          {(Object.keys(TYPE_NAMES) as Target["type"][]).map((t) => (
            <option key={t} value={t}>
              {TYPE_NAMES[t]}
            </option>
          ))}
        </select>
      </label>
      {target.type === "app" && <AppFields platform={platform} app={target.app} onChange={(app) => set({ type: "app", app })} />}
      {target.type === "folder" && (
        <label>
          Folder
          <input value={target.path} onChange={(e) => set({ type: "folder", path: e.target.value })} />
        </label>
      )}
      {target.type === "url" && (
        <label>
          URL
          <input
            value={target.url}
            placeholder="https://example.com or raycast://…"
            onChange={(e) => set({ type: "url", url: e.target.value })}
          />
        </label>
      )}
      {target.type === "command" && (
        <CommandFields key={platform} command={target.command} onChange={(command) => set({ type: "command", command })} />
      )}
      {problem && <p className="field-problem">{problem}</p>}
    </fieldset>
  );
}

function AppFields({ platform, app, onChange }: { platform: Platform; app: AppId; onChange: (app: AppId) => void }) {
  const value = app.kind === "exe" ? app.path : app.id;
  const make = (kind: AppId["kind"], text: string): AppId => (kind === "exe" ? { kind, path: text } : { kind, id: text });
  return (
    <>
      {APP_ID_KINDS[platform].length > 1 && (
        <label>
          Identify by
          <select value={app.kind} onChange={(e) => onChange(make(e.target.value as AppId["kind"], value))}>
            {APP_ID_KINDS[platform].map((k) => (
              <option key={k} value={k}>
                {APP_KIND_NAMES[k]}
              </option>
            ))}
          </select>
        </label>
      )}
      <label>
        {APP_KIND_NAMES[app.kind]}
        <input value={value} onChange={(e) => onChange(make(app.kind, e.target.value))} />
      </label>
    </>
  );
}

/** Parses `NAME=value` lines, skipping blank ones. */
function parseEnv(text: string): EnvVar[] {
  return text
    .split("\n")
    .filter((line) => line)
    .map((line) => {
      const at = line.indexOf("=");
      return at < 0 ? { name: line, value: "" } : { name: line.slice(0, at), value: line.slice(at + 1) };
    });
}

function formatEnv(env: EnvVar[]): string {
  return env.map((v) => `${v.name}=${v.value}`).join("\n");
}

function sameEnv(a: EnvVar[], b: EnvVar[]): boolean {
  return a.length === b.length && a.every((v, i) => v.name === b[i].name && v.value === b[i].value);
}

function CommandFields({ command, onChange }: { command: CommandSpec; onChange: (c: CommandSpec) => void }) {
  const [trusted, setTrusted] = useState(false);
  const [envText, setEnvText] = useState(() => formatEnv(command.env));
  // Another command was loaded into this editor (a different action, a
  // platform tab, a reload): show its variables, not the last ones typed.
  if (!sameEnv(parseEnv(envText), command.env)) setEnvText(formatEnv(command.env));
  const base = { cwd: command.cwd, env: command.env, timeoutMs: command.timeoutMs, maxOutputBytes: command.maxOutputBytes };

  useEffect(() => {
    let current = true;
    runtime({ kind: "isTrusted", command })
      .then((t) => current && setTrusted(t))
      .catch(() => current && setTrusted(false));
    return () => {
      current = false;
    };
  }, [command]);

  const toggleTrust = (next: boolean) => {
    runtime({ kind: "setTrust", command, trusted: next })
      .then(setTrusted)
      .catch(() => setTrusted(false));
  };

  return (
    <>
      <label>
        Run as
        <select
          value={command.mode}
          onChange={(e) =>
            onChange(e.target.value === "shell" ? { ...base, mode: "shell", script: "" } : { ...base, mode: "argv", program: "", args: [] })
          }
        >
          <option value="argv">Program and arguments</option>
          <option value="shell">Shell script</option>
        </select>
      </label>
      {command.mode === "argv" ? (
        <>
          <label>
            Program
            <input value={command.program} onChange={(e) => onChange({ ...command, program: e.target.value })} />
          </label>
          <label>
            Arguments, one per line
            <textarea
              value={command.args.join("\n")}
              onChange={(e) => onChange({ ...command, args: e.target.value ? e.target.value.split("\n") : [] })}
            />
          </label>
        </>
      ) : (
        <label>
          Script
          <textarea value={command.script} onChange={(e) => onChange({ ...command, script: e.target.value })} />
        </label>
      )}
      <label>
        Working folder
        <input value={command.cwd ?? ""} onChange={(e) => onChange({ ...command, cwd: e.target.value || null })} />
      </label>
      <label>
        Environment, one NAME=value per line
        <textarea
          value={envText}
          onChange={(e) => {
            // The raw text is kept, so Enter starts a new line before it parses.
            setEnvText(e.target.value);
            onChange({ ...command, env: parseEnv(e.target.value) });
          }}
        />
      </label>
      <label>
        Timeout (ms)
        <input
          type="number"
          value={command.timeoutMs}
          onChange={(e) => onChange({ ...command, timeoutMs: Number(e.target.value) })}
        />
      </label>
      <label>
        Output kept (bytes)
        <input
          type="number"
          value={command.maxOutputBytes}
          onChange={(e) => onChange({ ...command, maxOutputBytes: Number(e.target.value) })}
        />
      </label>
      <label className="check">
        <input type="checkbox" checked={trusted} onChange={(e) => toggleTrust(e.target.checked)} />
        Trust this command
      </label>
      <p className="hint">Gimbal runs a command only after you trust it. Editing it, or importing it, needs trust again.</p>
    </>
  );
}
