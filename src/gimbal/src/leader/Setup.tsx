import { useEffect, useRef, useState } from "react";
import { leader } from "./api";
import { destinations, recordedKey, triggerLabel, triggerProblem } from "./triggers";
import { DEFAULT_HOLD_MS, type LeaderConfig, type LeaderStatus, type LeaderTrigger, type TriggerMode } from "./types";

interface Props {
  status: LeaderStatus;
  config: LeaderConfig;
  onChange: (config: LeaderConfig) => void;
}

/** Records and assigns global shortcuts and native tap/hold leaders. */
export default function Setup({ status, config, onChange }: Props) {
  const [recording, setRecording] = useState<number | null>(null);
  const [recordError, setRecordError] = useState<string | null>(null);
  const recordButton = useRef<HTMLButtonElement | null>(null);
  const menus = destinations(config.items);
  const problem = triggerProblem(config.triggers, config.items);

  useEffect(() => {
    if (recording === null) return;
    recordButton.current?.focus();
    const stop = () => setRecording(null);
    const timer = setTimeout(stop, 15_000);
    window.addEventListener("blur", stop);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("blur", stop);
      void leader({ kind: "recordTrigger", enabled: false }).catch(() => {});
    };
  }, [recording]);

  const update = (index: number, patch: Partial<LeaderTrigger>) => {
    const triggers = config.triggers.map((trigger, i) => i === index ? { ...trigger, ...patch } : trigger);
    onChange({ ...config, triggers });
  };

  const add = (key: string) => {
    onChange({
      ...config,
      triggers: [...config.triggers, { key, mode: "shortcut", path: [], holdMs: DEFAULT_HOLD_MS }],
    });
  };

  const begin = async (index: number) => {
    setRecordError(null);
    try {
      await leader({ kind: "recordTrigger", enabled: true });
      setRecording(index);
    } catch (error) {
      setRecordError(String(error));
    }
  };

  return (
    <section className="setup" aria-label="Leader triggers">
      <h2>Leader triggers</h2>
      {!config.triggers.length && <p>Choose a trigger to open a leader menu.</p>}
      {!status.nativeInput && (
        <p className="hint">{status.nativeError ?? "Tap and hold capture is unavailable."} Set a shortcut to open a menu.</p>
      )}
      {status.portal.state === "pending" && <p className="hint">Approve the shortcuts in your desktop’s prompt.</p>}
      {status.portal.state === "bound" && (
        <p className="hint">Manage the registered shortcuts in your desktop keyboard settings.</p>
      )}
      {status.portal.state === "unavailable" && (
        <p className="hint">
          Your desktop could not register all shortcuts. {status.portal.reason.replace(/\.$/, "")}. To open the root menu,
          add a shortcut in your desktop settings that runs <code>gimbal --leader</code>.
        </p>
      )}
      {(status.error ?? (status.nativeInput ? status.nativeError : null)) && <p className="field-problem" role="alert">{status.error ?? status.nativeError}</p>}
      {config.triggers.map((trigger, index) => (
        <fieldset className="trigger-fields" key={index}>
          <legend>Trigger {index + 1}</legend>
          <div className="menu-row">
            <button
              type="button"
              ref={recording === index ? recordButton : undefined}
              disabled={recording !== null && recording !== index}
              onClick={() => { if (recording === null) void begin(index); }}
              onBlur={() => { if (recording === index) setRecording(null); }}
              onKeyDown={(event) => {
                if (recording !== index || event.repeat) return;
                event.preventDefault();
                if (event.code === "Escape") {
                  setRecording(null);
                  return;
                }
                const key = recordedKey(event, trigger.mode);
                if (!key || (key === "MetaRight" && !status.defaultTrigger)) {
                  setRecordError(trigger.mode === "shortcut"
                    ? "Press the main key of the shortcut while holding any modifiers."
                    : "Use Tab, Space or F1 through F12. On macOS you can also use Right Command.");
                  return;
                }
                update(index, { key });
                setRecordError(null);
                setRecording(null);
              }}
            >
              {recording === index ? "Press a key · Esc to stop" : trigger.key ? `Record again (${triggerLabel(trigger.key)})` : "Record a key"}
            </button>
            <button type="button" aria-label={`Remove trigger ${index + 1}`}
              onClick={() => onChange({ ...config, triggers: config.triggers.filter((_, i) => i !== index) })}>
              Remove
            </button>
          </div>
          <label>
            Activation
            <select value={trigger.mode} onChange={(event) => {
              const mode = event.target.value as TriggerMode;
              update(index, { mode, key: mode === "shortcut" && trigger.key === "MetaRight" ? "" : trigger.key });
            }}>
              <option value="shortcut">Shortcut</option>
              <option value="tap" disabled={!status.nativeInput}>Tap</option>
              <option value="hold" disabled={!status.nativeInput}>Hold</option>
            </select>
          </label>
          {trigger.mode === "hold" && (
            <label>
              Hold threshold (ms)
              <input type="number" min={1} max={5000} value={trigger.holdMs} onChange={(event) => update(index, { holdMs: Number(event.target.value) })} />
            </label>
          )}
          <label>
            Opens
            <select value={JSON.stringify(trigger.path)} onChange={(event) => update(index, {
              path: menus.find(({ path }) => JSON.stringify(path) === event.target.value)?.path ?? [],
            })}>
              {!menus.some(({ path }) => JSON.stringify(path) === JSON.stringify(trigger.path)) &&
                <option value={JSON.stringify(trigger.path)}>Missing menu</option>}
              {menus.map(({ path, label }) => <option key={JSON.stringify(path)} value={JSON.stringify(path)}>{label}</option>)}
            </select>
          </label>
          {trigger.mode !== "shortcut" && (!status.nativeInput || (trigger.key === "MetaRight" && !status.defaultTrigger)) && (
            <p className="hint">Choose Shortcut to use this leader on this desktop.</p>
          )}
          {trigger.mode === "hold" && <p className="hint">A short press sends the original key on release.</p>}
        </fieldset>
      ))}
      {recordError && <p className="field-problem" role="alert">{recordError}</p>}
      {problem && <p className="field-problem" role="alert">{problem}</p>}
      <div className="menu-row">
        <button type="button" onClick={() => add("")}>Add trigger</button>
        {!config.triggers.length && status.suggestions.map((key) => (
          <button type="button" key={key} onClick={() => add(key)}>{triggerLabel(key)}</button>
        ))}
      </div>
    </section>
  );
}
