import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import type { Management, ManagementStatus, WorkspaceEdit } from "./api";
import { MODE_NAMES, modeComeback } from "./managementState";
import { ChoiceCards, type SetupProps } from "./SetupControls";
import { DEFAULT_ACCORDION } from "./tiling";

/**
 * The mode switching uses now, beside the one tiling.toml asks for, with
 * why they differ and what, if anything, brings the chosen one back.
 */
export function ModeInEffect({ status, requested, manage, disabled }: {
  status: ManagementStatus;
  requested: "focus" | "isolated";
  manage: (action: Management) => void;
  disabled: boolean;
}) {
  if (status.ownership !== "manager") {
    return <p className="ws-muted">Takes effect while Nimble manages windows.</p>;
  }
  if (status.workspaceMode === "recoveryPending") {
    return (
      <div className="ws-effect warn" role="status">
        <p><span aria-hidden="true">⚠ </span><strong>In effect: waiting for windows to come back.</strong> Nimble won’t place windows until they do.</p>
        <button type="button" className="btn" disabled={disabled} onClick={() => manage("recover")}>Bring all windows back</button>
      </div>
    );
  }
  const asked = status.workspaceRequestedMode ?? requested;
  if (status.paused) {
    if (asked === "focus") return <p className="ws-muted">Paused. {MODE_NAMES.focus} comes back when you resume.</p>;
    return (
      <div className="ws-effect" role="status">
        <p><strong>Paused.</strong> {MODE_NAMES[asked]} comes back when you resume.</p>
        <button type="button" className="btn" disabled={disabled} onClick={() => manage("resume")}>Resume</button>
      </div>
    );
  }
  const effect = status.workspaceMode ?? "focus";
  if (asked === effect) return <p className="ws-muted">In effect: {MODE_NAMES[effect]}</p>;
  const comeback = modeComeback(status);
  return (
    <div className="ws-effect warn" role="status">
      <dl>
        <dt>You chose</dt><dd><s>{MODE_NAMES[asked]}</s></dd>
        <dt>In effect</dt>
        <dd><strong><span aria-hidden="true">⚠ </span>{MODE_NAMES[effect]}</strong>{!comeback && status.workspaceFallbackReason && <> · {status.workspaceFallbackReason}</>}</dd>
        {comeback
          ? <><dt>To change back</dt><dd>{comeback.step}</dd></>
          : <><dt>Changes back</dt><dd>On its own when {MODE_NAMES[asked]} can work again. Nothing to do.</dd></>}
      </dl>
      {comeback?.action === "recover" && <button type="button" className="btn" disabled={disabled} onClick={() => manage("recover")}>Bring all windows back</button>}
    </div>
  );
}

function commandKey(direct: Record<string, unknown>, command: string) {
  return Object.entries(direct).find(([, value]) => value === command)?.[0];
}

/** Layout, floating and switching: the defaults every Workspace uses. */
export default function LayoutSetup({ snapshot, disabled, save, saveStatus, edit, manage, openSpacing, openAppRules }: SetupProps & {
  edit: (edit: WorkspaceEdit) => void;
  manage: (action: Management) => void;
  openSpacing: () => void;
  openAppRules: () => void;
}) {
  const { platform } = useHost();
  const tiling = snapshot.tiling ?? {};
  const layout = tiling.layout ?? "tiles";
  const direct = tiling.shortcuts?.direct ?? {};
  const toggleKey = commandKey(direct, "toggle-layout");
  const floatKey = commandKey(direct, "toggle-float");
  const floats = tiling.float?.length ?? 0;
  return (
    <>
      <header>
        <h2>Layout and switching</h2>
        {saveStatus}
      </header>
      <section className="ws-card" aria-labelledby="ws-layout-title">
        <h3 id="ws-layout-title">Layout</h3>
        <p className="ws-muted">The default for every Workspace</p>
        <ChoiceCards label="Layout" value={layout} disabled={disabled}
          onChange={(next) => void save((current) => ({ ...current, layout: next }))}
          options={[
            { value: "tiles", title: "Tiles", text: "Windows share the display side by side, splitting again as more open." },
            { value: "accordion", title: "Accordion", text: "Windows overlap, each offset so its edge stays in reach." },
          ]} />
        {layout === "accordion" && <p className="ws-muted">
          Accordion offset · {tiling.accordionPadding ?? DEFAULT_ACCORDION} pt{" "}
          <button type="button" className="ws-link" onClick={openSpacing}>Edit in Spacing</button>
        </p>}
        <p className="ws-muted">
          {toggleKey
            ? <><kbd className="kc xs">{keyLabel(toggleKey, platform)}</kbd> switches the focused group between the two until management restarts. It doesn’t change this setting.</>
            : "A toggle-layout key in tiling.toml switches the focused group between the two until management restarts, without changing this setting."}
        </p>
      </section>
      <section className="ws-card" aria-labelledby="ws-float-title">
        <h3 id="ws-float-title">Floating windows</h3>
        <p>A floating window stays in its Workspace, above the tiles, where you put it. It hides and returns with its Workspace like any other window.</p>
        <ul className="ws-links">
          {floatKey && <li><kbd className="kc xs">{keyLabel(floatKey, platform)}</kbd> floats or tiles the focused window</li>}
          <li><button type="button" className="ws-link" title="Open App rules" onClick={openAppRules}>
            {floats === 0 ? "No apps always float" : `${floats} ${floats === 1 ? "app always floats" : "apps always float"}`}
          </button></li>
          {snapshot.overlay && <li>{snapshot.overlay} follows focus instead</li>}
        </ul>
      </section>
      <section className="ws-card" aria-labelledby="ws-switching-title">
        <h3 id="ws-switching-title">Switching</h3>
        <p className="ws-muted">What happens to other Workspaces on the same display</p>
        <ChoiceCards label="Switching" value={snapshot.mode} disabled={disabled}
          onChange={(mode) => edit({ kind: "mode", mode })}
          options={[
            { value: "focus", title: MODE_NAMES.focus, text: "Its windows come to the front. Other Workspaces’ windows stay visible behind them." },
            { value: "isolated", title: MODE_NAMES.isolated, text: "Other Workspaces’ windows are parked at a bottom corner and come back when you switch to them." },
          ]} />
        <ModeInEffect status={snapshot.status} requested={snapshot.mode} manage={manage} disabled={disabled} />
      </section>
    </>
  );
}
