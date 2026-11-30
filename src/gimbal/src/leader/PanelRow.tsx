import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Icon } from "../app/icons";

const panels = {
  leaders: { initial: 300, min: 190, max: 560, direction: 1, row: "lc-top", fold: null },
  inspector: { initial: 460, min: 280, max: 800, direction: -1, row: "lc-bottom", fold: "Details" },
};

/** Reads a remembered value, or null when storage is unavailable or empty. */
function remembered(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** Remembers a value when storage is available. */
function remember(key: string, value: string) {
  try { localStorage.setItem(key, value); } catch { /* Storage is optional. */ }
}

/**
 * Two panels side by side with a resizer between them. The inspector's row
 * puts its panel in a Details column that folds to a thin rail; the width and
 * the fold are remembered on this computer.
 */
export default function PanelRow({ panel, first, second }: {
  panel: keyof typeof panels;
  first: ReactNode;
  second: ReactNode;
}) {
  const { initial, min, max, direction, row, fold } = panels[panel];
  const storageKey = `gimbal.leaderCuts.${panel}Width`;
  const foldKey = `gimbal.leaderCuts.${panel}Folded`;
  const [preferred, setPreferred] = useState(() => {
    const stored = Number(remembered(storageKey) ?? NaN);
    return Number.isFinite(stored) && stored >= min && stored <= max ? stored : initial;
  });
  const [folded, setFolded] = useState(() => !!fold && remembered(foldKey) === "true");
  // Folding swaps the Hide button for the rail and back, so focus follows the
  // control that takes its place, but only after the user has folded.
  const toggled = useRef(false);
  const foldButton = useRef<HTMLButtonElement>(null);
  const rail = useRef<HTMLButtonElement>(null);
  const toggle = (next: boolean) => {
    toggled.current = true;
    setFolded(next);
  };
  useEffect(() => {
    if (!toggled.current) return;
    (folded ? rail : foldButton).current?.focus();
  }, [folded]);
  const container = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; width: number; id: number } | null>(null);
  const [room, setRoom] = useState(window.innerWidth);
  useEffect(() => {
    const element = container.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => setRoom(entry.contentRect.width));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  useEffect(() => remember(storageKey, String(preferred)), [preferred, storageKey]);
  useEffect(() => {
    if (fold) remember(foldKey, String(folded));
  }, [fold, folded, foldKey]);
  const limit = Math.max(min, Math.min(max, Math.floor(room / 2)));
  const width = Math.min(limit, preferred);
  const resize = (value: number) => setPreferred(Math.max(min, Math.min(limit, value)));

  if (fold && folded) {
    return (
      <div className={`${row} folded`} ref={container}>
        {first}
        <button ref={rail} type="button" className="lc-rail" aria-expanded={false} aria-label={`Show ${fold.toLowerCase()}`} title={`Show ${fold.toLowerCase()}`} onClick={() => toggle(false)}>
          <Icon name="back" />
          <span>{fold}</span>
        </button>
      </div>
    );
  }

  return (
    <div className={row} ref={container} style={{ "--panel-width": `${width}px` } as CSSProperties}>
      {first}
      <div role="separator" aria-label={`Resize ${panel}`} aria-orientation="vertical"
        aria-valuemin={min} aria-valuemax={limit} aria-valuenow={width} aria-valuetext={`${width} pixels`}
        tabIndex={0} className="lc-resizer" title="Drag to resize · double-click to reset"
        onPointerDown={(event) => {
          if (!event.isPrimary || event.button !== 0) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          drag.current = { x: event.clientX, width, id: event.pointerId };
        }}
        onPointerMove={(event) => {
          const start = drag.current;
          if (start && start.id === event.pointerId) resize(start.width + direction * (event.clientX - start.x));
        }}
        onLostPointerCapture={() => { drag.current = null; }}
        onDoubleClick={() => setPreferred(initial)}
        onKeyDown={(event) => {
          const step = (event.shiftKey ? 64 : 16) * direction;
          switch (event.key) {
            case "ArrowLeft": resize(width - step); break;
            case "ArrowRight": resize(width + step); break;
            case "Home": resize(min); break;
            case "End": resize(limit); break;
            default: return;
          }
          event.preventDefault();
          event.stopPropagation();
        }}
      />
      {fold ? (
        <div className="lc-col">
          <div className="lc-col-head">
            <span>{fold}</span>
            <button ref={foldButton} type="button" className="icon-btn lc-fold" aria-expanded={true} aria-label={`Hide ${fold.toLowerCase()}`} title={`Hide ${fold.toLowerCase()}`} onClick={() => toggle(true)}>
              <Icon name="chev" />
            </button>
          </div>
          {second}
        </div>
      ) : second}
    </div>
  );
}
