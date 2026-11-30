import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { Fader, Segmented } from "../app/controls";
import { seconds } from "../app/format";
import { Icon } from "../app/icons";
import { keyLabel } from "../app/keys";
import { useOpenSettings } from "../app/openSettings";
import { useHost } from "../app/platform";
import { useToast } from "../app/toast";
import { runtime } from "../runtime/api";
import { TargetFields } from "../runtime/TargetFields";
import { PLATFORMS, type Permissions } from "../runtime/types";
import type { Profile } from "../workspace/api";
import { leader as request } from "./api";
import { KINDS, convertItem, kindOf, labelOf, type Kind } from "./keymap";
import { isNamedKey, isReservedKey, keySpoken, keyText, menuKeyOf } from "./menuKeys";
import HyperSetting from "./HyperSetting";
import { isModifierKey, restorable } from "./navigation";
import { CAPS_LOCK, HINT_RANGE, HOLD_RANGE, MODE_HELP, conflicts, quickKeys, recordedKey, triggerPhrase, triggerProblem } from "./triggers";
import type { HelpMode, HyperStatus, Leader, LeaderStatus, MenuItem, TriggerMode } from "./types";

interface LeaderProps {
  leader: Leader;
  leaders: Leader[];
  status: LeaderStatus | null;
  /** The leader is saved as shown, so Try it opens what you see. */
  saved: boolean;
  onChange: (leader: Leader) => void;
  /** Removes the leader. Without it, as for a leader being added, there is no Remove. */
  onRemove?: () => void;
  /** The control the leader dialogue focuses when it opens. */
  autoFocus?: "name" | "key";
  /**
   * Caps Lock as Hyper as the dialogue holds it until it is confirmed, and
   * what the backend last reported. Without it the switch shows the status.
   */
  hyper?: { status: HyperStatus | undefined; enabled: boolean; error: string | null; onChange: (enabled: boolean) => void };
}

