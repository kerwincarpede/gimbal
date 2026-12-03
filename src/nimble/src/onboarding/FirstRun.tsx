import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import FileText from "../app/FileText";
import Dialog from "../app/Dialog";
import NimbleLogo from "../app/NimbleLogo";
import NimbleMark from "../app/NimbleMark";
import { Icon } from "../app/icons";
import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import type { View } from "../app/Toolbar";
import { leader as request } from "../leader/api";
import { nativeKeyHelp, recordedKey, suggestedTriggers, triggerPhrase, triggerProblem } from "../leader/triggers";
import { DEFAULT_HOLD_MS, newLeader, type Trigger } from "../leader/types";
import { useLeaders } from "../leader/useLeaders";
import { runtime } from "../runtime/api";
import type { PermissionName, Permissions } from "../runtime/types";
import { workspace, type Displays } from "../workspace/api";
import NewWorkspace, { type Start } from "../workspace/NewWorkspace";
import { useWorkspaces } from "../workspace/useWorkspaces";
import { dismissSetup } from "./dismissed";
import { setupSteps, type SetupExisting, type StepId } from "./steps";
import "./onboarding.css";

interface Props {
  /** What existed when setup opened; its steps are skipped. */
  existing?: SetupExisting;
  /** Setup is over, finished or skipped; go to the page given. */
  onDone: (next: View) => void;
}

/**
 * First-run setup in a dialog over the window: Welcome, Permissions (macOS
 * and Wayland only), Main leader, First Bench, Done. Skip setup is on
 * every step before Done, and finishing or skipping is remembered.
 */
