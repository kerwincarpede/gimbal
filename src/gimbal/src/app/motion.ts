import { useLayoutEffect, useRef, type RefObject } from "react";

const EASE = "cubic-bezier(.3,.7,.1,1)";

/** Whether the user asked for less motion. */
export function reducedMotion(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * Animates keyed children (`data-k`) of `container` from where they were to
 * where they are after a render, so reordered rows glide into place.
 */
export function useFlip(container: RefObject<HTMLElement | null>, order: unknown, rows = ":scope > [data-k]") {
  const last = useRef(new Map<string, DOMRect>());
  useLayoutEffect(() => {
    const root = container.current;
    if (!root) return;
    const now = new Map<string, DOMRect>();
    const elements = [...root.querySelectorAll<HTMLElement>(rows)];
    for (const element of elements) now.set(element.dataset.k ?? "", element.getBoundingClientRect());
    if (!reducedMotion() && typeof Element.prototype.animate === "function") {
      for (const element of elements) {
        const before = last.current.get(element.dataset.k ?? "");
        const after = now.get(element.dataset.k ?? "");
        if (!before || !after) continue;
        const dy = before.top - after.top;
        const dx = before.left - after.left;
        if (Math.abs(dx) > 0.5 || Math.abs(dy) > 0.5) {
          element.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "none" }], { duration: 240, easing: EASE });
        }
      }
    }
    last.current = now;
  }, [container, order, rows]);
}
