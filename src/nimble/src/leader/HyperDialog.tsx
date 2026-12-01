import { useId, useState } from "react";
import { Switch } from "../app/controls";
import { Icon } from "../app/icons";
import HyperMark from "../app/HyperMark";
import { useHost } from "../app/platform";
import { useOpenSettings } from "../app/openSettings";
import Dialog from "../app/Dialog";
import { leader } from "./api";
import {
  HYPER_KEYS,
  HYPER_QUICK_PRESS_OPTIONS,
  OFFICE_HYPER_KEYS,
  hyperConfigEqual,
  hyperConfigFromStatus,
  hyperKeyLabel,
  hyperModifiersLabel,
  hyperTakesKey,
} from "./hyperOptions";
import type { HyperConfig, HyperKey, HyperQuickPress, HyperStatus, Leader } from "./types";

export default function HyperDialog({ hyper, nativeInput, leaders = [], onClose }: {
  hyper: HyperStatus;
  nativeInput: boolean;
  leaders?: readonly Leader[];
  onClose: () => void;
}) {
  const { platform } = useHost();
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

  const apply = async () => {
    if (!dirty) {
      onClose();
      return;
    }
    setApplying(true);
    setError(null);
    try {
      const result = await leader({ kind: "setHyper", ...draft });
      setReported(result);
      setPending(null);
      if (!result.error) onClose();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setApplying(false);
    }
  };

  // A remap error belongs to the saved choice; once settings change, it is stale.
  const keyText = hyperKeyLabel(draft.key, platform);
  const mods = hyperModifiersLabel(draft.includeShift, platform);
  const shiftLabel = platform === "macos" ? "Include Shift (⇧)" : "Include Shift";
  const clash = dirty && leaders.find(({ trigger }) => hyperTakesKey(draft, trigger, platform));
  const problem = clash
    ? `${clash.name} uses a key Hyper needs. Change that leader's key or choose a different Hyper setup.`
    : error ?? (!dirty ? current.error : null);
  const selectValue = draft.enabled ? draft.key : "disabled";

  return (
    <Dialog title="Configure Hyper key" eyebrow="Leader Cuts" className="ldr-dlg" onClose={() => { if (!applying) onClose(); }} footer={
      <>
        <button type="button" className="btn ghost" disabled={applying} onClick={onClose}>Cancel</button>
        <button type="button" className="btn ink" disabled={applying || !!clash} onClick={() => apply()}>Done</button>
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
                {HYPER_KEYS.map(({ value }) => (
                  <option key={value} value={value}>{hyperKeyLabel(value, platform)}</option>
                ))}
              </select>
            </div>
            <p className="hyper-help">
              {draft.enabled
                ? `Hold ${keyText} and press another key to use Hyper (${mods}).`
                : `Choose a key to act as Hyper. While Nimble runs, holding it with another key sends ${mods}.`}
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
                      <option key={value} value={value}>{platform === "macos" ? label : label.replace(/ \(.+\)$/, "")}</option>
                    ))}
                  </select>
                </div>
                <p className="hyper-help">
                  Select an action to perform when {keyText} is pressed without any other keys.
                  {draft.key === "capsLock" && draft.quickPress === "none" && " A leader set to Tap Caps Lock opens on tap."}
                </p>
              </div>

              <div className="hyper-row">
                <div className="hyper-row-head">
                  <span className="hyper-title">{shiftLabel}</span>
                  <Switch
                    label={shiftLabel}
                    checked={draft.includeShift}
                    disabled={applying}
                    onChange={(includeShift) => update({ includeShift })}
                  />
                </div>
              </div>

              {platform === "macos" && <div className="hyper-row">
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
                  Keep the Hyper key working in password fields and other Secure Input contexts. Only Nimble's Hyper shortcuts work there (not other apps' Hyper shortcuts), and Right Control (⌃) is reserved for Hyper.
                </p>
              </div>}
            </>
          )}
        </div>

        {draft.enabled && (
          <div className="chip-note"><Icon name="info" /><span>Only one app should control the Hyper key. Turn off Hyper key control in any other app before enabling it here.</span></div>
        )}
        {draft.enabled && platform === "windows" && draft.includeShift && (
          <div className="chip-note warn"><Icon name="warn" /><span>Windows reserves some four-modifier Hyper shortcuts for Office, including {OFFICE_HYPER_KEYS}. Turn off Include Shift or use other keys.</span></div>
        )}
        {draft.enabled && !current.active && !problem && !nativeInput && (
          <div className="chip-note warn"><Icon name="warn" /><span>{keyText} stays as it is until Nimble can watch keys. {platform === "macos" && <button type="button" className="link-btn" onClick={() => openSettings("permissions")}>Allow Accessibility and Input Monitoring</button>}</span></div>
        )}
        {problem && <div className="chip-note warn" role="alert"><Icon name="warn" /><span>{problem}</span></div>}
      </div>
    </Dialog>
  );
}
