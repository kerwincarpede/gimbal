import { useLayoutEffect, useRef, useState } from "react";
import { BAND, measuredChrome, widthKey } from "./band";
import { doublePress } from "./doublePress";

/**
 * The splitter between the keymap band and the menu tree below it. The band
 * is exactly the share of the page the user sets here, by dragging or with
 * the arrow keys; the keys shrink to fit it, and any room the map does not
 * need stays empty below it. A double-click puts it back.
 */
export default function BandSplit({ band, onBand }: {
  /** The band's share of the page, as the user set it. */
  band: number;
  /** Saves the band the user chose. */
  onBand: (next: number) => void;
}) {
  const drag = useRef<{ y: number; band: number; height: number; id: number } | null>(null);
  const self = useRef<HTMLDivElement>(null);
  const [pressedTwice] = useState(doublePress);
  const percent = Math.round(band * 100);
  // Keeps the whole map in view when its height is what limits the keys:
  // measures what the map's column holds besides the keys, so the keys leave
  // exactly room for it. This sizes the keys only; the band stays as set.
  useLayoutEffect(() => {
    const split = self.current;
    const top = split?.previousElementSibling;
    const map = top?.querySelector<HTMLElement>(".kbmap");
    const board = map?.querySelector<HTMLElement>(".kbfull");
    const centre = map?.closest<HTMLElement>(".lc-centre");
    const page = split?.parentElement;
    // The stacked layout has no splitter, and no band height to fit.
    if (!split || !top || !page || !map || !board || !centre || getComputedStyle(split).display === "none") return;
    const rows = Number(map.style.getPropertyValue("--rows"));
    const cols = Number(map.style.getPropertyValue("--cols"));
    const key = board.getBoundingClientRect().height / rows;
    const widest = widthKey(map.parentElement?.getBoundingClientRect().width ?? 0, cols);
    const room = top.getBoundingClientRect().height;
    const last = centre.lastElementChild;
    const padding = parseFloat(getComputedStyle(centre).paddingBottom) || 0;
    const column = last ? last.getBoundingClientRect().bottom + padding - top.getBoundingClientRect().top : 0;
    // Only while the band's height, not the map's width, sets the keys, and the map misses the band's bottom.
    if (key > 0 && room > 0 && column > 0 && key < widest - 1 && Math.abs(column - room) > 1) {
      page.style.setProperty("--map-chrome", `${measuredChrome(column, key, rows)}px`);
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
        if (pressedTwice(event.timeStamp, event.clientX, event.clientY)) {
          event.preventDefault();
          onBand(BAND.initial);
          return;
        }
        const height = event.currentTarget.parentElement?.getBoundingClientRect().height ?? 0;
        if (height <= 0) return;
        // No text selection while dragging. That also stops the click
        // focusing the splitter, so focus it here for the arrow keys.
        event.preventDefault();
        event.currentTarget.focus();
        event.currentTarget.setPointerCapture?.(event.pointerId);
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
