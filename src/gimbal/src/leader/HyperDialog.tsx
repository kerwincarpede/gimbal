import { useId, useState } from "react";
import { Switch } from "../app/controls";
import { Icon } from "../app/icons";
import HyperMark from "../app/HyperMark";
import { useOpenSettings } from "../app/openSettings";
import Dialog from "../app/Dialog";
import { leader } from "./api";
import {
  HYPER_KEYS,
  HYPER_QUICK_PRESS_OPTIONS,
  hyperConfigEqual,
  hyperConfigFromStatus,
  hyperKeyLabel,
  hyperModifiersGlyph,
} from "./hyperOptions";
import type { HyperConfig, HyperKey, HyperQuickPress, HyperStatus } from "./types";

export default function HyperDialog({ hyper, nativeInput, onClose, onShortcuts }: {
  hyper: HyperStatus;
  nativeInput: boolean;
  onClose: () => void;
  onShortcuts?: () => void;
}) {
  const openSettings = useOpenSettings();
  const ids = useId();
  const [reported, setReported] = useState<HyperStatus | null>(null);
  const current = reported ?? hyper;
  const savedConfig = hyperConfigFromStatus(current);
  const [pending, setPending] = useState<HyperConfig | null>(null);
  const draft = pending ?? savedConfig;
  const [error, setError] = useState<string | null>(null);
  const [applying, setApplying] = useState(false);

  const dirty = !hyperConfigEqual(draft, savedConfig);
  const update = (patch: Partial<HyperConfig>) => {
    setError(null);
    setPending({ ...draft, ...patch });
  };

  const apply = async (assign = false) => {
    const finish = () => assign && onShortcuts ? onShortcuts() : onClose();
    if (!dirty) {
      finish();
      return;
    }
    setApplying(true);
    setError(null);
    try {
      const result = await leader({ kind: "setHyper", ...draft });
      setReported(result);
      setPending(null);
      if (!result.error) finish();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setApplying(false);
    }
  };

  // A remap error belongs to the saved choice; once settings change, it is stale.
  const problem = error ?? (!dirty ? current.error : null);
  const keyText = hyperKeyLabel(draft.key);
  const mods = hyperModifiersGlyph(draft.includeShift);
  const selectValue = draft.enabled ? draft.key : "disabled";

  return (
    <Dialog title="Configure Hyper key" eyebrow="Leader Cuts" className="ldr-dlg" onClose={() => { if (!applying) onClose(); }} footer={
      <>
        <button type="button" className="btn ghost" disabled={applying} onClick={onClose}>Cancel</button>
        <button type="button" className="btn ink" disabled={applying} onClick={() => apply()}>Done</button>
        {draft.enabled && onShortcuts && <button type="button" className="btn ink" disabled={applying} onClick={() => apply(true)}>Assign shortcuts</button>}
      </>
    }>
      <div className="dlg-body ldr-dlg-body">
        <div className="hyper-list">
          <div className="hyper-row">
            <div className="hyper-row-head">
              <label htmlFor={`${ids}-key`} className="hyper-title">
                <span className="hyper-heading"><HyperMark />Hyper Key</span>
                {draft.enabled && (
                  <span
                    className={`live${current.active && !dirty ? "" : " off"}`}
                    title={current.active && !dirty ? "Hyper key is active" : "Hyper key is not active yet"}
                  />
                )}
              </label>
              <select
                id={`${ids}-key`}
                className="hyper-select"
                disabled={applying}
                value={selectValue}
                onChange={(e) => {
                  if (e.target.value === "disabled") {
                    update({ enabled: false });
                  } else {
                    update({ enabled: true, key: e.target.value as HyperKey });
                  }
                }}
              >
                <option value="disabled">Disabled</option>
                {HYPER_KEYS.map(({ value, label }) => (
                  <option key={value} value={value}>{label}</option>
                ))}
              </select>
            </div>
            <p className="hyper-help">
              {draft.enabled
                ? `Hold ${keyText} and press another key to use Hyper (${mods}). Choose Assign shortcuts to give each key an action or menu. Your shortcuts appear under Hyper shortcuts in Leader Cuts.`
                : `Choose a key to act as Hyper on this Mac. While Gimbal runs, holding it with another key sends left ${mods}.`}
            </p>
          </div>

          {draft.enabled && (
            <>
              <div className="hyper-row">
                <div className="hyper-row-head">
                  <label htmlFor={`${ids}-quick`} className="hyper-title">Quick Press</label>
                  <select
                    id={`${ids}-quick`}
                    className="hyper-select"
                    disabled={applying}
                    value={draft.quickPress}
                    onChange={(e) => update({ quickPress: e.target.value as HyperQuickPress })}
                  >
                    {HYPER_QUICK_PRESS_OPTIONS.map(({ value, label }) => (
                      <option key={value} value={value}>{label}</option>
                    ))}
                  </select>
                </div>
                <p className="hyper-help">
                  Select an action to perform when {keyText} is pressed without any other keys.
                  {draft.key === "capsLock" && draft.quickPress === "none" && " A leader set to Tap ⇪ Caps Lock still opens on tap."}
                </p>
              </div>

              <div className="hyper-row">
                <div className="hyper-row-head">
                  <span className="hyper-title">Include Shift (⇧)</span>
                  <Switch
                    label="Include Shift (⇧)"
                    checked={draft.includeShift}
                    disabled={applying}
                    onChange={(includeShift) => update({ includeShift })}
                  />
                </div>
              </div>

              <div className="hyper-row">
                <div className="hyper-row-head">
                  <span className="hyper-title">Secure Input Compatibility</span>
                  <Switch
                    label="Secure Input Compatibility"
                    checked={draft.secureInput}
                    disabled={applying}
                    onChange={(secureInput) => update({ secureInput })}
                  />
                </div>
                <p className="hyper-help">
                  Keep the Hyper key working in password fields and other Secure Input contexts. Only Gimbal's Hyper shortcuts work there (not other apps' Hyper shortcuts), and Right Control (⌃) is reserved for Hyper.
                </p>
              </div>
            </>
          )}
        </div>

        {draft.enabled && (
          <div className="chip-note"><Icon name="info" /><span>If Raycast's Hyper Key is on, turn it off in Raycast's settings first. Gimbal does not change them.</span></div>
        )}
        {draft.enabled && !current.active && !problem && !nativeInput && (
          <div className="chip-note warn"><Icon name="warn" /><span>{keyText} stays as it is until Gimbal can watch keys. <button type="button" className="link-btn" onClick={() => openSettings("permissions")}>Allow Accessibility and Input Monitoring</button></span></div>
        )}
        {problem && <div className="chip-note warn" role="alert"><Icon name="warn" /><span>{problem}</span></div>}
      </div>
    </Dialog>
  );
}
