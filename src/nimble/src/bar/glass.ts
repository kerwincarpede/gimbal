import { invoke } from "@tauri-apps/api/core";
import { useEffect, type RefObject } from "react";

/** One glass area, in points from the webview's top-left. Mirrors `GlassRect` in src-tauri/src/bar/glass.rs. */
export interface GlassRect {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
}

/** Places native glass behind these areas of this bar, replacing the last report. */
export function barGlassUpdate(rects: GlassRect[]): Promise<void> {
  return invoke("bar_glass_update", { rects });
}

/** What gets glass: under Glass every capsule and the open panel, plus the sleeve when it is glass. */
export function glassSelector(theme: string, sleeve: string): string {
  const parts = theme === "glass" ? [".bar-cap", ".bar-panel"] : [];
  if (sleeve === "glass") parts.push(".bar-capsules .bar-centre");
  if (sleeve === "split") parts.push(".bar-capsules .bar-centre.bar-split .bar-workspace-row");
  return parts.join(", ") || ":not(*)";
}

/** The visible glass areas under `root`, rounded to whole points. */
export function glassRects(root: HTMLElement, theme: string, sleeve: string): GlassRect[] {
  return [...root.querySelectorAll<HTMLElement>(glassSelector(theme, sleeve))]
    .map((element) => {
      const box = element.getBoundingClientRect();
      const radius = Number.parseFloat(getComputedStyle(element).borderBottomLeftRadius) || 0;
      return { x: Math.round(box.left), y: Math.round(box.top), width: Math.round(box.width), height: Math.round(box.height), radius };
    })
    .filter((rect) => rect.width >= 1 && rect.height >= 1);
}

/**
 * Keeps the native glass behind a Glass bar in step with its capsules and
 * panel, sending at most one report a frame, and only when something moved.
 */
export function useGlass(root: RefObject<HTMLElement | null>, theme: string, sleeve: string, layoutKey: unknown) {
  useEffect(() => {
    const element = root.current;
    if (!element) return;
    let last = "[]";
    let frame = 0;
    let moving = 0;
    const send = (rects: GlassRect[]) => {
      const key = JSON.stringify(rects);
      if (key === last) return;
      last = key;
      void barGlassUpdate(rects).catch(() => {});
    };
    // A bar that turns Black clears its views in the previous run's cleanup.
    if (theme !== "glass" && sleeve === "black") return;
    const tick = () => {
      frame = 0;
      send(glassRects(element, theme, sleeve));
      // Follow capsules and panels frame by frame while they animate.
      if (moving > 0) frame = requestAnimationFrame(tick);
    };
    const schedule = () => { if (!frame) frame = requestAnimationFrame(tick); };
    const start = () => { moving += 1; schedule(); };
    const end = () => { moving = Math.max(0, moving - 1); schedule(); };
    const resize = typeof ResizeObserver === "function" ? new ResizeObserver(schedule) : null;
    resize?.observe(element);
    const mutation = typeof MutationObserver === "function" ? new MutationObserver(schedule) : null;
    mutation?.observe(element, { subtree: true, childList: true, attributes: true, attributeFilter: ["class", "style"] });
    element.addEventListener("animationstart", start);
    element.addEventListener("animationend", end);
    element.addEventListener("animationcancel", end);
    element.addEventListener("transitionrun", start);
    element.addEventListener("transitionend", end);
    element.addEventListener("transitioncancel", end);
    schedule();
    return () => {
      if (frame) cancelAnimationFrame(frame);
      resize?.disconnect();
      mutation?.disconnect();
      element.removeEventListener("animationstart", start);
      element.removeEventListener("animationend", end);
      element.removeEventListener("animationcancel", end);
      element.removeEventListener("transitionrun", start);
      element.removeEventListener("transitionend", end);
      element.removeEventListener("transitioncancel", end);
      if (last !== "[]") void barGlassUpdate([]).catch(() => {});
    };
  }, [root, theme, sleeve, layoutKey]);
}
