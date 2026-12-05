import { Switch } from "../../app/controls";
import { NumberField } from "../SetupControls";
import {
  clearDisplayGaps, effectiveGaps, hasOwnGaps, ownValues, ruleFor, setDisplayGap, type DisplayInfo, type Gaps, type TilingSettings,
} from "../tiling";

const GROUPS: { title: string; fields: [keyof Gaps, string][] }[] = [
  { title: "Between windows", fields: [["horizontal", "Side by side"], ["vertical", "Stacked"]] },
  { title: "Around the edge", fields: [["top", "Top"], ["bottom", "Bottom"], ["left", "Left"], ["right", "Right"]] },
];

export default function DisplayGaps({ display, displays, tiling, saveTiling }: {
  display: DisplayInfo;
  displays: DisplayInfo[];
  tiling: TilingSettings | null;
  saveTiling?: (update: (settings: TilingSettings) => TilingSettings) => void;
}) {
  const settings = tiling ?? {};
  const own = hasOwnGaps(settings, display, displays);
  const rules = settings.displays ?? [];
  const index = ruleFor(rules, display, displays);
  const values = index >= 0 ? ownValues(rules[index]) : {};
  const shared = effectiveGaps({ ...settings, displays: [] }, undefined, displays);
  const effective = effectiveGaps(settings, display, displays);
  const disabled = !saveTiling;
  const summary = effective.horizontal === effective.vertical ? `${effective.horizontal} between` : `${effective.horizontal} side by side · ${effective.vertical} stacked`;
  return (
    <section className="ws-card" aria-labelledby="ws-display-gaps">
      <h3 id="ws-display-gaps">Gaps</h3>
      <div className="ws-toggle">
        <Switch label={`Own gaps for ${display.name}`} checked={own} disabled={disabled}
          onChange={(on) => saveTiling?.((current) => on
            ? setDisplayGap(current, display, displays, "horizontal", effectiveGaps(current, display, displays).horizontal)
            : clearDisplayGaps(current, display, displays))} />
        <span aria-hidden="true">Own gaps for {display.name}</span>
      </div>
      {own
        ? <>
          {GROUPS.map(({ title, fields }) => (
            <fieldset key={title} className="ws-gap-group">
              <legend>{title}</legend>
              {fields.map(([field, label]) => (
                <NumberField key={field} label={label} accessibleName={`${display.name} ${label}`} unit="" optional bold={values[field] !== undefined}
                  value={values[field]} placeholder={shared[field]} disabled={disabled}
                  onCommit={(value) => saveTiling?.((current) => setDisplayGap(current, display, displays, field, value))} />
              ))}
            </fieldset>
          ))}
          <small className="ws-muted">In points. Empty fields use the shared gaps, shown in grey.</small>
        </>
        : <p className="ws-muted">Shared gaps: {summary} · {effective.top} top · {effective.bottom} bottom · {effective.left} left · {effective.right} right.</p>}
    </section>
  );
}
