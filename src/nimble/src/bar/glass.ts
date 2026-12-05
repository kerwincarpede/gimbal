import { invoke } from "@tauri-apps/api/core";
import { useEffect, type RefObject } from "react";
import { MOTION_EVENT } from "./barMotion";

export interface GlassRect {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
  topRadius: number;
  alpha: number;
}

export function barGlassUpdate(rects: GlassRect[]): Promise<void> {
  return invoke("bar_glass_update", { rects });
}

export function glassSelector(theme: string, sleeve: string): string {
  const parts = theme === "glass" ? [".bar-cap", ".bar-panel"] : [];
  if (sleeve === "glass") parts.push(".bar-capsules .bar-centre");
  if (sleeve === "split") parts.push(".bar-capsules .bar-centre.bar-split .bar-workspace-row");
  return parts.join(", ") || ":not(*)";
}

const px = (value: string) => Number.parseFloat(value) || 0;

export function clipInsets(clipPath: string, width: number, height: number): [number, number, number, number] {
  const match = /^inset\(([^)]*)\)$/.exec(clipPath.trim());
  if (!match) return [0, 0, 0, 0];
  const values = match[1].split(/\s+round\s+/)[0].trim().split(/\s+/).filter(Boolean);
  if (values.length === 0) return [0, 0, 0, 0];
  const [top, right = top, bottom = top, left = right] = values;
  const length = (value: string, of: number) => value.endsWith("%") ? (Number.parseFloat(value) || 0) * of / 100 : px(value);
  return [length(top, height), length(right, width), length(bottom, height), length(left, width)];
}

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

export function animating(root: HTMLElement): boolean {
  return typeof root.getAnimations === "function"
    && root.getAnimations({ subtree: true }).some((animation) =>
      (animation.pending || animation.playState === "running") && animation.effect?.getComputedTiming().iterations !== Infinity);
}

export function useGlass(root: RefObject<HTMLElement | null>, theme: string, sleeve: string, layoutKey: unknown) {
  useEffect(() => {
    const element = root.current;
    if (!element) return;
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
    const moves = (records: MutationRecord[]) => {
      const quiet = (node: Node) => (node instanceof Element ? node : node.parentElement)?.closest(".bar-system-value");
      if (records.some((record) => !quiet(record.target))) schedule();
    };
    const mutation = typeof MutationObserver === "function" ? new MutationObserver(moves) : null;
    mutation?.observe(element, { subtree: true, childList: true, attributes: true, attributeFilter: ["class", "style"] });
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
