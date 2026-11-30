import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import GimbalMark from "../app/GimbalMark";
import { Icon } from "../app/icons";
import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import type { View } from "../app/Toolbar";
import { leader as request } from "../leader/api";
import { recordedKey, suggestedTriggers, triggerPhrase } from "../leader/triggers";
import { DEFAULT_HOLD_MS, newLeader, type Trigger } from "../leader/types";
import { useLeaders } from "../leader/useLeaders";
import { runtime } from "../runtime/api";
import type { PermissionName, Permissions } from "../runtime/types";
import { workspace, type Displays } from "../workspace/api";
import NewWorkspace, { type Start } from "../workspace/NewWorkspace";
import { useWorkspaces } from "../workspace/useWorkspaces";
import "./onboarding.css";

const STEPS = ["Welcome", "Permissions", "Main leader", "First workspace", "Done"];

interface Props {
  /** Setup is over; go to the page given, if any. */
  onDone: (next?: View) => void;
}

/** First-run setup: Welcome, Permissions, Main leader, First workspace, Done. Skip setup is always there. */
export default function FirstRun({ onDone }: Props) {
  const { platform, wayland } = useHost();
  const { config, status, save } = useLeaders();
  const { profiles, change } = useWorkspaces();
  const [displays, setDisplays] = useState<Displays | null>(null);
  const [step, setStep] = useState(0);
  const [permissions, setPermissions] = useState<Permissions | null>(null);
  const [trigger, setTrigger] = useState<Trigger | null>(null);
  const [listening, setListening] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [creating, setCreating] = useState<Start | null>(null);
  const cap = useRef<HTMLButtonElement>(null);
  const main = config?.leaders[0] ?? null;
  const chosen: Trigger = trigger ?? main?.trigger ?? suggestedTriggers(platform, !!status?.nativeInput, status?.suggestions ?? [])[0] ?? { key: "", mode: "shortcut", holdMs: DEFAULT_HOLD_MS };

  useEffect(() => {
    workspace({ kind: "displays" }).then(setDisplays).catch(() => {});
    const check = () => runtime({ kind: "permissions" }).then(setPermissions).catch(() => {});
    void check();
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, []);

  useEffect(() => {
    if (!listening) return;
    cap.current?.focus();
    return () => void request({ kind: "recordTrigger", enabled: false }).catch(() => {});
  }, [listening]);

  /** Saves the main leader with the chosen key, which also writes the configuration file. Resolves to its ID. */
  const keep = async (): Promise<string | null> => {
    if (!config) return null;
    const first = main ? { ...main, trigger: chosen } : { ...newLeader("Main"), trigger: chosen };
    const ok = await save({ leaders: [first, ...config.leaders.slice(1)] });
    if (!ok) setMessage("Gimbal couldn't save your leader. Check the key, or skip setup and set it up in Leader Cuts.");
    return ok ? first.id : null;
  };

  const finish = async (next?: View) => {
    // Saving makes the configuration exist, so setup doesn't show again. A
    // key is only kept once the user chose one; skipping invents nothing.
    if (!(step >= 3 && (await keep())) && config) await save(config);
    onDone(next);
  };

  const record = (event: KeyboardEvent) => {
    if (!listening || event.repeat) return;
    event.preventDefault();
    if (event.code === "Escape") {
      setListening(false);
      return;
    }
    const mode = chosen.mode;
    const key = recordedKey(event, mode);
    if (!key || (key === "MetaRight" && !status?.defaultTrigger)) {
      if (/^(Shift|Control|Alt|Meta)/.test(event.code) && mode === "shortcut") return;
      setMessage(mode === "shortcut" ? "Press the main key of the shortcut while holding any modifiers." : "Use Tab, Space or F1 to F12, or choose a shortcut below.");
      return;
    }
    setTrigger({ ...chosen, key });
    setMessage(null);
    setListening(false);
  };

  const allow = (which: PermissionName) => {
    runtime({ kind: "openPermission", which })
      .then(() => runtime({ kind: "permissions" }).then(setPermissions))
      .catch((e: unknown) => setMessage(String(e)));
  };

  const permRow = (which: PermissionName, title: string, text: string) => (
    <div className="perm">
      <div>
        <b>{title}</b>
        <small>{text}</small>
      </div>
      {permissions?.[which] === "allowed" ? <span className="pill ok"><Icon name="check" />Allowed</span> : <button type="button" className="btn sm" onClick={() => allow(which)}>Allow…</button>}
    </div>
  );

  const phrase = triggerPhrase(chosen, platform);
  let body;
  switch (step) {
    case 0:
      body = (
        <div className="ob-card center">
          <div className="ob-mark"><GimbalMark size={132} /></div>
          <h2>Welcome to Gimbal</h2>
          <p>Gimbal opens the apps, folders and websites for each project, puts their windows where they belong, and gives you keys to reach all of it.</p>
          <p className="faint small">Setup takes about a minute.</p>
        </div>
      );
      break;
    case 1:
      body = platform === "macos" ? (
        <div className="ob-card">
          <h2>Two permissions on macOS</h2>
          <p>macOS asks you to allow these in System Settings. You can also do it later in Settings.</p>
          {permRow("accessibility", "Accessibility", "Lets Gimbal move and resize windows.")}
          {permRow("inputMonitoring", "Input Monitoring", "Lets Gimbal notice when you tap or hold a leader key.")}
          {message && <p className="msg bad" role="alert">{message}</p>}
        </div>
      ) : platform === "linux" && wayland ? (
        <div className="ob-card">
          <h2>Approve one shortcut</h2>
          <p>On Wayland, your desktop asks before Gimbal registers a shortcut. Approve it when the prompt appears. Tap and Hold need an X11 session.</p>
        </div>
      ) : (
        <div className="ob-card">
          <h2>Nothing to allow</h2>
          <p>{platform === "windows" ? "Windows doesn't need extra permissions. Windows running as administrator can't be moved, and Gimbal tells you when that happens." : "X11 doesn't need extra permissions. Tap, Hold and shortcuts all work here."}</p>
        </div>
      );
      break;
    case 2:
      body = (
        <div className="ob-card">
          <h2>Choose your main leader</h2>
          <p>Press it anywhere to open your main menu. Pick a key you rarely use on its own.</p>
          <div className="trig-key">
            <button
              ref={cap}
              type="button"
              className={`kc xl${listening ? " listening" : ""}${chosen.key ? "" : " empty"}`}
              aria-label={listening ? "Listening. Press the key you want. Esc to stop." : `Main leader: ${phrase}. Click, then press a key.`}
              onClick={() => request({ kind: "recordTrigger", enabled: true }).then(() => setListening(true)).catch((e: unknown) => setMessage(String(e)))}
              onKeyDown={record}
              onBlur={() => setListening(false)}
            >
              {listening ? "…" : chosen.key ? keyLabel(chosen.key, platform) : "—"}
            </button>
            <p className="trig-note" role="status">{listening ? "Press the key you want. Esc to stop." : `${phrase} · click the key to choose another`}</p>
          </div>
          {message && <p className="msg bad" role="alert">{message}</p>}
          <p className="engrave">Suggestions</p>
          <div className="sugg">
            {suggestedTriggers(platform, !!status?.nativeInput, status?.suggestions ?? []).map((suggestion) => {
              const on = suggestion.key === chosen.key && suggestion.mode === chosen.mode;
              return (
                <button key={`${suggestion.mode}-${suggestion.key}`} type="button" className="tmpl" aria-pressed={on} onClick={() => {
                  setTrigger(suggestion);
                  setMessage(null);
                }}>
                  <b>{triggerPhrase(suggestion, platform)}</b>
                  <small>{suggestion.mode === "tap" ? "Tap" : suggestion.mode === "hold" ? "Hold" : "Shortcut"}</small>
                </button>
              );
            })}
          </div>
          <p className="faint small">You can add a second leader later, such as holding Tab, with a menu of its own.</p>
        </div>
      );
      break;
    case 3:
      body = (
        <div className="ob-card">
          <h2>Make your first workspace</h2>
          <p>Start from the apps you have open right now, or start blank. You can change everything later.</p>
          <div className="sugg">
            <button type="button" className="tmpl" onClick={() => setCreating("capture")}>
              <b>From what's open now</b>
              <small>Keep your windows where they are</small>
            </button>
            <button type="button" className="tmpl" onClick={() => setCreating("blank")}>
              <b>Start blank</b>
              <small>Pick everything yourself</small>
            </button>
          </div>
        </div>
      );
      break;
    default:
      body = (
        <div className="ob-card center">
          <div className="ob-mark"><GimbalMark size={96} /></div>
          <h2>You're set</h2>
          <p>{chosen.key ? `${chosen.mode === "shortcut" ? `Press ${phrase}` : phrase} anywhere to open your menu.` : "Add a key in Leader Cuts to open your menu from anywhere."}</p>
          {message && <p className="msg bad" role="alert">{message}</p>}
          <div className="row">
            <button type="button" className="btn" disabled={!chosen.key} onClick={() => void keep().then((id) => {
              if (id) void request({ kind: "open", leaderId: id }).catch(() => {});
            })}>Try it now</button>
            <button type="button" className="btn signal" onClick={() => void finish("workspaces")}>Go to workspaces</button>
          </div>
        </div>
      );
  }

  return (
    <section className="sheet" aria-label="Set up Gimbal">
      <div className="ob-rail" aria-label={`Step ${step + 1} of ${STEPS.length}: ${STEPS[step]}`}>
        {STEPS.map((label, index) => (
          <div key={label} className={index <= step ? "on" : undefined}>
            <span className={`tick${index <= step ? " on" : ""}`}><i /></span>
            <span>{label}</span>
          </div>
        ))}
      </div>
      <div className="ob-body" key={step}>{body}</div>
      <div className="ob-foot">
        {step < 4 ? <button type="button" className="link-btn" onClick={() => void finish()}>Skip setup</button> : <span />}
        {step > 0 && step < 4 && <button type="button" className="btn" onClick={() => setStep(step - 1)}>Back</button>}
        {step === 3 && <button type="button" className="btn ghost" onClick={() => setStep(4)}>Not now</button>}
        {step < 3 && (
          <button type="button" className="btn signal" disabled={step === 2 && !chosen.key} onClick={() => {
            if (step === 2) {
              void keep().then((id) => {
                if (id) setStep(3);
              });
              return;
            }
            setStep(step + 1);
          }}>
            {step === 0 ? "Get started" : "Continue"}
          </button>
        )}
      </div>
      {creating && (
        <NewWorkspace
          profiles={profiles}
          displays={displays}
          start={creating}
          onClose={() => setCreating(null)}
          onCreate={(profile) => {
            change((list) => [...list, profile]);
            setCreating(null);
            setStep(4);
          }}
        />
      )}
    </section>
  );
}
