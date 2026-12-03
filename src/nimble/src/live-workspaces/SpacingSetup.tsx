import { useId, useState } from "react";
import { Switch } from "../app/controls";
import { NumberField, type SetupProps } from "./SetupControls";
import {
  DEFAULT_ACCORDION, SIDES, bounded, displayOf, effectiveGaps, findRule, innerAxes, linkInner, linkOuter, linked, newRule,
  outerSides, ownValues, ruleFor, setGap, setRuleValue, type DisplayInfo, type DisplayRule, type Gaps, type TilingSettings,
} from "./tiling";

const SIDE_NAMES = { top: "Top", bottom: "Bottom", left: "Left", right: "Right" } as const;
const COLUMNS: [keyof Gaps, string][] = [
  ["horizontal", "Side by side"], ["vertical", "Stacked"],
  ["top", "Top"], ["bottom", "Bottom"], ["left", "Left"], ["right", "Right"],
];

/**
 * The chosen display drawn with the gaps in effect on it: three tiles, one
 * full height beside two stacked, inside the edge gaps.
 */
export function SpacingPreview({ display, gaps }: { display: DisplayInfo | undefined; gaps: Gaps }) {
  const width = display?.workArea?.width || 1600;
  const height = display?.workArea?.height || 900;
  const [top, bottom] = bounded(gaps.top, gaps.bottom, height);
  const [left, right] = bounded(gaps.left, gaps.right, width);
  const area = { x: left, y: top, width: Math.max(0, width - left - right), height: Math.max(0, height - top - bottom) };
  const column = Math.max(0, (area.width - gaps.horizontal) / 2);
  const row = Math.max(0, (area.height - gaps.vertical) / 2);
  const label = (x: number, y: number, text: string) => (
    <text x={x} y={y} className="ws-gap-label" textAnchor="middle" dominantBaseline="middle" fontSize={Math.max(width, height) / 32}>{text}</text>
  );
  const edges = { top, bottom, left, right };
  return (
    <div className="ws-preview" role="img"
      aria-label={`${display?.name ?? "Display"} with gaps: ${gaps.horizontal} side by side, ${gaps.vertical} stacked, ${top} top, ${bottom} bottom, ${left} left, ${right} right`}>
      {SIDES.map((side) => <span key={side} className={`ws-preview-edge ${side}`}>{edges[side]} {side}</span>)}
      <svg viewBox={`0 0 ${width} ${height}`} aria-hidden="true">
        <rect className="ws-preview-screen" x={0} y={0} width={width} height={height} rx={width / 80} />
        <rect className="ws-preview-tile" x={area.x} y={area.y} width={column} height={area.height} rx={width / 160} />
        <rect className="ws-preview-tile" x={area.x + column + gaps.horizontal} y={area.y} width={column} height={row} rx={width / 160} />
        <rect className="ws-preview-tile" x={area.x + column + gaps.horizontal} y={area.y + row + gaps.vertical} width={column} height={row} rx={width / 160} />
        {label(area.x + column + gaps.horizontal / 2, area.y + area.height / 2, String(gaps.horizontal))}
        {label(area.x + column + gaps.horizontal + column / 2, area.y + row + gaps.vertical / 2, String(gaps.vertical))}
      </svg>
    </div>
  );
}

