import { useLayoutEffect, useRef, type CSSProperties, type ReactNode } from "react";
import { reducedMotion } from "../../app/motion";
import { barWingUpdate, type WingPresentation } from "../api";
import "./centre-wing.css";

interface Props {
  leading: ReactNode;
  trailing: ReactNode;
  workspaces: [ReactNode, ReactNode] | null;
  limit: number;
  notched: boolean;
  presentation?: WingPresentation;
  fold: number | null;
}

/** One centred wing, with a clipped track on either side of the camera. */
export function CentreWing({ leading, trailing, workspaces, limit, notched, presentation, fold }: Props) {
  const element = useRef<HTMLDivElement>(null);
  const animations = useRef<Animation[]>([]);
  const id = presentation?.id;
  const appeared = presentation?.appeared ?? false;
  const folding = appeared && fold === id;

  useLayoutEffect(() => {
    const wing = element.current;
    if (!wing || id === undefined) return;
    let sent = 0;
    let sending = false;
    let stopped = false;
    const report = () => {
      if (sending || stopped) return;
      // Only the contents and the display's limit size this element. Neither
      // the native window's width nor the half-wing transforms affect it.
      const width = Math.ceil(wing.getBoundingClientRect().width);
      if (width <= 0 || width === sent) return;
      sent = width;
      sending = true;
      void barWingUpdate(id, width).catch(() => {}).finally(() => {
        sending = false;
        report();
      });
    };
    report();
    const observer = typeof ResizeObserver === "function" ? new ResizeObserver(report) : undefined;
    observer?.observe(wing);
    return () => {
      stopped = true;
      observer?.disconnect();
    };
  }, [id]);

  useLayoutEffect(() => () => {
    for (const animation of animations.current) animation.cancel();
  }, []);

  useLayoutEffect(() => {
    const wing = element.current;
    if (!wing || id === undefined) return;
    const finish = () => { void barWingUpdate(id).catch(() => {}); };
    const animate = appeared && !reducedMotion() && typeof Element.prototype.animate === "function";
    const halves = [...wing.querySelectorAll<HTMLElement>(".centre-wing-half")];
    // If the bar is closed mid-grow, fold from the current pose instead of
    // briefly jumping to the fully open wing.
    const poses = animate && folding ? halves.map((half) => {
      const { transform, opacity } = getComputedStyle(half);
      return { transform, opacity };
    }) : [];
    for (const animation of animations.current) animation.cancel();
    animations.current = [];
    if (!animate) {
      if (folding) finish();
      return;
    }

    const tokens = getComputedStyle(wing);
    const duration = Number.parseFloat(tokens.getPropertyValue("--wing-motion-ms")) || 0;
    const easing = tokens.getPropertyValue("--wing-ease").trim() || "ease";
    animations.current = halves.map((half, index) => {
      const tucked = { transform: `translateX(${index === 0 ? "100%" : "-100%"})`, opacity: 0 };
      const open = { transform: "translateX(0%)", opacity: 1 };
      return half.animate(folding ? [poses[index], tucked] : [tucked, open], {
        duration, easing, fill: folding ? "forwards" : "none",
      });
    });
    if (folding) void Promise.all(animations.current.map(({ finished }) => finished)).then(finish, () => {});
  }, [id, appeared, folding]);

  return (
    <div ref={element} className="centre-wing" data-panel-owner data-notched={notched || undefined}
      data-preparing={!appeared || undefined} inert={!appeared || folding}
      style={{ "--wing-limit": `${limit}px` } as CSSProperties}>
      <div className="centre-wing-track centre-wing-left">
        <div className="centre-wing-half">
          <div className="centre-wing-scroller">
            {leading}
            {workspaces && (
              <nav aria-label="Workspaces, left" className="bar-workspace-row">{workspaces[0]}</nav>
            )}
          </div>
        </div>
      </div>
      <div className="centre-wing-camera" aria-hidden="true" />
      <div className="centre-wing-track centre-wing-right">
        <div className="centre-wing-half">
          <div className="centre-wing-scroller">
            {workspaces && (
              <nav aria-label="Workspaces, right" className="bar-workspace-row">{workspaces[1]}</nav>
            )}
            {trailing}
          </div>
        </div>
      </div>
    </div>
  );
}
