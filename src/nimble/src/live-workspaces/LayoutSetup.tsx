import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import { SHORT_RULE_NAMES } from "./ruleModel";
import { Switch } from "../app/controls";
import { ChoiceCards, NumberField, type SetupProps } from "./SetupControls";
import { DEFAULT_ACCORDION, DEFAULT_ANIMATION_MS, MAX_ANIMATION_MS, type Easing, type TilingSettings } from "./tiling";

function commandKey(direct: Record<string, unknown>, command: string) {
  return Object.entries(direct).find(([, value]) => value === command)?.[0];
}

/** Layout, retile animation and floating windows: the defaults every Workspace uses. */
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
  const animation = tiling.animation ?? {};
  const animate = animation.retile ?? false;
  const setAnimation = (change: NonNullable<TilingSettings["animation"]>) =>
    void save((current) => ({ ...current, animation: { ...current.animation, ...change } }));
  return (
    <>
      <header>
        <h2>Layout and animation</h2>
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
      <section className="ws-card" aria-labelledby="ws-animation-title">
        <h3 id="ws-animation-title">Animation</h3>
        <p className="ws-muted">Windows glide to their tiles when the layout changes. They never delay focus, keys or where windows end up, and Workspace switches don’t animate.</p>
        <div className="ws-toggle"><Switch label="Animate retiling" checked={animate} disabled={disabled}
          onChange={(on) => setAnimation({ retile: on })} /> <span aria-hidden="true">Animate retiling</span></div>
        {animate && <>
          <NumberField label="Duration" unit="ms" max={MAX_ANIMATION_MS} value={animation.duration ?? DEFAULT_ANIMATION_MS} disabled={disabled}
            onCommit={(value) => value !== null && setAnimation({ duration: value })} />
          <ChoiceCards<Easing> label="Easing" value={animation.easing ?? "ease-out"} disabled={disabled}
            onChange={(easing) => setAnimation({ easing })}
            options={[
              { value: "ease-out", title: "Ease out", text: "Quick to start, settling gently." },
              { value: "ease-in-out", title: "Ease in-out", text: "Gentle at both ends." },
              { value: "linear", title: "Linear", text: "A constant speed." },
            ]} />
          <p className="ws-muted">Windows that can’t keep up jump to their tiles, and nothing animates while macOS is set to Reduce motion.</p>
        </>}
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
