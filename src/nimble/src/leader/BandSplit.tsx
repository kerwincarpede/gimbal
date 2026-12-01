import { useLayoutEffect, useRef, useState } from "react";
import { BAND, fittedBand, measuredChrome, widthKey, type Band } from "./band";
import { doublePress } from "./doublePress";

/**
 * The splitter between the keymap band and the menu tree below it. Until the
 * user moves it, the band fits the map: the highest splitter that keeps the
 * keys as big as the old default band did. Dragging it or using the arrow
 * keys sets the band; the keys shrink to fit it, and any room the map does
 * not need stays empty below it. A double-click puts it back to fitting.
 */
export default function BandSplit({ band }: {
  /** The band, as the user set it or fitted to the map. */
  band: Band;
}) {
  const drag = useRef<{ y: number; band: number; height: number; id: number } | null>(null);
  const self = useRef<HTMLDivElement>(null);
  const [pressedTwice] = useState(doublePress);
  const percent = Math.round(band.value * 100);
  // Keeps the whole map in view: measures what the map's column holds
  // besides the keys, so the keys leave exactly room for it, and fits a band
  // nobody has moved. Measures again as the window, the text size or the
  // keyboard changes what the map needs.
  useLayoutEffect(() => {
    const split = self.current;
    const page = split?.parentElement;
    if (!split || !page) return;
    const fit = () => {
      const top = split.previousElementSibling;
      const map = top?.querySelector<HTMLElement>(".kbmap");
      const board = map?.querySelector<HTMLElement>(".kbfull");
      const centre = map?.closest<HTMLElement>(".lc-centre");
      // The stacked layout has no splitter, and no band height to fit.
      if (!top || !map || !board || !centre || getComputedStyle(split).display === "none") return;
      const rows = Number(map.style.getPropertyValue("--rows"));
      const cols = Number(map.style.getPropertyValue("--cols"));
      const key = board.getBoundingClientRect().height / rows;
      const width = map.parentElement?.getBoundingClientRect().width ?? 0;
      const room = top.getBoundingClientRect().height;
      const last = centre.lastElementChild;
      const padding = parseFloat(getComputedStyle(centre).paddingBottom) || 0;
      const column = last ? last.getBoundingClientRect().bottom + padding - top.getBoundingClientRect().top : 0;
      if (!(key > 0) || room <= 0 || column <= 0) return;
      const chrome = measuredChrome(column, key, rows);
      if (!band.manual) {
        page.style.setProperty("--map-chrome", `${chrome}px`);
        const border = parseFloat(getComputedStyle(top).borderBottomWidth) || 0;
        band.fit(fittedBand({ height: page.getBoundingClientRect().height, width, rows, cols, chrome, border }));
        return;
      }
      // Only while the band's height, not the map's width, sets the keys, and the map misses the band's bottom.
      if (key < widthKey(width, cols) - 1 && Math.abs(column - room) > 1) {
        page.style.setProperty("--map-chrome", `${chrome}px`);
      }
    };
    fit();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => fit());
    observer.observe(page);
    const centre = split.previousElementSibling?.querySelector(".lc-centre");
    for (const child of Array.from(centre?.children ?? [])) observer.observe(child);
    return () => observer.disconnect();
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
          band.reset();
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
        drag.current = { y: event.clientY, band: band.value, height, id: event.pointerId };
      }}
      onPointerMove={(event) => {
        const start = drag.current;
        if (start && start.id === event.pointerId) band.set(start.band + (event.clientY - start.y) / start.height);
      }}
      onLostPointerCapture={stop}
      onDoubleClick={band.reset}
      onKeyDown={(event) => {
        const step = event.shiftKey ? 0.08 : 0.02;
        switch (event.key) {
          case "ArrowUp": band.set(band.value - step); break;
          case "ArrowDown": band.set(band.value + step); break;
          case "Home": band.set(BAND.min); break;
          case "End": band.set(BAND.max); break;
          default: return;
        }
        event.preventDefault();
        event.stopPropagation();
      }}
    />
  );
}
