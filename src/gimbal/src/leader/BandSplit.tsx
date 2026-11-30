import { useEffect, useRef, useState } from "react";
import { remember, remembered } from "./storage";

/** The keymap band's share of the page's height: its default and limits. */
export const BAND = { initial: 0.65, min: 0.3, max: 0.85 };
const STORAGE_KEY = "gimbal.leaderCuts.mapHeight";

/** `value` kept between the band's limits, to a hundredth. */
export function clampBand(value: number): number {
  if (!Number.isFinite(value)) return BAND.initial;
  return Math.round(Math.max(BAND.min, Math.min(BAND.max, value)) * 100) / 100;
}

/** The keymap band's share of the page, remembered on this computer. */
export function useBand(): [number, (next: number) => void] {
  const [band, setBand] = useState(() => {
    const stored = remembered(STORAGE_KEY);
    return stored === null ? BAND.initial : clampBand(Number(stored));
  });
  useEffect(() => remember(STORAGE_KEY, String(band)), [band]);
  return [band, (next: number) => setBand(clampBand(next))];
}

/**
 * The splitter between the keymap band and the menu tree below it. Dragging
 * or the arrow keys give the keymap more or less of the page; its keys shrink
 * to fit. A double-click puts it back.
 */
export default function BandSplit({ band, onBand }: { band: number; onBand: (next: number) => void }) {
  const drag = useRef<{ y: number; band: number; height: number; id: number } | null>(null);
  const percent = Math.round(band * 100);
  return (
    <div
      role="separator"
      aria-label="Resize keyboard map"
      aria-orientation="horizontal"
      aria-valuemin={BAND.min * 100}
      aria-valuemax={BAND.max * 100}
      aria-valuenow={percent}
      aria-valuetext={`${percent}% of the page`}
      tabIndex={0}
      className="lc-split"
      title="Drag to resize · double-click to reset"
      onPointerDown={(event) => {
        if (!event.isPrimary || event.button !== 0) return;
        const height = event.currentTarget.parentElement?.getBoundingClientRect().height ?? 0;
        if (height <= 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { y: event.clientY, band, height, id: event.pointerId };
      }}
      onPointerMove={(event) => {
        const start = drag.current;
        if (start && start.id === event.pointerId) onBand(start.band + (event.clientY - start.y) / start.height);
      }}
      onLostPointerCapture={() => {
        drag.current = null;
      }}
      onDoubleClick={() => onBand(BAND.initial)}
      onKeyDown={(event) => {
        const step = event.shiftKey ? 0.08 : 0.02;
        switch (event.key) {
          case "ArrowUp": onBand(band - step); break;
          case "ArrowDown": onBand(band + step); break;
          case "Home": onBand(BAND.min); break;
          case "End": onBand(BAND.max); break;
          default: return;
        }
        event.preventDefault();
        event.stopPropagation();
      }}
    />
  );
}
