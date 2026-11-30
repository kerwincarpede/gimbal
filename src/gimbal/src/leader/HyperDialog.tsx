import { useState } from "react";
import { Switch } from "../app/controls";
import { Icon } from "../app/icons";
import { useOpenSettings } from "../app/openSettings";
import Dialog from "../app/Dialog";
import { leader } from "./api";
import type { HyperStatus } from "./types";

export default function HyperDialog({ hyper, nativeInput, onClose }: {
  hyper: HyperStatus;
  nativeInput: boolean;
  onClose: () => void;
}) {
  const openSettings = useOpenSettings();
  const [reported, setReported] = useState<HyperStatus | null>(null);
  const current = reported ?? hyper;
  const [pending, setPending] = useState<boolean | null>(null);
  const enabled = pending ?? current.enabled;
  const [error, setError] = useState<string | null>(null);
  const [applying, setApplying] = useState(false);
  const apply = async () => {
    if (enabled === current.enabled) {
      onClose();
      return;
    }
    setApplying(true);
    setError(null);
    try {
      const result = await leader({ kind: "setHyper", enabled });
      setReported(result);
      setPending(null);
      if (!result.error) onClose();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setApplying(false);
    }
  };

  // A remap error belongs to the saved choice; once the switch is moved, it is stale.
  const problem = error ?? (enabled === current.enabled ? current.error : null);
  return (
    <Dialog title="Configure Hyper key" eyebrow="Leader Cuts" className="ldr-dlg" onClose={() => { if (!applying) onClose(); }} footer={
      <>
        <button type="button" className="btn ghost" disabled={applying} onClick={onClose}>Cancel</button>
        <button type="button" className="btn ink" disabled={applying} onClick={apply}>Done</button>
      </>
    }>
      <div className="dlg-body ldr-dlg-body">
        <div className="row spread">
          <span className="label">Caps Lock as Hyper on this Mac</span>
          <Switch label="Caps Lock as Hyper on this Mac" checked={enabled} disabled={applying} onChange={(value) => { setError(null); setPending(value); }} />
        </div>
        <p className="mode-help">
          Tap Caps Lock on its own to open a Caps Lock leader. Hold it with another key to press ⌃⌥⇧⌘ with that key in any app.
          While Gimbal runs, Caps Lock no longer turns capitals on. Turn this off or quit Gimbal to get it back.
        </p>
        {enabled && (
          <div className="chip-note"><Icon name="info" /><span>If Raycast remaps Caps Lock to Hyper, turn that off in Raycast's settings first. Gimbal does not change them.</span></div>
        )}
        {enabled && !current.active && !problem && !nativeInput && (
          <div className="chip-note warn"><Icon name="warn" /><span>Caps Lock stays as it is until Gimbal can watch keys. <button type="button" className="link-btn" onClick={() => openSettings("permissions")}>Allow Accessibility and Input Monitoring</button></span></div>
        )}
        {problem && <div className="chip-note warn" role="alert"><Icon name="warn" /><span>{problem}</span></div>}
      </div>
    </Dialog>
  );
}
