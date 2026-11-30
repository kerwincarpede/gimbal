import { useState } from "react";
import { Switch } from "../app/controls";
import { Icon } from "../app/icons";
import { useOpenSettings } from "../app/openSettings";
import type { Platform } from "../runtime/types";
import { leader as request } from "./api";
import { CAPS_LOCK } from "./triggers";
import type { HyperStatus, Trigger } from "./types";

interface Props {
  platform: Platform;
  hyper: HyperStatus | undefined;
  /** The leader's trigger, to say what Caps Lock does for it. */
  trigger: Trigger;
  /** Capture is unavailable, usually for want of a permission. */
  nativeError: string | null;
  /** Use Caps Lock for this leader. */
  onUse: () => void;
}

/**
 * Caps Lock as Hyper, set on this Mac only. Tapped alone it opens the
 * Caps Lock leader; held with another key it adds ⌃⌥⇧⌘ to that key.
 * Elsewhere a Caps Lock leader is kept but explained as inactive.
 */
export default function HyperSetting({ platform, hyper, trigger, nativeError, onUse }: Props) {
  const openSettings = useOpenSettings();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const isCaps = trigger.key === CAPS_LOCK;

  if (platform !== "macos" || !hyper?.supported) {
    return isCaps ? (
      <div className="chip-note"><Icon name="info" /><span>Caps Lock leaders open only on a Mac with Caps Lock as Hyper turned on. This leader is kept but does nothing here.</span></div>
    ) : null;
  }

  const toggle = (enabled: boolean) => {
    setBusy(true);
    setError(null);
    request({ kind: "setHyper", enabled })
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(false));
  };

  const problem = error ?? hyper.error;
  return (
    <div className="field hyper-setting">
      <div className="row spread">
        <span className="label">Caps Lock as Hyper on this Mac</span>
        <Switch label="Caps Lock as Hyper on this Mac" checked={hyper.enabled} disabled={busy} onChange={toggle} />
      </div>
      <p className="mode-help">
        Tap Caps Lock on its own to open a Caps Lock leader. Hold it with another key to press ⌃⌥⇧⌘ with that key in any app.
        While Gimbal runs, Caps Lock no longer turns capitals on. Turn this off or quit Gimbal to get it back.
      </p>
      {hyper.enabled && !isCaps && (
        <button type="button" className="btn sm" onClick={onUse}>Open this leader with Caps Lock</button>
      )}
      {hyper.enabled && (
        <div className="chip-note"><Icon name="info" /><span>If Raycast remaps Caps Lock to Hyper, turn that off in Raycast's settings first. Gimbal does not change them.</span></div>
      )}
      {hyper.enabled && !hyper.active && !problem && nativeError && (
        <div className="chip-note warn"><Icon name="warn" /><span>Caps Lock stays as it is until Gimbal can watch keys. <button type="button" className="link-btn" onClick={() => openSettings("permissions")}>Allow Accessibility and Input Monitoring</button></span></div>
      )}
      {problem && <div className="chip-note warn" role="alert"><Icon name="warn" /><span>{problem}</span></div>}
      {isCaps && !hyper.enabled && (
        <div className="chip-note warn"><Icon name="warn" /><span>Turn on Caps Lock as Hyper to open this leader with Caps Lock.</span></div>
      )}
    </div>
  );
}
