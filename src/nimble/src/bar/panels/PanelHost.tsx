import { useId, useLayoutEffect, useRef, useState } from "react";
import { barPanelFit, type BarLayout, type BarPanel, type BarPanelId } from "../api";
import { AiUsagePanel } from "../ai-usage/AiUsagePanel";
import { BatteryPanel, ClockPanel, VolumePanel } from "../device/DevicePanel";
import { CpuPanel, MemoryPanel } from "../system/SystemPanel";
import { Overview } from "./Overview";
import { PanelHeader } from "./PanelHeader";
import { PanelTitleContext } from "./titleContext";
import { MOTION_EVENT, PANEL_MOVING, movePanelFromLast, rememberPanel } from "../barMotion";
import "./panels.css";

interface ContentProps {
  panel: BarPanel;
  displayId: string;
  onSwitch: (name: string) => void;
}

const panels: Record<BarPanelId, { title: string; content: (props: ContentProps) => React.ReactNode }> = {
  overview: {
    title: "Workspaces overview",
    content: ({ panel, displayId, onSwitch }) => <Overview data={panel.overview} displayId={displayId} onSwitch={onSwitch} />,
  },
  cpu: {
    title: "CPU",
    content: () => <CpuPanel />,
  },
  memory: {
    title: "Memory",
    content: () => <MemoryPanel />,
  },
  aiUsage: {
    title: "AI usage",
    content: () => <AiUsagePanel />,
  },
  battery: {
    title: "Battery",
    content: () => <BatteryPanel />,
  },
  volume: {
    title: "Sound",
    content: () => <VolumePanel />,
  },
  clock: {
    title: "Clock",
    content: () => <ClockPanel />,
  },
};

/** Panels whose controls keep focus on the reading or move it themselves. */
const keepsFocus = new Set<BarPanelId>(["overview", "volume", "clock", "battery"]);

/** Anchors the registered detail to the control's owning wing, band or rail. */
export function PanelHost({ panel, displayId, layout, trigger: openedBy, onSwitch }: ContentProps & {
  layout: BarLayout;
  trigger: HTMLButtonElement | null;
}) {
  // The reading that opened this panel. The bar points at the next reading
  // before its panel replaces this one, and this panel must stay where it was
  // until then, so the next one can glide from it.
  const [trigger] = useState(openedBy);
  const titleId = useId();
  const element = useRef<HTMLElement>(null);
  const title_ = useRef<HTMLHeadingElement>(null);
  const entry = panels[panel.id];
  const { width, height, inset, lastStart, session } = panel;

  useLayoutEffect(() => {
    const host = element.current;
    const bar = host?.closest(".workspace-bar");
    if (!host || !bar) return;
    const bounds = bar.getBoundingClientRect();
    const owner = trigger?.closest("[data-panel-owner]") ?? bar.querySelector(".centre-wing") ?? bar;
    // In capsules a panel grows from the capsule that holds its reading.
    const capsule = trigger?.closest(".bar-cap");
    const anchor = (layout === "capsules" ? capsule ?? owner : trigger ?? owner).getBoundingClientRect();
    const rail = layout === "rail-left" || layout === "rail-right";
    // A click during the grow-out still anchors to the control's resting
    // position. Only the half's horizontal translation is temporary.
    const half = layout === "centre-wing" ? trigger?.closest(".centre-wing-half") : null;
    const transform = half ? getComputedStyle(half).transform : "";
    const shift = transform && transform !== "none" ? new DOMMatrixReadOnly(transform).m41 : 0;
    const centre = anchor.left + anchor.width / 2 - bounds.left - shift;
    const offset = rail ? anchor.top - bounds.top : centre - width / 2;
    const start = Math.max(inset, Math.min(lastStart, offset));
    host.style.setProperty("--panel-start", `${start}px`);
    const pivot = rail ? anchor.top + anchor.height / 2 - bounds.top : centre;
    host.style.setProperty("--panel-pivot", `${Math.max(0, Math.min(rail ? height : width, pivot - start))}px`);
  }, [trigger, layout, width, height, inset, lastStart]);

  const takesFocus = !keepsFocus.has(panel.id);
  // A panel that replaces another glides and resizes from it, and leaves
  // its place for the next one when it goes.
  useLayoutEffect(() => {
    const host = element.current;
    const bar = host?.closest<HTMLElement>(".workspace-bar");
    if (!host || !bar || layout === "rail-left" || layout === "rail-right") return;
    const style = getComputedStyle(bar);
    const speed = Number.parseFloat(style.getPropertyValue("--motion-speed")) || 1.5;
    movePanelFromLast(host, speed);
    return () => rememberPanel(host);
  }, [layout]);

  // Native glass cannot follow the opening's fade and clip, so it waits
  // behind a panel until it has grown in, and nothing scrolls meanwhile.
  useLayoutEffect(() => {
    const host = element.current;
    const running = host && typeof host.getAnimations === "function" ? host.getAnimations() : [];
    if (!host || running.length === 0) return;
    host.classList.add(PANEL_MOVING);
    let settled = false;
    void Promise.allSettled(running.map((animation) => animation.finished)).then(() => {
      if (settled) return;
      host.classList.remove(PANEL_MOVING);
      host.dispatchEvent(new Event(MOTION_EVENT, { bubbles: true }));
    });
    return () => { settled = true; };
  }, []);

  useLayoutEffect(() => {
    if (takesFocus) title_.current?.focus({ preventScroll: true });
  }, [takesFocus]);

  // The native window follows the content: the panel reports its natural
  // height, and AppKit sizes the window to it, within the display.
  const body = useRef<HTMLDivElement>(null);
  const fits = panel.id !== "overview";
  useLayoutEffect(() => {
    const host = element.current;
    const content = body.current;
    if (!fits || !host || !content || typeof ResizeObserver !== "function") return;
    let last = 0;
    const fit = () => {
      // The window keeps its size until a move or resize has played, so the
      // panel is not cut off mid-glide.
      const moving = (typeof host.getAnimations === "function" ? host.getAnimations() : []).filter((animation) => animation.playState === "running" || animation.pending);
      if (moving.length > 0) {
        void Promise.allSettled(moving.map((animation) => animation.finished)).then(fit);
        return;
      }
      if (content.offsetHeight <= 0) return;
      const style = getComputedStyle(host);
      // One more point, so a fractional layout never leaves a scrollbar.
      const natural = 1 + Math.ceil(content.offsetHeight + (Number.parseFloat(style.paddingTop) || 0) + (Number.parseFloat(style.paddingBottom) || 0));
      if (natural !== last) {
        last = natural;
        void barPanelFit(session, natural).catch(() => {});
      }
    };
    const observer = new ResizeObserver(fit);
    observer.observe(content);
    fit();
    return () => observer.disconnect();
  }, [fits, session]);

  const title = { id: titleId, ref: title_, focusable: takesFocus };
  return (
    <section ref={element} className="bar-panel" role="dialog" aria-labelledby={titleId} data-panel={panel.id} style={{ width, maxHeight: height }}>
      <PanelTitleContext value={title}>
        <div ref={body} className="bar-panel-body">
          {panel.id === "overview" && <PanelHeader title={entry.title} />}
          {entry.content({ panel, displayId, onSwitch })}
        </div>
      </PanelTitleContext>
    </section>
  );
}
