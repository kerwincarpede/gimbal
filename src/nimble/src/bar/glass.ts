import { invoke } from "@tauri-apps/api/core";
import { useEffect, type RefObject } from "react";
import { MOTION_EVENT } from "./barMotion";

/** One glass area, in points from the webview's top-left. Mirrors `GlassRect` in src-tauri/src/bar/glass.rs. */
export interface GlassRect {
  x: number;
  y: number;
  width: number;
  height: number;
  /** Bottom corner radius. */
  radius: number;
  /** Top corner radius; tabs and the notch extension are square at the top. */
  topRadius: number;
}

/** Places native glass behind these areas of this bar, replacing the last report. */
export function barGlassUpdate(rects: GlassRect[]): Promise<void> {
  return invoke("bar_glass_update", { rects });
}

/** What gets glass: under Glass every capsule and the open panel, plus the sleeve when it is glass. */
export function glassSelector(theme: string, sleeve: string): string {
  const parts = theme === "glass" ? [".bar-cap", ".bar-panel:not(.bar-panel-moving)"] : [];
  if (sleeve === "glass") parts.push(".bar-capsules .bar-centre");
  if (sleeve === "split") parts.push(".bar-capsules .bar-centre.bar-split .bar-workspace-row");
  return parts.join(", ") || ":not(*)";
}

const px = (value: string) => Number.parseFloat(value) || 0;

/** The visible glass areas under `root`, rounded to whole points. */
export function glassRects(root: HTMLElement, theme: string, sleeve: string): GlassRect[] {
  return [...root.querySelectorAll<HTMLElement>(glassSelector(theme, sleeve))]
    .map((element) => {
      const box = element.getBoundingClientRect();
      const style = getComputedStyle(element);
      return {
        x: Math.round(box.left),
        y: Math.round(box.top),
        width: Math.round(box.width),
        height: Math.round(box.height),
        radius: px(style.borderBottomLeftRadius),
        topRadius: px(style.borderTopLeftRadius),
      };
    })
    .filter((rect) => rect.width >= 1 && rect.height >= 1);
}

/**
 * Whether anything under `root` is still moving, CSS or scripted. Finished
 * animations that fill, such as the opening, do not count, so a bar at rest
 * stops asking for frames.
 */
export function animating(root: HTMLElement): boolean {
  return typeof root.getAnimations === "function"
    && root.getAnimations({ subtree: true }).some((animation) =>
      // An endless animation never settles, so it would hold the frame loop open for good.
      (animation.pending || animation.playState === "running") && animation.effect?.getComputedTiming().iterations !== Infinity);
}

/**
 * Keeps the native glass behind a Glass bar in step with its capsules and
 * panel: at most one report a frame, only when something moved, and every
 * frame while anything animates, including barMotion's scripted moves.
 */
export function useGlass(root: RefObject<HTMLElement | null>, theme: string, sleeve: string, layoutKey: unknown) {
  useEffect(() => {
    const element = root.current;
    if (!element) return;
    // A bar that turns Black clears its views in the previous run's cleanup.
    if (theme !== "glass" && sleeve === "black") return;
    let last = "[]";
    let frame = 0;
    const tick = () => {
      frame = 0;
      watchSizes();
      const rects = glassRects(element, theme, sleeve);
      const key = JSON.stringify(rects);
      if (key !== last) {
        last = key;
        void barGlassUpdate(rects).catch(() => {});
      }
      if (animating(element)) frame = requestAnimationFrame(tick);
    };
    const schedule = () => { if (!frame) frame = requestAnimationFrame(tick); };
    // The CPU and Memory digits restyle every couple of seconds without moving
    // anything, so they do not wake the loop.
    const moves = (records: MutationRecord[]) => {
      const quiet = (node: Node) => (node instanceof Element ? node : node.parentElement)?.closest(".bar-system-value");
      if (records.some((record) => !quiet(record.target))) schedule();
    };
    const mutation = typeof MutationObserver === "function" ? new MutationObserver(moves) : null;
    mutation?.observe(element, { subtree: true, childList: true, attributes: true, attributeFilter: ["class", "style"] });
    // A capsule also changes size when only its text changes, such as the
    // front app's name, which no attribute or child change reports.
    const resize = typeof ResizeObserver === "function" ? new ResizeObserver(schedule) : null;
    const sized = new Set<Element>();
    const watchSizes = () => {
      if (!resize) return;
      for (const target of element.querySelectorAll(glassSelector(theme, sleeve))) {
        if (!sized.has(target)) {
          sized.add(target);
          resize.observe(target);
        }
      }
      for (const target of sized) {
        if (!target.isConnected) {
          sized.delete(target);
          resize.unobserve(target);
        }
      }
    };
    const events = ["animationstart", "transitionrun", MOTION_EVENT] as const;
    for (const name of events) element.addEventListener(name, schedule);
    // The window grows and shrinks around panels.
    window.addEventListener("resize", schedule);
    schedule();
    return () => {
      if (frame) cancelAnimationFrame(frame);
      mutation?.disconnect();
      resize?.disconnect();
      for (const name of events) element.removeEventListener(name, schedule);
      window.removeEventListener("resize", schedule);
      if (last !== "[]") void barGlassUpdate([]).catch(() => {});
    };
  }, [root, theme, sleeve, layoutKey]);
}
