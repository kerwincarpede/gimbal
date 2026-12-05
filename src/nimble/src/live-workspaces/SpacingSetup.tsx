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

export function SpacingPreview({ display, gaps, layout = "tiles", accordion = DEFAULT_ACCORDION }: {
  display: DisplayInfo | undefined;
  gaps: Gaps;
  layout?: "tiles" | "accordion";
  accordion?: number;
}) {
  const work = display?.workArea;
  const width = work?.width || 1600;
  const height = work?.height || 900;
  const available = work && display?.availableArea;
  const systemBottomInset = display?.systemBottomInset ?? 0;
  const showReservations = !!available || systemBottomInset > 0;
  const displayHeight = height + systemBottomInset;
  const free = available && work
    ? { ...available, x: available.x - work.x, y: available.y - work.y }
    : { x: 0, y: 0, width, height };
  const [top, bottom] = bounded(gaps.top, gaps.bottom, free.height);
  const [left, right] = bounded(gaps.left, gaps.right, free.width);
  const area = { x: free.x + left, y: free.y + top, width: Math.max(0, free.width - left - right), height: Math.max(0, free.height - top - bottom) };
  const column = Math.max(0, (area.width - gaps.horizontal) / 2);
  const row = Math.max(0, (area.height - gaps.vertical) / 2);
  const radius = width / 160;
  const label = (x: number, y: number, text: string) => (
    <text x={x} y={y} className="ws-gap-label" textAnchor="middle" dominantBaseline="middle" fontSize={Math.max(width, height) / 32}>{text}</text>
  );
  const edges = { top, bottom, left, right };
  const offset = accordion > 0 ? Math.min(Math.max(accordion, area.width / 16), area.width / 6) : 0;
  const described = layout === "accordion"
    ? `${display?.name ?? "Display"} with gaps: Accordion, ${accordion} offset, ${top} top, ${bottom} bottom, ${left} left, ${right} right`
    : `${display?.name ?? "Display"} with gaps: ${gaps.horizontal} side by side, ${gaps.vertical} stacked, ${top} top, ${bottom} bottom, ${left} left, ${right} right`;
  const barDescription = available ? ". Workspace bar space reserved." : "";
  const systemDescription = systemBottomInset > 0 ? `${available ? " " : ". "}macOS reserves ${systemBottomInset} pt at the bottom.` : "";
  return (
    <div className="ws-preview" role="img" aria-label={`${described}${barDescription}${systemDescription}`}>
      {SIDES.map((side) => <span key={side} className={`ws-preview-edge ${side}`}>{edges[side]} {side}</span>)}
      <svg viewBox={`0 0 ${width} ${displayHeight}`} aria-hidden="true">
        <rect className={showReservations ? "ws-preview-screen reserved" : "ws-preview-screen"} x={0} y={0} width={width} height={displayHeight} rx={width / 80} />
        {showReservations && <rect className="ws-preview-screen" {...free} rx={width / 80} />}
        {layout === "accordion" ? <>
          <rect className="ws-preview-tile back" x={area.x} y={area.y} width={Math.max(0, area.width - offset)} height={area.height} rx={radius} />
          <rect className="ws-preview-tile back" x={area.x + offset} y={area.y} width={Math.max(0, area.width - offset)} height={area.height} rx={radius} />
          <rect className="ws-preview-tile" x={area.x + offset} y={area.y} width={Math.max(0, area.width - 2 * offset)} height={area.height} rx={radius} />
          {label(area.x + offset / 2, area.y + area.height / 2, String(accordion))}
        </> : <>
          <rect className="ws-preview-tile" x={area.x} y={area.y} width={column} height={area.height} rx={radius} />
          <rect className="ws-preview-tile" x={area.x + column + gaps.horizontal} y={area.y} width={column} height={row} rx={radius} />
          <rect className="ws-preview-tile" x={area.x + column + gaps.horizontal} y={area.y + row + gaps.vertical} width={column} height={row} rx={radius} />
          {label(area.x + column + gaps.horizontal / 2, area.y + area.height / 2, String(gaps.horizontal))}
          {label(area.x + column + gaps.horizontal + column / 2, area.y + row + gaps.vertical / 2, String(gaps.vertical))}
        </>}
      </svg>
    </div>
  );
}

