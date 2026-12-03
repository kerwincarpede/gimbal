import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import { SHORT_RULE_NAMES } from "./ruleModel";
import { ChoiceCards, type SetupProps } from "./SetupControls";
import { DEFAULT_ACCORDION } from "./tiling";

function commandKey(direct: Record<string, unknown>, command: string) {
  return Object.entries(direct).find(([, value]) => value === command)?.[0];
}

/** Layout and floating windows: the defaults every Workspace uses. */
export default function LayoutSetup({ snapshot, disabled, save, saveStatus, openSpacing, openAppRules }: SetupProps & {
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
        <h2>Layout</h2>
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
            {SHORT_RULE_NAMES.float} · {floats}
          </button></li>
          {snapshot.overlay && <li>{snapshot.overlay} follows focus instead</li>}
        </ul>
      </section>
    </>
  );
}
