import { refusedChords } from "./keyBindings";
import { useId, useState } from "react";
import Dialog from "../app/Dialog";
import Menu from "../app/Menu";
import { useOpenSettings } from "../app/openSettings";
import type { Management, ManagementStatus } from "./api";
import { MODE_NAMES, SHAPES, stripState } from "./managementState";

/**
 * The strip at the top of Workspaces: what Nimble is doing with your
 * windows, why, and the safe thing to do next.
 */
export default function ManagementStrip({ status, empty, busy, manage, refresh, openCode, openKeys }: {
  status: ManagementStatus;
  empty: boolean;
  busy: boolean;
  manage: (action: Management) => void;
  /** Reads the status again, for Check again. */
  refresh: () => void;
  openCode: () => void;
  openKeys: () => void;
}) {
  const openSettings = useOpenSettings();
  const [restoring, setRestoring] = useState(false);
  const reasonId = useId();
  if (status.ownership === "unsupported") {
    return (
      <section className="ws-strip" aria-label="Window management">
        <div>
          <strong><span className="ws-muted" aria-hidden="true">○ </span>Window management is available on macOS</strong>
          <div className="ws-muted">Workspaces, keys, spacing and events set here are kept for your Mac.</div>
        </div>
      </section>
    );
  }
  const state = stripState(status, empty);
  const managing = status.ownership === "manager";
  const requested = status.workspaceRequestedMode;
  const effect = status.workspaceMode === "recoveryPending" ? undefined : status.workspaceMode;
  const fallback = managing && requested && effect && requested !== effect;
  const primary = (() => {
    switch (state.primary) {
      case "enable":
        return <button className="btn ink" type="button" disabled={busy} aria-describedby={busy ? reasonId : undefined} onClick={() => manage("enable")}>Turn on</button>;
      case "resume":
        return <button className="btn ink" type="button" disabled={busy} onClick={() => manage("resume")}>Resume</button>;
      case "recover":
        return <button className="btn ink" type="button" disabled={busy} onClick={() => manage("recover")}>Bring all windows back</button>;
      case "permissions":
        return <>
          <button className="btn ink" type="button" onClick={() => openSettings("permissions")}>Open permissions</button>
          {!status.enabled && <button className="btn" type="button" disabled aria-describedby={reasonId}>Turn on</button>}
        </>;
      case "check":
        return <button className="btn" type="button" onClick={refresh}>Check again</button>;
      case "code":
        return <button className="btn" type="button" onClick={openCode}>Open tiling.toml</button>;
      default:
        return null;
    }
  })();
  return (
    <section className={`ws-strip ${state.shape}`} aria-label="Window management">
      <div>
        {/* Read once when the state changes, not on every count update. */}
        <strong role="status"><span className={state.shape === "on" ? "ws-state" : state.shape === "attention" ? "ws-warn" : "ws-muted"} aria-hidden="true">{SHAPES[state.shape]} </span>{state.heading}</strong>
        {managing && effect && !status.paused && (fallback
          ? <span className="ws-mode warn"><s>{MODE_NAMES[requested]}</s> <span aria-hidden="true">→</span><span className="ws-hidden"> using </span> {MODE_NAMES[effect]}</span>
          : <span className="ws-mode">{MODE_NAMES[effect]}</span>)}
        <div className="ws-muted" id={reasonId}>{state.primary === "enable" && busy
          ? "Wait for the current change to finish."
          : fallback && status.workspaceFallbackReason ? status.workspaceFallbackReason : state.reason}</div>
        {status.shortcutError && managing && <div className="ws-warn">
          <span aria-hidden="true">⚠ </span>{refusedChords(status.shortcutError).length
            ? "Another app holds some keys. Nimble’s other keys still work."
            : "Nimble’s keys are off until this is fixed."} {status.shortcutError} <button type="button" className="ws-link" onClick={openKeys}>Keys</button>
        </div>}
        {status.keyActionError && managing && <div className="ws-warn" role="alert">
          <span aria-hidden="true">⚠ </span>Key action failed. {status.keyActionError}
        </div>}
      </div>
      <div className="ws-actions">
        {primary}
        {managing && state.primary !== "resume" && <button className="btn" type="button" disabled={busy} onClick={() => manage(status.paused ? "resume" : "pause")}>{status.paused ? "Resume" : "Pause"}</button>}
        <Menu label="More window management actions" align="end" items={[
          ...(status.enabled ? [
            { label: "Turn off", disabled: busy, onSelect: () => manage("disable") },
            { label: "Restore positions…", disabled: busy, onSelect: () => setRestoring(true) },
          ] : []),
          { label: "Bring all windows back", disabled: busy, onSelect: () => manage("recover") },
        ]}>More</Menu>
      </div>
      {restoring && <Dialog title="Restore positions?" onClose={() => setRestoring(false)} footer={<>
        <button type="button" className="btn ghost" onClick={() => setRestoring(false)}>Cancel</button>
        <button type="button" className="btn ink" data-autofocus onClick={() => { setRestoring(false); manage("restore"); }}>Restore and turn off</button>
      </>}>
        <p>Nimble puts each window back where it was before it first tiled it, then turns management off.</p>
      </Dialog>}
    </section>
  );
}