function summary(gaps: Gaps): string {
  const between = gaps.horizontal === gaps.vertical ? `${gaps.horizontal} between` : `${gaps.horizontal} side by side · ${gaps.vertical} stacked`;
  const edges = SIDES.every((side) => gaps[side] === gaps.top) ? `${gaps.top} around the edge` : SIDES.map((side) => `${gaps[side]} ${side}`).join(" · ");
  return `${between} · ${edges}`;
}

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
  const accordion = tiling.layout === "accordion";
  const shared = effectiveGaps({ ...tiling, displays: [] }, undefined, displays);
  const away = rules.map((rule, index) => ({ rule, index })).filter(({ index }) => !displayOf(rules, index, displays));
  const setRule = (rule: DisplayRule, index: number, field: keyof Gaps) => (value: number | null) => setRules((now) => {
    const at = findRule(now, rule, index);
    return now.map((old, place) => (place === at ? setRuleValue(old, field, value) : old));
  });
  const removeRule = (rule: DisplayRule, index: number) => setRules((now) => {
    const at = findRule(now, rule, index);
    return now.filter((_, place) => place !== at);
  });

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
        <SpacingPreview display={shown} gaps={gaps} layout={accordion ? "accordion" : "tiles"} accordion={tiling.accordionPadding ?? DEFAULT_ACCORDION} />
        {!!shown?.systemBottomInset && <p className="ws-muted">
          macOS reserves {shown.systemBottomInset} pt below the usable area in addition to your bottom gap.
          If you use a hidden Dock and the gap looks too large, try turning <strong>Automatically hide and show the Dock</strong> off and back on in <strong>System Settings → Desktop &amp; Dock</strong>.
        </p>}
        <p className="ws-muted">
          {shownRule >= 0 ? `${shown?.name} has its own spacing. ` : "Every display uses the shared spacing. "}
          {accordion
            ? "Your layout is Accordion: windows overlap, so the gaps between windows apply only to tiles grouped inside it."
            : "Nimble’s own window isn’t tiled, so it doesn’t move."}
        </p>
      </section>
      <section className="ws-card" aria-labelledby="ws-between-title">
        <h3 id="ws-between-title">Between windows</h3>
        {accordion && <p className="ws-muted">Used by Tiles. Accordion overlaps windows by the offset below instead.</p>}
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
        <h3 id="ws-per-display-title">Each display</h3>
        <p className="ws-muted">Window gaps start at the edges of the usable display area after the system and the Workspace bar reserve space.</p>
        <ul className="ws-displays">
          {displays.map((display) => {
            const index = ruleFor(rules, display, displays);
            const rule = rules[index];
            const own = rule ? ownValues(rule) : {};
            const effective = effectiveGaps(tiling, display, displays);
            return (
              <li key={display.id} className="ws-display">
                <div className="ws-display-head">
                  <span><strong>{display.name}</strong><small className="ws-muted">{display.primary ? "Main · " : ""}{rule ? "Own spacing" : "Shared spacing"}</small></span>
                  <Switch label={`Own spacing for ${display.name}`} checked={!!rule} disabled={disabled}
                    onChange={(on) => on
                      ? setRules((now) => [...now, newRule(display, displays)])
                      : rule && removeRule(rule, index)} />
                </div>
                {rule
                  ? <div className="ws-display-fields">
                    {COLUMNS.map(([field, column]) => (
                      <NumberField key={field} label={column} accessibleName={`${display.name} ${column}`} unit="" optional bold={own[field] !== undefined}
                        value={own[field]} placeholder={shared[field]} disabled={disabled}
                        onCommit={setRule(rule, index, field)} />
                    ))}
                    <small className="ws-muted">Empty fields use the shared value, shown in grey.</small>
                  </div>
                  : <small className="ws-muted">{summary(effective)}</small>}
              </li>
            );
          })}
          {away.map(({ rule, index }) => {
            const name = rule.name ?? (rule.id ? `ID ${rule.id}` : `Rule ${index + 1}`);
            const own = ownValues(rule);
            const set = COLUMNS.filter(([field]) => own[field] !== undefined).map(([field, column]) => `${own[field]} ${column.toLowerCase()}`);
            return (
              <li key={`${rule.id ?? ""}|${rule.name ?? ""}|${index}`} className="ws-display away">
                <div className="ws-display-head">
                  <span><strong>{name}</strong><small className="ws-muted">Not connected · kept for when it is</small></span>
                  <button type="button" className="btn ghost" disabled={disabled} aria-label={`Remove ${name} spacing`}
                    onClick={() => removeRule(rule, index)}>Remove</button>
                </div>
                <small className="ws-muted">{set.length ? set.join(" · ") : "Uses the shared spacing"}</small>
              </li>
            );
          })}
        </ul>
      </section>
    </>
  );
}