/** A leader's settings, as the leader dialogue shows them: its name, its key, how it opens and its hints. */
export function LeaderSettings({ leader, leaders, status, saved, onChange, onRemove, autoFocus, hyper }: LeaderProps) {
  const hyperStatus = hyper ? hyper.status : status?.hyper;
  const hyperOn = hyper ? hyper.enabled : !!hyperStatus?.enabled;
  const { platform, wayland } = useHost();
  const openSettings = useOpenSettings();
  const toast = useToast();
  const ids = useId();
  const [listening, setListening] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const [permissions, setPermissions] = useState<Permissions | null>(null);
  const cap = useRef<HTMLButtonElement>(null);
  const trigger = leader.trigger;
  const clash = conflicts(leaders).has(leader.id);
  const problem = triggerProblem(trigger, platform);
  const native = status?.nativeInput ?? false;
  const nativeWhy = platform === "linux" && wayland ? "Wayland can't watch for a tapped or held key" : status?.nativeError ?? "Tap and Hold aren't available on this desktop";

  useEffect(() => {
    if (platform !== "macos") return;
    runtime({ kind: "permissions" }).then(setPermissions).catch(() => {});
  }, [platform]);

  useEffect(() => {
    if (!listening) return;
    cap.current?.focus();
    const timer = setTimeout(() => setListening(false), 15_000);
    return () => {
      clearTimeout(timer);
      void request({ kind: "recordTrigger", enabled: false }).catch(() => {});
    };
  }, [listening]);

  const start = () => {
    setMessage(null);
    request({ kind: "recordTrigger", enabled: true })
      .then(() => setListening(true))
      .catch((error: unknown) => setMessage(String(error)));
  };

  const record = (event: KeyboardEvent) => {
    if (!listening) return;
    // While recording, every key is the leader's, Tab and Esc included: keep
    // them from moving focus or closing the dialogue around the keycap.
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    if (event.code === "Escape") {
      setListening(false);
      return;
    }
    const key = recordedKey(event, trigger.mode);
    if (!key || (key === "MetaRight" && !status?.defaultTrigger)) {
      if (trigger.mode !== "shortcut" && (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) && !/^(Shift|Control|Alt|Meta)/.test(event.code)) {
        setMessage("Tap and Hold use one key on its own. Choose Shortcut for a combination.");
      } else if (trigger.mode === "shortcut") {
        if (/^(Shift|Control|Alt|Meta)/.test(event.code)) return;
        setMessage("Press the main key of the shortcut while holding any modifiers.");
      } else {
        setMessage(platform === "macos" ? "Use Tab, Space, F1 to F12 or Right ⌘." : "Use Tab, Space or F1 to F12.");
      }
      return;
    }
    onChange({ ...leader, trigger: { ...trigger, key } });
    setMessage(null);
    setListening(false);
  };

  const setMode = (mode: TriggerMode) => {
    const key = mode === "shortcut" && trigger.key === "MetaRight" ? "" : trigger.key;
    onChange({ ...leader, trigger: { ...trigger, mode, key } });
  };

  const note = !trigger.key
    ? "No key yet. Click the key to record one."
    : trigger.mode === "hold"
      ? `Hold ${keyLabel(trigger.key, platform)} for ${(trigger.holdMs / 1000).toFixed(trigger.holdMs % 100 ? 2 : 1)} s anywhere to open this menu.`
      : `${trigger.mode === "tap" ? "Tap" : "Press"} ${keyLabel(trigger.key, platform)} anywhere to open this menu.`;

  return (
    <>
      <div className="field">
        <label htmlFor={`${ids}-name`}>Leader name</label>
        <input id={`${ids}-name`} type="text" data-autofocus={autoFocus === "name" || undefined} value={leader.name} maxLength={30} autoComplete="off" aria-invalid={!leader.name.trim()} onChange={(e) => onChange({ ...leader, name: e.target.value })} />
        {!leader.name.trim() && <p className="msg bad">Name this leader.</p>}
      </div>
      <div className="trig-key">
        <button
          ref={cap}
          type="button"
          data-autofocus={autoFocus === "key" || undefined}
          className={`kc xl${listening ? " listening" : ""}${clash || problem ? " bad" : ""}${trigger.key ? "" : " empty"}`}
          aria-label={listening ? "Listening. Press the key you want. Esc to stop." : `${leader.name} leader key: ${triggerPhrase(trigger, platform)}. Click, then press a key.`}
          onClick={() => !listening && start()}
          onKeyDown={record}
          onBlur={() => setListening(false)}
        >
          {listening ? "…" : trigger.key ? keyLabel(trigger.key, platform) : "—"}
        </button>
        <p className="trig-note" role="status">{listening ? "Press the key you want. Esc to stop." : note}</p>
      </div>
      {message && <p className="msg bad" role="alert">{message}</p>}
      {clash && <div className="chip-note warn"><Icon name="warn" /><span>Another leader also uses {keyLabel(trigger.key, platform)}. Change one of them.</span></div>}
      {problem && !clash && <div className="chip-note warn"><Icon name="warn" /><span>{problem}</span></div>}
      <div className="field">
        <span className="label">How it opens</span>
        <Segmented<TriggerMode>
          label="How it opens"
          full
          value={trigger.mode}
          onChange={setMode}
          options={[
            { value: "tap", label: "Tap", disabled: native ? undefined : nativeWhy },
            { value: "hold", label: "Hold", disabled: native ? undefined : nativeWhy },
            { value: "shortcut", label: "Shortcut" },
          ]}
        />
      </div>
      <p className="mode-help">{MODE_HELP[trigger.mode]}</p>
      {trigger.mode !== "shortcut" && native && (
        <div className="field">
          <span className="label">Or choose a key</span>
          <div className="row tight quick-keys" role="group" aria-label="Or choose a key">
            {quickKeys(platform, hyperOn && !!hyperStatus?.supported && trigger.mode === "tap").map((key) => (
              <button key={key} type="button" className="btn sm" aria-pressed={trigger.key === key} onClick={() => {
                setMessage(null);
                onChange({ ...leader, trigger: { ...trigger, key } });
              }}>
                {keyLabel(key, platform)}
              </button>
            ))}
          </div>
        </div>
      )}
      {trigger.mode === "hold" && (
        <div className="field">
          <span className="label">Hold for</span>
          <Fader label="Hold for" min={HOLD_RANGE.min} max={HOLD_RANGE.max} step={HOLD_RANGE.step} tick={100} major={500} value={Math.min(HOLD_RANGE.max, Math.max(HOLD_RANGE.min, trigger.holdMs))} onChange={(holdMs) => onChange({ ...leader, trigger: { ...trigger, holdMs } })} />
        </div>
      )}
      <div className="row">
        <button type="button" className="btn" onClick={start} disabled={listening}>{trigger.mode === "shortcut" ? "Change shortcut" : "Change key"}</button>
        <button type="button" className="btn ink" disabled={!saved || !trigger.key} title={saved ? undefined : "Save Leader Cuts to try this leader."} onClick={() => request({ kind: "open", leaderId: leader.id }).catch((e: unknown) => toast(String(e), "warn"))}>
          Try it
        </button>
      </div>
      {!saved && <p className="msg">Save Leader Cuts to try your changes.</p>}
      {platform === "macos" && trigger.mode !== "shortcut" && permissions?.inputMonitoring === "needed" && (
        <div className="chip-note warn"><Icon name="warn" /><span>Tap and Hold need Input Monitoring. <button type="button" className="link-btn" onClick={() => openSettings("permissions")}>Allow it in Settings</button></span></div>
      )}
      {trigger.mode !== "shortcut" && !native && !(platform === "linux" && wayland) && (
        <div className="chip-note warn"><Icon name="warn" /><span>{nativeWhy.replace(/\.$/, "")}. Choose Shortcut to use this leader here.</span></div>
      )}
      {platform === "linux" && wayland && (
        <div className="chip-note"><Icon name="info" /><span>Tap and Hold need X11. Use a shortcut here; your desktop asks you to approve it the first time.</span></div>
      )}
      {platform === "linux" && wayland && status?.portal.state === "unavailable" && (
        <div className="chip-note warn"><Icon name="warn" /><span>Your desktop could not register the shortcuts. Add a desktop shortcut that runs <span className="mono">gimbal --leader</span> to open your first leader.</span></div>
      )}
      {platform === "windows" && trigger.mode !== "shortcut" && (
        <div className="chip-note"><Icon name="info" /><span>Windows running as administrator may ignore keys Gimbal passes back.</span></div>
      )}
      <HyperSetting
        platform={platform}
        hyper={hyperStatus}
        enabled={hyperOn}
        onToggle={(enabled) => hyper?.onChange(enabled)}
        error={hyper?.error}
        trigger={trigger}
        // A Tap or Hold leader already says why capture is off; don't repeat it.
        nativeError={native || trigger.mode !== "shortcut" ? null : nativeWhy}
        onUse={() => {
          setMessage(null);
          onChange({ ...leader, trigger: { ...trigger, key: CAPS_LOCK, mode: "tap" } });
        }}
      />
      {status?.error && <div className="chip-note warn" role="alert"><Icon name="warn" /><span>{status.error}</span></div>}
      <div className="field hints-field">
        <span className="label">Key hints in this menu</span>
        <Segmented<HelpMode>
          label="Key hints in this menu"
          full
          size="sm"
          value={leader.helpMode}
          onChange={(helpMode) => onChange({ ...leader, helpMode })}
          options={[
            { value: "delayed", label: "After a pause" },
            { value: "always", label: "Always" },
            { value: "never", label: "Never" },
          ]}
        />
      </div>
      {leader.helpMode === "delayed" && (
        <div className="field">
          <span className="label">Show after</span>
          <Fader label="Show after" min={HINT_RANGE.min} max={HINT_RANGE.max} step={HINT_RANGE.step} tick={500} major={1000} value={Math.min(HINT_RANGE.max, Math.max(HINT_RANGE.min, leader.helpDelayMs))} onChange={(helpDelayMs) => onChange({ ...leader, helpDelayMs })} />
        </div>
      )}
      {onRemove && <div className="insp-foot">
        {leaders.length < 2 ? (
          <span className="faint small">Your only leader can't be removed.</span>
        ) : removing ? (
          <span className="row">
            <span className="small">Remove {leader.name} and its menu?</span>
            <button type="button" className="btn sm danger" onClick={onRemove}>Remove</button>
            <button type="button" className="btn sm" onClick={() => setRemoving(false)}>Keep</button>
          </span>
        ) : (
          <button type="button" className="btn sm ghost danger" onClick={() => setRemoving(true)}><Icon name="trash" />Remove leader</button>
        )}
      </div>}
    </>
  );
}

