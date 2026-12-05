import { useLayoutEffect, useRef, type RefObject } from "react";
import { reducedMotion } from "../app/motion";

/** The studio's base durations, before the preset's speed multiplies them. */
export const BASE_MS = { fast: 140, base: 240, slow: 420 } as const;

/** The spring the preset's bounce sets, matching --motion-spring in presetStyle.ts. */
export function spring(bounce: number): string {
  return `cubic-bezier(.34, ${(1 + 0.56 * bounce).toFixed(2)}, .64, 1)`;
}

/** The curve for moving a marker or panel: it eases out and never passes its place. */
const MOVE_EASE = "cubic-bezier(.3, .7, .1, 1)";

function canAnimate(element: Element | null | undefined): element is HTMLElement {
  return Boolean(element) && !reducedMotion() && typeof Element.prototype.animate === "function";
}

/**
 * Glides the current Workspace's marker from where it was to its new slot,
 * through the notch when it crosses it. The glide is quick and settles
 * without overshoot, so a switch feels instant and the marker never passes
 * the end of its row. Instant under Reduce motion.
 */
export function useMarkerGlide(root: RefObject<HTMLElement | null>, current: string | null, enabled: boolean, speed: number, sweep = false) {
  const last = useRef<DOMRect | null>(null);
  useLayoutEffect(() => {
    const marker = root.current?.querySelector<HTMLElement>("nav [aria-current]");
    const now = marker?.getBoundingClientRect() ?? null;
    const before = last.current;
    last.current = now;
    if (!enabled || !before || !now || !canAnimate(marker)) return;
    const dx = before.left - now.left;
    if (Math.abs(dx) < 0.5) return;
    marker.animate([{ transform: `translateX(${dx}px)` }, { transform: "none" }], {
      duration: BASE_MS.fast * speed,
      easing: MOVE_EASE,
    });
    // Notch sweep: a light runs along the notch the way the marker went.
    const light = sweep ? root.current?.querySelector<HTMLElement>(".bar-sweep > i") : null;
    if (light) {
      const [from, to] = dx > 0 ? ["250%", "-100%"] : ["-100%", "250%"];
      light.animate([
        { transform: `translateX(${from})`, opacity: 0 },
        { opacity: 1, offset: 0.4 },
        { transform: `translateX(${to})`, opacity: 0 },
      ], { duration: BASE_MS.base * speed, easing: MOVE_EASE });
    }
  }, [root, current, enabled, speed, sweep]);
}


/** Class on a panel while a scripted move or close runs: native glass leaves it until it ends. */
export const PANEL_MOVING = "bar-panel-moving";

/**
 * Native glass cannot follow a clipped, scaled panel frame for frame, so
 * while the animation runs the panel keeps its tinted CSS surface and the
 * glass is reported again once it ends.
 */
function holdGlass(panel: HTMLElement, animation: { finished: Promise<unknown> }) {
  panel.classList.add(PANEL_MOVING);
  const release = () => { panel.classList.remove(PANEL_MOVING); };
  animation.finished.then(release, release);
}

/** Where the last panel sat, how big it was and when it went, so the next one can move from there. */
let lastPanel: { left: number; width: number; height: number; at: number } | null = null;

/** Remembers a closing panel's place for a panel that opens right after it. */
export function rememberPanel(panel: HTMLElement) {
  const box = panel.getBoundingClientRect();
  lastPanel = { left: box.left, width: box.width, height: box.height, at: performance.now() };
}

/**
 * Glides a panel that replaces another from the old place to the new one, and
 * resizes it from the old size instead of growing again: a larger panel is
 * revealed from the old size with a clip, a smaller one shrinks into its size
 * from the old size with a scale. Returns whether it moved.
 */
export function movePanelFromLast(panel: HTMLElement, speed: number): boolean {
  const from = lastPanel;
  lastPanel = null;
  if (!from || performance.now() - from.at > 200 || !canAnimate(panel)) return false;
  const box = panel.getBoundingClientRect();
  const dx = from.left - box.left;
  const narrower = Math.max(0, box.width - from.width);
  const shorter = Math.max(0, box.height - from.height);
  const scaleX = box.width > 0 ? Math.max(1, from.width / box.width) : 1;
  const scaleY = box.height > 0 ? Math.max(1, from.height / box.height) : 1;
  if (Math.abs(dx) < 0.5 && narrower < 0.5 && shorter < 0.5 && scaleX - 1 < 0.002 && scaleY - 1 < 0.002) return false;
  const round = "round var(--panel-r, 16px)";
  panel.style.animation = "none";
  // An overshooting spring would carry the panel past its place, off the
  // window or the display, so a move settles without overshoot.
  const animation = panel.animate([
    { transform: `translateX(${dx}px) scale(${scaleX}, ${scaleY})`, transformOrigin: "0 0", clipPath: `inset(0 ${narrower}px ${shorter}px 0 ${round})` },
    { transform: "none", transformOrigin: "0 0", clipPath: `inset(0 0 0 0 ${round})` },
  ], {
    duration: BASE_MS.base * speed,
    easing: MOVE_EASE,
  });
  holdGlass(panel, animation);
  announce(panel);
  return true;
}

/** Tells the bar's glass to follow a scripted animation until it finishes. */
function announce(element: HTMLElement) {
  element.dispatchEvent(new Event(MOTION_EVENT, { bubbles: true }));
}

/** Fired on an element when barMotion starts animating it. */
export const MOTION_EVENT = "bar:motion";

/**
 * Shrinks the open panel back into its capsule. Returns the animation's end,
 * or null when there is nothing to animate, such as under Reduce motion.
 */
export function closeIntoCapsule(bar: HTMLElement | null, speed: number): Promise<void> | null {
  const panel = bar?.querySelector<HTMLElement>(".bar-panel");
  if (!canAnimate(panel)) return null;
  const animation = panel.animate([
    { opacity: 1, transform: "none", clipPath: "inset(0 0 0 0 round var(--panel-r, 16px))" },
    { opacity: 0, transform: "scale(.92)", clipPath: "inset(0 0 70% 0 round var(--panel-r, 16px))" },
  ], { duration: BASE_MS.fast * speed, easing: "cubic-bezier(.3, .7, .1, 1)", fill: "forwards" });
  holdGlass(panel, animation);
  announce(panel);
  return animation.finished.then(() => {}, () => {});
}
