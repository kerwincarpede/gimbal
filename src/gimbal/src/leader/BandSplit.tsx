import { useLayoutEffect, useRef } from "react";
import { BAND, fitBand, hasSlack, MAP_CHROME, measuredChrome } from "./band";

/**
 * The splitter between the keymap band and the menu tree below it. Dragging
 * or the arrow keys give the keymap more or less of the page; its keys shrink
 * to fit. A double-click puts it back.
 */
export default function BandSplit({ band, onBand }: { band: number; onBand: (next: number) => void }) {
  const drag = useRef<{ y: number; band: number; height: number; id: number } | null>(null);
  const self = useRef<HTMLDivElement>(null);
  const percent = Math.round(band * 100);
  // Keeps the band to what its content can fill, so every drag and key press
  // moves something: once the map's width holds the keys, extra height is empty.
  useLayoutEffect(() => {
    const top = self.current?.previousElementSibling;
    const page = self.current?.parentElement;
    const board = top?.querySelector<HTMLElement>(".kbfull");
    const map = board?.closest<HTMLElement>(".kbmap");
    const centre = board?.closest<HTMLElement>(".lc-centre");
    if (!top || !page || !board || !map || !centre) return;
    const rows = Number(map.style.getPropertyValue("--rows"));
    const key = board.getBoundingClientRect().height / rows;
    const room = top.getBoundingClientRect().height;
    const start = top.getBoundingClientRect().top;
    const bottom = (column: Element) => {
      const last = column.lastElementChild;
      if (!last) return 0;
      const padding = parseFloat(getComputedStyle(column).paddingBottom) || 0;
      return last.getBoundingClientRect().bottom + padding - start;
    };
    const mapHeight = bottom(centre);
    if (!(key > 0 && room > 0 && mapHeight > 0)) return;
    const chrome = parseFloat(page.style.getPropertyValue("--map-chrome")) || MAP_CHROME;
    if (hasSlack(key, room, rows, chrome)) {
      const natural = Math.max(0, ...[...top.children].map(bottom));
      const fitted = fitBand(band, natural, page.getBoundingClientRect().height);
      if (fitted !== band) onBand(fitted);
    } else if (mapHeight > room + 1) {
      // The map is taller than the band: leave more room for what surrounds the keys.
      page.style.setProperty("--map-chrome", `${measuredChrome(mapHeight, key, rows)}px`);
    }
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
