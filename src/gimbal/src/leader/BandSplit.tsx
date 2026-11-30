import { useLayoutEffect, useRef } from "react";
import { BAND, bandCap, MAP_CHROME, measuredChrome, widthKey } from "./band";

/**
 * The splitter between the keymap band and the menu tree below it. Dragging
 * or the arrow keys give the keymap more or less of the page; its keys shrink
 * to fit. A double-click puts it back.
 */
export default function BandSplit({ band, onBand, onCap }: {
  /** The band as shown: what the user set, no taller than the map can fill. */
  band: number;
  /** Saves the band the user chose. */
  onBand: (next: number) => void;
  /** The largest band the map can fill, or null for no limit. Never saved. */
  onCap: (cap: number | null) => void;
}) {
  const drag = useRef<{ y: number; band: number; height: number; id: number } | null>(null);
  const self = useRef<HTMLDivElement>(null);
  const percent = Math.round(band * 100);
  // Works out how tall the map can usefully be, so every drag and key press
  // moves something: once the map's width holds the keys, extra height is empty.
  useLayoutEffect(() => {
    const split = self.current;
    const top = split?.previousElementSibling;
    const page = split?.parentElement;
    const map = top?.querySelector<HTMLElement>(".kbmap");
    const board = map?.querySelector<HTMLElement>(".kbfull");
    const centre = map?.closest<HTMLElement>(".lc-centre");
    // The stacked layout has no splitter, and nothing to fit.
    if (!split || !top || !page || !map || !board || !centre || getComputedStyle(split).display === "none") {
      onCap(null);
      return;
    }
    const rows = Number(map.style.getPropertyValue("--rows"));
    const cols = Number(map.style.getPropertyValue("--cols"));
    const key = board.getBoundingClientRect().height / rows;
    const widest = widthKey(map.parentElement?.getBoundingClientRect().width ?? 0, cols);
    const chrome = parseFloat(page.style.getPropertyValue("--map-chrome")) || MAP_CHROME;
    const room = top.getBoundingClientRect().height;
    const last = centre.lastElementChild;
    const padding = parseFloat(getComputedStyle(centre).paddingBottom) || 0;
    const mapHeight = last ? last.getBoundingClientRect().bottom + padding - top.getBoundingClientRect().top : 0;
    if (key > 0 && room > 0 && key < widest - 1 && mapHeight > room + 1) {
      // The band holds the keys but not all around them: leave more room for the rest.
      page.style.setProperty("--map-chrome", `${measuredChrome(mapHeight, key, rows)}px`);
    }
    onCap(bandCap(widest, rows, chrome, page.getBoundingClientRect().height));
  });
  const stop = () => {
    drag.current = null;
    self.current?.parentElement?.classList.remove("dragging");
  };
  return (
    <div
      ref={self}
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
        // No text selection while dragging.
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        event.currentTarget.parentElement?.classList.add("dragging");
        drag.current = { y: event.clientY, band, height, id: event.pointerId };
      }}
      onPointerMove={(event) => {
        const start = drag.current;
        if (start && start.id === event.pointerId) onBand(start.band + (event.clientY - start.y) / start.height);
      }}
      onLostPointerCapture={stop}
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