interface SummaryProps {
  leader: Leader;
  /** The leader is saved as shown, so Try it opens what you see. */
  saved: boolean;
  onEdit: () => void;
}

/** The selected leader in the inspector: how it opens, with Edit and Try it. Its settings live in the leader dialogue. */
export function LeaderSummary({ leader, saved, onEdit }: SummaryProps) {
  const { platform } = useHost();
  const toast = useToast();
  const hints = leader.helpMode === "always" ? "Always" : leader.helpMode === "never" ? "Never" : `After ${seconds(leader.helpDelayMs)}`;
  return (
    <>
      <div className="trig-key">
        <kbd className={`kc xl${leader.trigger.key ? "" : " empty"}`} aria-hidden="true">{leader.trigger.key ? keyLabel(leader.trigger.key, platform) : "—"}</kbd>
        <p className="trig-note"><b>{leader.name || "Unnamed"}</b></p>
      </div>
      <dl className="ldr-facts">
        <dt>How it opens</dt>
        <dd>{triggerPhrase(leader.trigger, platform)}{leader.trigger.mode === "hold" && leader.trigger.key ? ` for ${seconds(leader.trigger.holdMs)}` : ""}</dd>
        <dt>Key hints</dt>
        <dd>{hints}</dd>
      </dl>
      <div className="row">
        <button type="button" className="btn" onClick={onEdit}><Icon name="edit" />Edit leader</button>
        <button type="button" className="btn ink" disabled={!saved || !leader.trigger.key} title={saved ? undefined : "Save Leader Cuts to try this leader."} onClick={() => request({ kind: "open", leaderId: leader.id }).catch((e: unknown) => toast(String(e), "warn"))}>
          Try it
        </button>
      </div>
      {!saved && <p className="msg">Save Leader Cuts to try your changes.</p>}
    </>
  );
}