/** Gaps between windows and around the edge, globally and per display. */
export default function SpacingSetup({ snapshot, disabled, save, saveStatus }: SetupProps) {
  const tiling: TilingSettings = snapshot.tiling ?? {};
  const displays: DisplayInfo[] = snapshot.status.displays;
  const rules = tiling.displays ?? [];
  const [chosen, setChosen] = useState<string | null>(null);
  const previewId = useId();
  const shown = displays.find((display) => display.id === chosen) ?? displays.find((display) => display.primary) ?? displays[0];
  const gaps = effectiveGaps(tiling, shown, displays);
  const inner = innerAxes(tiling.inner);
  const outer = outerSides(tiling.outer);
  const innerLinked = linked(tiling.inner);
  const outerLinked = linked(tiling.outer);
  const shownRule = shown ? ruleFor(rules, shown, displays) : -1;
  const setGlobal = (field: keyof Gaps) => (value: number | null) => value !== null && void save((current) => setGap(current, field, value));
  const setRules = (change: (rules: DisplayRule[]) => DisplayRule[]) => void save((current) => ({ ...current, displays: change(current.displays ?? []) }));
  const unruled = displays.filter((display) => ruleFor(rules, display, displays) < 0);

  return (
    <>
      <header>
        <h2>Spacing</h2>
        {saveStatus}
      </header>
      <p className="ws-muted">In points. Changes apply within a second while Nimble manages windows.</p>
      <section className="ws-card ws-preview-card" aria-labelledby={previewId}>
        <div className="ws-field">
          <span id={previewId}>Preview</span>
          <select aria-label="Preview display" value={shown?.id ?? ""} onChange={(event) => setChosen(event.currentTarget.value)} disabled={!displays.length}>
            {displays.map((display) => <option key={display.id} value={display.id}>{display.name}{display.primary ? " · Main" : ""}</option>)}
            {!displays.length && <option value="">No displays reported</option>}
          </select>
        </div>
        <SpacingPreview display={shown} gaps={gaps} />
        <p className="ws-muted">
          {shownRule >= 0 ? `${shown?.name} uses its own values where it sets them.` : "Labels show the gaps in effect, after any display override."}
        </p>
      </section>
      <section className="ws-card" aria-labelledby="ws-between-title">
        <h3 id="ws-between-title">Between windows</h3>
        <div className="ws-toggle"><Switch label="Same both ways" checked={innerLinked} disabled={disabled} onChange={(on) => void save((current) => linkInner(current, on))} /> <span aria-hidden="true">Same both ways</span></div>
        <div className="ws-gap-row">
          {innerLinked
            ? <NumberField label="Between windows" value={inner.horizontal} disabled={disabled} onCommit={setGlobal("horizontal")} />
            : <>
              <NumberField label="Side by side" value={inner.horizontal} disabled={disabled} onCommit={setGlobal("horizontal")} />
              <NumberField label="Stacked" value={inner.vertical} disabled={disabled} onCommit={setGlobal("vertical")} />
            </>}
        </div>
      </section>
      <section className="ws-card" aria-labelledby="ws-edge-title">
        <h3 id="ws-edge-title">Around the edge</h3>
        <div className="ws-toggle"><Switch label="Same on every side" checked={outerLinked} disabled={disabled} onChange={(on) => void save((current) => linkOuter(current, on))} /> <span aria-hidden="true">Same on every side</span></div>
        {outerLinked
          ? <NumberField label="Around the edge" value={outer.top} disabled={disabled} onCommit={setGlobal("top")} />
          : <div className="ws-edges">
            {SIDES.map((side) => <div key={side} className={`ws-edge ${side}`}>
              <NumberField label={SIDE_NAMES[side]} value={outer[side]} disabled={disabled} onCommit={setGlobal(side)} />
            </div>)}
            <div className="ws-edge screen" aria-hidden="true">Screen</div>
          </div>}
      </section>
      <section className="ws-card" aria-labelledby="ws-accordion-title">
        <h3 id="ws-accordion-title" tabIndex={-1}>Accordion offset</h3>
        <NumberField label="Accordion offset" hideLabel value={tiling.accordionPadding ?? DEFAULT_ACCORDION} disabled={disabled}
          onCommit={(value) => value !== null && void save((current) => ({ ...current, accordionPadding: value }))} />
      </section>
      <section className="ws-card" aria-labelledby="ws-per-display-title">
        <header className="ws-card-head">
          <h3 id="ws-per-display-title">Per display</h3>
          {unruled.length > 0 && <label className="ws-field">
            <span>Add a display</span>
            <select value="" disabled={disabled} onChange={(event) => {
              const display = displays.find((candidate) => candidate.id === event.currentTarget.value);
              if (display) setRules((now) => [...now, newRule(display, displays)]);
            }}>
              <option value="">Choose a display</option>
              {unruled.map((display) => <option key={display.id} value={display.id}>{display.name}</option>)}
            </select>
          </label>}
        </header>
        {rules.length > 0 && <div className="ws-display-table">
          <table>
            <thead><tr><th scope="col">Display</th>{COLUMNS.map(([field, name]) => <th key={field} scope="col">{name}</th>)}<th scope="col"><span className="ws-hidden">Remove</span></th></tr></thead>
            <tbody>{rules.map((rule, index) => {
              const display = displayOf(rules, index, displays);
              const name = rule.name ?? (rule.id ? `ID ${rule.id}` : `Rule ${index + 1}`);
              const own = ownValues(rule);
              const inherited = effectiveGaps({ ...tiling, displays: [] }, undefined, displays);
              return (
                <tr key={`${rule.id ?? ""}|${rule.name ?? ""}|${index}`}>
                  <th scope="row">{name}<small>{display ? (rule.id ? `${display.name} · by ID` : rule.name !== display.name ? display.name : "Connected") : "Not connected · kept"}</small></th>
                  {COLUMNS.map(([field, column]) => (
                    <td key={field}>
                      <NumberField label={`${name} ${column}`} hideLabel unit="" optional bold={own[field] !== undefined}
                        value={own[field]} placeholder={inherited[field]} disabled={disabled}
                        onCommit={(value) => setRules((now) => {
                          // A queued save may have moved the row, so find it again.
                          const at = findRule(now, rule, index);
                          return now.map((old, place) => (place === at ? setRuleValue(old, field, value) : old));
                        })} />
                    </td>
                  ))}
                  <td><button type="button" className="btn ghost" disabled={disabled} aria-label={`Remove ${name} override`}
                    onClick={() => setRules((now) => {
                      const at = findRule(now, rule, index);
                      return now.filter((_, place) => place !== at);
                    })}>Remove</button></td>
                </tr>
              );
            })}</tbody>
          </table>
        </div>}
        <p className="ws-muted">Bold values are this display’s own; grey ones follow the settings above. Leave a value empty to follow them. Gaps around the edge never take more than half the screen, so large values shrink on a small display.</p>
      </section>
    </>
  );
}