export default function FirstRun({ existing, onDone }: Props) {
  const { platform, wayland } = useHost();
  const { config, status, save } = useLeaders();
  const { profiles, change } = useWorkspaces();
  const [displays, setDisplays] = useState<Displays | null>(null);
  const steps = setupSteps(platform, wayland, existing);
  const [step, setStep] = useState<StepId>("welcome");
  // Steps left with Continue; only these can be opened again from the step list.
  const [passed, setPassed] = useState<ReadonlySet<StepId>>(new Set());
  const [direction, setDirection] = useState(1);
  const [permissions, setPermissions] = useState<Permissions | null>(null);
  const [opened, setOpened] = useState(false);
  const [trigger, setTrigger] = useState<Trigger | null>(null);
  const [listening, setListening] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [creating, setCreating] = useState<Start | null>(null);
  const [createdBench, setCreatedBench] = useState(false);
  const destination = createdBench ? "workspaces" : "live-workspaces";
  const [closing, setClosing] = useState(false);
  const cap = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const moved = useRef(false);
  const main = config?.leaders[0] ?? null;
  const suggestions = suggestedTriggers(platform, !wayland && !!status?.nativeInput, status?.suggestions ?? [], status?.hyper);
  const chosen: Trigger = trigger ?? main?.trigger ?? suggestions[0] ?? { key: "", mode: "shortcut", holdMs: DEFAULT_HOLD_MS };
  // The Permissions step can disappear once the platform is known.
  const current = steps.some((s) => s.id === step) ? step : "welcome";
  const index = steps.findIndex((s) => s.id === current);
  const at = (id: StepId) => steps.findIndex((s) => s.id === id);

  useEffect(() => {
    workspace({ kind: "displays" }).then(setDisplays).catch(() => {});
    // macOS grants permissions in System Settings; check again when the user comes back.
    const check = () => runtime({ kind: "permissions" }).then(setPermissions).catch(() => {});
    void check();
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, []);

  // Move focus before paint so the button can receive keys as soon as it shows Listening.
  useLayoutEffect(() => {
    if (listening) cap.current?.focus();
  }, [listening]);

  useEffect(() => {
    if (!listening) return;
    return () => void request({ kind: "recordTrigger", enabled: false }).catch(() => {});
  }, [listening]);

  // A new step moves focus to its heading, so a screen reader reads it next.
  useEffect(() => {
    if (moved.current) heading.current?.focus();
  }, [current]);

  const go = (to: StepId) => {
    moved.current = true;
    setDirection(at(to) >= index ? 1 : -1);
    setMessage(null);
    setStep(to);
  };

  const advance = (to = steps[index + 1]?.id) => {
    if (!to) return;
    setPassed((list) => new Set(list).add(current));
    go(to);
  };

  /** Saves the main leader with the chosen key, which also writes the configuration file. Resolves to its ID. */
  const keep = async (): Promise<string | null> => {
    if (!config) return null;
    const first = main ? { ...main, trigger: chosen } : { ...newLeader("Main"), trigger: chosen };
    const ok = await save({ leaders: [first, ...config.leaders.slice(1)] });
    if (!ok) setMessage("Nimble couldn't save your leader. Check the key, or skip setup and set it up in Leader Cuts.");
    return ok ? first.id : null;
  };

  const finish = async (next: View = "live-workspaces") => {
    if (closing) return;
    setClosing(true);
    // Remembered first, so setup stays closed even when nothing can be saved.
    dismissSetup();
    // Saving makes the configuration exist. A key is only kept once the user
    // chose one; skipping invents nothing and keeps what was saved.
    if (!(index > at("leader") && (await keep())) && config) await save(config);
    onDone(next);
  };

  const record = (event: KeyboardEvent) => {
    if (!listening || event.repeat) return;
    event.preventDefault();
    if (event.code === "Escape") {
      // Esc stops listening; it doesn't close setup.
      event.stopPropagation();
      setListening(false);
      return;
    }
    const mode = chosen.mode;
    const key = recordedKey(event, mode);
    const problem = key && triggerProblem({ ...chosen, key }, platform, wayland, status?.hyper);
    if (!key || problem) {
      if (/^(Shift|Control|Alt|Meta)/.test(event.code) && mode === "shortcut") return;
      setMessage(mode === "shortcut" ? "Press the main key of the shortcut while holding any modifiers." : problem || nativeKeyHelp(platform));
      return;
    }
    setTrigger({ ...chosen, key });
    setMessage(null);
    setListening(false);
  };

  const check = () => {
    runtime({ kind: "permissions" })
      .then((next) => {
        setPermissions(next);
        setMessage(null);
      })
      .catch((e: unknown) => setMessage(String(e)));
  };

  const allow = (which: PermissionName) => {
    setOpened(true);
    runtime({ kind: "openPermission", which })
      .then(() => runtime({ kind: "permissions" }).then(setPermissions))
      .catch((e: unknown) => setMessage(String(e)));
  };

  const permRow = (which: PermissionName, title: string, text: string) => {
    const state = permissions?.[which];
    return (
      <div className="perm">
        <div>
          <b>{title}</b>
          <small>{text}</small>
        </div>
        {state === "allowed" || state === "notNeeded" ? (
          <span className="pill ok"><Icon name="check" />Allowed</span>
        ) : (
          <div className="perm-act">
            {state === "needed" && <span className="pill warn">Not allowed yet</span>}
            <button type="button" className="btn sm" aria-label={`Open System Settings for ${title}`} onClick={() => allow(which)}>Open System Settings</button>
          </div>
        )}
      </div>
    );
  };

  // The notice to come back is only useful while a permission is still needed.
  const waiting = opened && (permissions?.accessibility === "needed" || permissions?.inputMonitoring === "needed");
  const phrase = triggerPhrase(chosen, platform);
  const title = (text: string) => <h3 ref={heading} tabIndex={-1}>{text}</h3>;
  let body;
  switch (current) {
    case "welcome":
      body = (
        <div className="ob-card center">
          <div className="ob-mark"><NimbleLogo size={64} enter /></div>
          {title("Welcome to Nimble")}
          <p>Nimble opens the apps, folders and websites for each project, puts their windows where they belong, and gives you keys to reach all of it.</p>
          <p className="faint small">Setup takes about a minute. Every step is optional: skip it now and set things up whenever you like.</p>
        </div>
      );
      break;
    case "permissions":
      body = platform === "macos" ? (
        <div className="ob-card">
          {title("Two permissions on macOS")}
          <p>Nimble asks for these only when you click. macOS then shows its prompt and opens the right page of System Settings, where you turn Nimble on.</p>
          {permRow("accessibility", "Accessibility", "Lets Nimble move, resize and park windows for Workspaces and Benches. Benches can still open apps, folders and websites without it.")}
          {permRow("inputMonitoring", "Input Monitoring", "Lets Nimble notice when you tap or hold a leader key, such as Right ⌘ or Hold Tab. Shortcut leaders work without it.")}
          {waiting && (
            <div className="perm-back">
              <p className="small" role="status">Come back here once you've turned Nimble on. Nimble checks again when you return.</p>
              <button type="button" className="btn sm" onClick={check}>Check again</button>
            </div>
          )}
          {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
          <p className="faint small">Not now? Continue, and allow them later in Settings → Permissions.</p>
        </div>
      ) : (
        <div className="ob-card">
          {title("Approve one shortcut")}
          <p>On Wayland, your desktop asks before Nimble registers a shortcut. Approve it when the prompt appears. Tap and Hold need an X11 session.</p>
          <p className="faint small">You can check the shortcut later in Settings → Permissions.</p>
        </div>
      );
      break;
    case "leader":
      body = (
        <div className="ob-card">
          {title("Choose your main leader")}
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
          {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
          {chosen.mode !== "shortcut" && chosen.key === "AltRight" && platform !== "macos" && (
            <p className="msg">Assigning Right Alt here can take away AltGr on layouts that use it.</p>
          )}
          <p className="engrave">Suggestions</p>
          <div className="sugg">
            {suggestions.map((suggestion) => {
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
    case "workspace":
      body = (
        <div className="ob-card">
          {title("Make your first Bench")}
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
          <p className="faint small">This is optional. Choose <b>Not now</b> to make one later from Benches.</p>
        </div>
      );
      break;
    default:
      body = (
        <div className="ob-card center">
          <div className="ob-mark"><NimbleMark size={96} enter /></div>
          {title("You're set")}
          <p>{chosen.key ? `${chosen.mode === "shortcut" ? `Press ${phrase}` : phrase} anywhere to open your menu.` : "Add a key in Leader Cuts to open your menu from anywhere."}</p>
          <p>Set up window management in Workspaces.</p>
          {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
          <div className="row">
            <button type="button" className="btn" disabled={!chosen.key} onClick={() => void keep().then((id) => {
              if (id) void request({ kind: "open", leaderId: id }).catch(() => {});
            })}>Try it now</button>
            <button type="button" className="btn ink" disabled={closing} onClick={() => void finish(destination)}>
              {createdBench ? "Go to Benches" : "Go to Workspaces"}
            </button>
          </div>
        </div>
      );
  }

  const last = current === "done";
  const rail = (
    <ol className="ob-steps" aria-label={`Step ${index + 1} of ${steps.length}: ${steps[index].label}`}>
      {steps.map((s, i) => {
        const state = s.id === current ? "current" : passed.has(s.id) ? "done" : "next";
        const inner = (
          <>
            <span className="ob-dot" aria-hidden="true">{state === "done" ? <Icon name="check" /> : i + 1}</span>
            <span className="ob-label">{s.label}</span>
            <span className="visually-hidden">{state === "current" ? ", current step" : state === "done" ? ", completed" : ", not yet"}</span>
          </>
        );
        return (
          <li key={s.id} className={`ob-step ${state}`}>
            {state === "done" ? (
              <button type="button" onClick={() => go(s.id)}>{inner}</button>
            ) : (
              <span aria-current={state === "current" ? "step" : undefined}>{inner}</span>
            )}
          </li>
        );
      })}
    </ol>
  );

  return (
    <>
      <Dialog
        title="Set up Nimble"
        eyebrow={`Step ${index + 1} of ${steps.length}`}
        className="ob"
        onClose={() => void finish(last ? destination : undefined)}
        scrimCloses={false}
        below={rail}
        footer={
          <>
            {last ? <span /> : <button type="button" className="link-btn" disabled={closing} onClick={() => void finish()}>Skip setup</button>}
            {index > 0 && !last && <button type="button" className="btn" onClick={() => go(steps[index - 1].id)}>Back</button>}
            {current === "workspace" && <button type="button" className="btn ghost" onClick={() => advance()}>Not now</button>}
            {index < at("workspace") && (
              <button type="button" className="btn ink" data-autofocus={index === 0 ? true : undefined} disabled={current === "leader" && !chosen.key} onClick={() => {
                if (current === "leader") {
                  void keep().then((id) => {
                    if (id) advance();
                  });
                  return;
                }
                advance();
              }}>
                {index === 0 ? "Get started" : "Continue"}
              </button>
            )}
          </>
        }
      >
        <div className="dlg-body ob-body">
          <div key={current} className="ob-pane" style={{ "--from": `${direction * 18}px` } as CSSProperties}>{body}</div>
        </div>
      </Dialog>
      {creating && (
        <NewWorkspace
          profiles={profiles}
          displays={displays}
          start={creating}
          onClose={() => setCreating(null)}
          onCreate={(profile) => {
            change((list) => [...list, profile]);
            setCreatedBench(true);
            setCreating(null);
            advance("done");
          }}
        />
      )}
    </>
  );
}
