import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";

const panels = {
  leaders: { initial: 268, min: 190, max: 560, direction: 1, row: "lc-top" },
  inspector: { initial: 460, min: 280, max: 800, direction: -1, row: "lc-bottom" },
};

export default function PanelRow({ panel, first, second }: {
  panel: keyof typeof panels;
  first: ReactNode;
  second: ReactNode;
}) {
  const { initial, min, max, direction, row } = panels[panel];
  const storageKey = `gimbal.leaderCuts.${panel}Width`;
  const [preferred, setPreferred] = useState(() => {
    try {
      const stored = Number(localStorage.getItem(storageKey));
      if (Number.isFinite(stored) && stored >= min && stored <= max) return stored;
    } catch { /* Use the default if storage is unavailable. */ }
    return initial;
  });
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
  useEffect(() => {
    try { localStorage.setItem(storageKey, String(preferred)); } catch { /* Storage is optional. */ }
  }, [preferred, storageKey]);
  const limit = Math.max(min, Math.min(max, Math.floor(room / 2)));
  const width = Math.min(limit, preferred);
  const resize = (value: number) => setPreferred(Math.max(min, Math.min(limit, value)));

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
      {second}
    </div>
  );
}
