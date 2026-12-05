import { useLayoutEffect, useRef, type RefObject } from "react";
import { reducedMotion } from "../app/motion";

export const BASE_MS = { fast: 140, base: 240, slow: 420 } as const;

export function spring(bounce: number): string {
  return `cubic-bezier(.34, ${(1 + 0.56 * bounce).toFixed(2)}, .64, 1)`;
}

const MOVE_EASE = "cubic-bezier(.3, .7, .1, 1)";

function canAnimate(element: Element | null | undefined): element is HTMLElement {
  return Boolean(element) && !reducedMotion() && typeof Element.prototype.animate === "function";
}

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

export const PANEL_MOVING = "bar-panel-moving";

function holdGlass(panel: HTMLElement, animation: { finished: Promise<unknown> }) {
  panel.classList.add(PANEL_MOVING);
  const release = () => { panel.classList.remove(PANEL_MOVING); };
  animation.finished.then(release, release);
}

let lastPanel: { left: number; width: number; height: number; at: number } | null = null;

export function rememberPanel(panel: HTMLElement) {
  const box = panel.getBoundingClientRect();
  lastPanel = { left: box.left, width: box.width, height: box.height, at: performance.now() };
}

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

function announce(element: HTMLElement) {
  element.dispatchEvent(new Event(MOTION_EVENT, { bubbles: true }));
}

export const MOTION_EVENT = "bar:motion";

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
