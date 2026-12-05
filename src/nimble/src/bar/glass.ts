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
  /** How opaque the glass is, from 0 to 1, so it fades with its element. */
  alpha: number;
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

const px = (value: string) => Number.parseFloat(value) || 0;

/**
 * The insets of an `inset()` clip path in the element's own pixels, as
 * top, right, bottom and left. Lengths are pixels or percentages of the
 * element's size; one to four values expand as margins do.
 */
export function clipInsets(clipPath: string, width: number, height: number): [number, number, number, number] {
  const match = /^inset\(([^)]*)\)$/.exec(clipPath.trim());
  if (!match) return [0, 0, 0, 0];
  const values = match[1].split(/\s+round\s+/)[0].trim().split(/\s+/).filter(Boolean);
  if (values.length === 0) return [0, 0, 0, 0];
  const [top, right = top, bottom = top, left = right] = values;
  const length = (value: string, of: number) => value.endsWith("%") ? (Number.parseFloat(value) || 0) * of / 100 : px(value);
  return [length(top, height), length(right, width), length(bottom, height), length(left, width)];
}

/**
 * The visible glass areas under `root`, rounded to whole points. An area
 * follows its element's transform and clip and fades with its opacity, so
 * the glass moves with a panel as it grows in, glides and closes.
 */
export function glassRects(root: HTMLElement, theme: string, sleeve: string): GlassRect[] {
  return [...root.querySelectorAll<HTMLElement>(glassSelector(theme, sleeve))]
    .map((element) => {
      const box = element.getBoundingClientRect();
      const style = getComputedStyle(element);
      const scaleX = element.offsetWidth > 0 ? box.width / element.offsetWidth : 1;
      const scaleY = element.offsetHeight > 0 ? box.height / element.offsetHeight : 1;
      const [top, right, bottom, left] = clipInsets(style.clipPath || "none", element.offsetWidth, element.offsetHeight);
      const opacity = Number.parseFloat(style.opacity);
      return {
        x: Math.round(box.left + left * scaleX),
        y: Math.round(box.top + top * scaleY),
        width: Math.round(box.width - (left + right) * scaleX),
        height: Math.round(box.height - (top + bottom) * scaleY),
        radius: px(style.borderBottomLeftRadius),
        topRadius: px(style.borderTopLeftRadius),
        alpha: Number.isFinite(opacity) ? Math.round(Math.min(1, Math.max(0, opacity)) * 100) / 100 : 1,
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
