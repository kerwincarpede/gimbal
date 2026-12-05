import { useLayoutEffect, useRef, type RefObject } from "react";
import { reducedMotion } from "../app/motion";

/** The studio's base durations, before the preset's speed multiplies them. */
export const BASE_MS = { fast: 140, base: 240, slow: 420 } as const;

/** The spring the preset's bounce sets, matching --motion-spring in presetStyle.ts. */
export function spring(bounce: number): string {
  return `cubic-bezier(.34, ${(1 + 0.56 * bounce).toFixed(2)}, .64, 1)`;
}

function canAnimate(element: Element | null | undefined): element is HTMLElement {
  return Boolean(element) && !reducedMotion() && typeof Element.prototype.animate === "function";
}

/**
 * Glides the current Workspace's marker from where it was to its new slot,
 * through the notch when it crosses it. Instant under Reduce motion.
 */
export function useMarkerGlide(root: RefObject<HTMLElement | null>, current: string | null, enabled: boolean, speed: number, bounce: number) {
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
      duration: BASE_MS.slow * speed,
      easing: spring(bounce),
    });
  }, [root, current, enabled, speed, bounce]);
}

/** Where the last panel sat and when it went, so the next one can move from there. */
let lastPanel: { left: number; at: number } | null = null;

/** Remembers a closing panel's place for a panel that opens right after it. */
export function rememberPanel(panel: HTMLElement) {
  lastPanel = { left: panel.getBoundingClientRect().left, at: performance.now() };
}

/**
 * Moves a panel that replaces another straight from the old place to the
 * new one, instead of growing again. Returns whether it moved.
 */
export function movePanelFromLast(panel: HTMLElement, speed: number, bounce: number): boolean {
  const from = lastPanel;
  lastPanel = null;
  if (!from || performance.now() - from.at > 200 || !canAnimate(panel)) return false;
  const dx = from.left - panel.getBoundingClientRect().left;
  if (Math.abs(dx) < 0.5) return false;
  panel.style.animation = "none";
  panel.animate([{ transform: `translateX(${dx}px)` }, { transform: "none" }], {
    duration: BASE_MS.base * speed,
    easing: spring(bounce),
  });
  return true;
}

/** Shrinks the open panel back into its capsule, then resolves. Instant under Reduce motion. */
export async function closeIntoCapsule(bar: HTMLElement | null, speed: number): Promise<void> {
  const panel = bar?.querySelector<HTMLElement>(".bar-panel");
  if (!canAnimate(panel)) return;
  const animation = panel.animate([
    { opacity: 1, transform: "none", clipPath: "inset(0 0 0 0 round var(--panel-r, 16px))" },
    { opacity: 0, transform: "scale(.92)", clipPath: "inset(0 0 70% 0 round var(--panel-r, 16px))" },
  ], { duration: BASE_MS.fast * speed, easing: "cubic-bezier(.3, .7, .1, 1)", fill: "forwards" });
  await animation.finished.catch(() => {});
}