interface ItemProps {
  item: MenuItem;
  path: string[];
  leader: Leader;
  siblings: MenuItem[];
  profiles: Profile[];
  onChange: (item: MenuItem) => void;
  onDelete: () => void;
  onOpen: () => void;
}

/** One menu item: its key, label, what it does and its key path. */
export function ItemSettings({ item, path, leader, siblings, profiles, onChange, onDelete, onOpen }: ItemProps) {
  const { platform, wayland } = useHost();
  const ids = useId();
  const [listening, setListening] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [also, setAlso] = useState(false);
  const kind = kindOf(item, platform);
  const duplicate = siblings.filter((sibling) => sibling.key === item.key).length > 1;

  const recordKey = (event: KeyboardEvent) => {
    if (!listening) return;
    if (isModifierKey(event.key)) return;
    event.preventDefault();
    if (event.key === "Escape") {
      setListening(false);
      return;
    }
    const key = menuKeyOf(event);
    if (!key || isReservedKey(key)) {
      setMessage("Use a letter, number, symbol, F key, arrow or numpad key. Esc, ⌫ and ? are kept for every menu.");
      return;
    }
    setMessage(null);
    setListening(false);
    onChange({ ...item, key });
  };

  return (
    <>
      <div className="insp-key">
        <button type="button" className={`kc lg${duplicate ? " bad" : ""}${listening ? " listening" : ""}`} aria-label={listening ? "Listening. Press the key you want. Esc to stop." : `Key ${isNamedKey(item.key) ? keySpoken(item.key, platform) : item.key}. Click, then press a new key.`} onClick={() => setListening(true)} onKeyDown={recordKey} onBlur={() => setListening(false)}>
          {listening ? "…" : item.key ? keyText(item.key, platform) : "?"}
        </button>
        <div>
          <b>Key</b>
          <small>{listening ? "Press the key you want. Esc to stop." : "Click it, then press a new key"}</small>
        </div>
      </div>
      {duplicate && <p className="msg bad" role="alert"><Icon name="warn" />Another item in this menu uses “{keyText(item.key, platform)}”. Pick a different key.</p>}
      {message && <p className="msg bad" role="alert">{message}</p>}
      <div className="field">
        <label htmlFor={`${ids}-label`}>Label</label>
        <input id={`${ids}-label`} type="text" value={labelOf(item)} autoComplete="off" aria-invalid={!labelOf(item).trim()} onChange={(e) => onChange(item.type === "action" ? { ...item, action: { ...item.action, label: e.target.value } } : { ...item, label: e.target.value })} />
      </div>
      <div className="field">
        <label htmlFor={`${ids}-does`}>Does</label>
        <select id={`${ids}-does`} value={kind} onChange={(e) => onChange(convertItem(item, e.target.value as Kind, platform))}>
          {KINDS.map(({ kind: value, does }) => <option key={value} value={value}>{does}</option>)}
        </select>
      </div>
      {item.type === "action" && (
        <>
          <TargetFields target={item.action.targets[platform]} platform={platform} here typeChoice={false} onChange={(target) => onChange({ ...item, action: { ...item.action, targets: { ...item.action.targets, [platform]: target } } })} />
          <div>
            <button type="button" className="link-btn" aria-expanded={also} onClick={() => setAlso(!also)}>{also ? "Hide other computers" : "Also on…"}</button>
          </div>
          {also && PLATFORMS.filter((p) => p !== platform).map((p) => (
            <div key={p} className="plat-block">
              <TargetFields target={item.action.targets[p]} platform={p} here={false} onChange={(target) => onChange({ ...item, action: { ...item.action, targets: { ...item.action.targets, [p]: target } } })} />
            </div>
          ))}
        </>
      )}
      {item.type === "workspace" && (
        <div className="field">
          <label htmlFor={`${ids}-ws`}>Workspace</label>
          <select id={`${ids}-ws`} value={profiles.some(({ id }) => id === item.profileId) ? item.profileId : ""} onChange={(e) => {
            const profile = profiles.find(({ id }) => id === e.target.value);
            const previous = profiles.find(({ id }) => id === item.profileId)?.name;
            const verb = item.mode === "restore" ? "Rearrange" : "Launch";
            const generic = !item.label.trim() || KINDS.some(({ does }) => does === item.label) || (previous && item.label === `${verb} ${previous}`);
            onChange({ ...item, profileId: e.target.value, label: generic && profile ? `${verb} ${profile.name}` : item.label });
          }}>
            <option value="">{item.profileId ? "Missing workspace" : "Choose a workspace…"}</option>
            {profiles.map((profile) => (
              <option key={profile.id} value={profile.id}>{item.mode === "restore" && !restorable(profile) ? `${profile.name} (no layout)` : profile.name}</option>
            ))}
          </select>
          {item.mode === "restore" && <p className="msg">Moves windows that are already open. Nothing new opens.</p>}
          {item.mode === "restore" && platform === "linux" && wayland && <p className="msg">On Wayland this runs the workspace's compositor command.</p>}
          {!profiles.length && <p className="msg">Make a workspace first, then choose it here.</p>}
        </div>
      )}
      {item.type === "submenu" && (
        <>
          <p className="faint small">Holds {item.items.length} item{item.items.length === 1 ? "" : "s"}.</p>
          <div className="row"><button type="button" className="btn sm" onClick={onOpen}>Open menu<Icon name="chev" /></button></div>
        </>
      )}
      <div className="insp-foot">
        <span className="row tight" aria-label="Key path">
          <kbd className="kc">{leader.trigger.key ? keyLabel(leader.trigger.key, platform) : "—"}</kbd>
          {path.map((key, i) => <kbd key={i} className="kc">{keyText(key, platform)}</kbd>)}
        </span>
        {deleting ? (
          <span className="row">
            <button type="button" className="btn sm danger" onClick={onDelete}>Delete{item.type === "submenu" && item.items.length ? ` with ${item.items.length} item${item.items.length === 1 ? "" : "s"}` : ""}</button>
            <button type="button" className="btn sm" onClick={() => setDeleting(false)}>Keep</button>
          </span>
        ) : (
          <button type="button" className="btn sm ghost danger" onClick={() => setDeleting(true)}><Icon name="trash" />Delete</button>
        )}
      </div>
    </>
  );
}
